use crate::authentication::authorize;
use crate::database::RANK_RECORDS_LIMIT;
use crate::messages::*;
use crate::models::*;
use crate::redis;
use crate::redis::{CACHE_KEY_MATCH, CACHE_KEY_SQUAD, CACHE_KEY_TEAM_MATCH_HISTORY, CACHE_KEY_TEAM_PROFILE, CACHE_KEY_USER_MATCH_HISTORY, CACHE_KEY_USER_PROFILE, CACHE_KEY_USER_TEAM_HISTORY, CACHE_KEY_USER_TOKEN};
use crate::{database, utils};
use actix_web::web::Data;
use actix_web::{delete, get, post, put, web, HttpRequest, HttpResponse};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use deadpool_postgres::Pool;
use dotenvy::dotenv;
use std::collections::HashMap;
use std::env;
use stripe_webhook::{EventObject, Webhook};

//**************************************************************************************************
// MATCH RELATED ROUTES
//**************************************************************************************************
#[put("{id}/add-event")]
async fn match_add_event(path: web::Path<(i32,)>, auth: BearerAuth, event_from_request: web::Form<MatchEvent>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let token = auth.token();
    dotenv().ok();

    let event = event_from_request.into_inner();

    if let Ok(env_token) = env::var("MASTER_SERVER_TOKEN") && env_token == token {

        let event_type = event.event_type.clone().unwrap_or_default();

        if event_type == "match_ended" {
            // When a match ends, we need to:
            // - find out which players stayed the whole match, then add a match to their statistics
            // - add/remove points from the teams, depending on who won/lost
            // - add points to players depending on their performance on this match
            // - clear caches for this match

            let mut match_summary = MatchSummary::new();
            let mut match_duration = 0;
            let mut current_match: Option<Match> = None;

            // 1. Find out who won, then give them points or remove points.
            if let Ok(m) = database::match_get(&**db_pool, Option::from(path.0), None).await {
                current_match = Some(m.clone());

                match_duration = m.duration.unwrap_or_default();

                let mut home_team_points = 0;
                if let Ok(points) = database::team_get_points(&**db_pool, m.home_team).await {
                    home_team_points = points.unwrap_or(2);
                }

                let mut away_team_points = 0;
                if let Ok(points) = database::team_get_points(&**db_pool, m.away_team).await {
                    away_team_points = points.unwrap_or(2);
                }

                let home_team_rewards = utils::calculate_rewards(home_team_points, away_team_points);
                let away_team_rewards = utils::calculate_rewards(away_team_points, home_team_points);

                if m.home_goals.is_some() && m.away_goals.is_some() {

                    if m.home_goals.unwrap_or_default() > m.away_goals.unwrap_or_default() {
                        let _ = database::team_add_points(&db_pool, Option::from(home_team_rewards.0), m.home_team).await;
                        let _ = database::team_add_points(&db_pool, Option::from(away_team_rewards.2), m.away_team).await;
                        match_summary.home_team_rewards = home_team_rewards.0;
                        match_summary.away_team_rewards = away_team_rewards.2;
                    }

                    if m.home_goals.unwrap_or_default() < m.away_goals.unwrap_or_default() {
                        let _ = database::team_add_points(&db_pool, Option::from(home_team_rewards.2), m.home_team).await;
                        let _ = database::team_add_points(&db_pool, Option::from(away_team_rewards.0), m.away_team).await;
                        match_summary.home_team_rewards = home_team_rewards.2;
                        match_summary.away_team_rewards = away_team_rewards.0;
                    }

                    else if m.home_goals.unwrap_or_default() == m.away_goals.unwrap_or_default(){
                        let _ = database::team_add_points(&db_pool, Option::from(home_team_rewards.1), m.home_team).await;
                        let _ = database::team_add_points(&db_pool, Option::from(away_team_rewards.1), m.away_team).await;
                        match_summary.home_team_rewards = home_team_rewards.1;
                        match_summary.away_team_rewards = away_team_rewards.1;
                    }
                }

                let _ = redis::del(format!("{}{}", CACHE_KEY_TEAM_PROFILE, m.home_team.unwrap_or(0)).as_str(), &**redis_pool).await;
                let _ = redis::del(format!("{}{}", CACHE_KEY_TEAM_PROFILE, m.away_team.unwrap_or(0)).as_str(), &**redis_pool).await;
                let _ = redis::del(format!("{}{}", CACHE_KEY_SQUAD, m.home_team.unwrap_or(0)).as_str(), &**redis_pool).await;
                let _ = redis::del(format!("{}{}", CACHE_KEY_SQUAD, m.away_team.unwrap_or(0)).as_str(), &**redis_pool).await;
                // let cache_key = format!("{}{}*", CACHE_KEY_TEAM_MATCH_HISTORY, m.home_team.unwrap_or(0));
                let _ = redis::del_keys_with_pattern(&*format!("{}{}*", CACHE_KEY_TEAM_MATCH_HISTORY, m.home_team.unwrap_or(0)), &**redis_pool).await;
                // let cache_key = format!("{}{}*", CACHE_KEY_TEAM_MATCH_HISTORY, m.away_team.unwrap_or(0));
                let _ = redis::del_keys_with_pattern(&*format!("{}{}*", CACHE_KEY_TEAM_MATCH_HISTORY, m.away_team.unwrap_or(0)), &**redis_pool).await;
            }

            let mut time_spent_per_user: HashMap<i32, i32> = HashMap::new();
            let mut events_per_user: HashMap<i32, Vec<MatchEvent>> = HashMap::new();

            // 2. Find out how long the players stayed. Add a "match" record if they stayed long enough.
            if let Ok(events) = database::match_get_events(&**db_pool, Option::from(path.0), None).await {

                for event in events {

                    if event.user_id.is_some() {

                        if time_spent_per_user.contains_key(&event.user_id.unwrap()) {
                            continue;
                        }

                        if let Ok(event_list_for_user) = database::match_get_events(&db_pool, Option::from(path.0), event.user_id).await {

                            // Calculate the time a user spent in the match.
                            // If it's full time, register that as a "match" statistics.
                            let time_spent_in_match = utils::calculate_user_time_spent_in_match(&event_list_for_user, match_duration);

                            if time_spent_in_match >= match_duration {
                                let _ = database::increment_field(event.user_id.unwrap(), "users", "matches", 1, &db_pool).await;
                            }

                            time_spent_per_user.insert(event.user_id.unwrap(), time_spent_in_match);
                            events_per_user.insert(event.user_id.unwrap(), event_list_for_user);
                        }
                    }
                }
            }

            // 3. Calculate how many points each player has earned on this match.
            for (user_id, events) in &events_per_user { // Using &scores implicitly calls .iter()

                if let Ok(u) = database::user_get(&**db_pool, Option::from(*user_id)).await {
                    let time_spent_in_match = time_spent_per_user.get(&u.id.unwrap_or(0)).unwrap_or(&0);
                    let stats = utils::calculate_user_statistics_in_match_from_events(*&events, u.position.unwrap_or(1), *time_spent_in_match, match_duration);

                    if let Some(m) = current_match.clone() {
                        let record = UserMatchHistoryRecord {
                            user_id: Option::from(u.id.unwrap_or(0)),
                            match_id: Option::from(m.id.unwrap_or(0)),
                            home_team_id: Option::from(m.home_team.unwrap_or(0)),
                            home_team_name: None,
                            home_team_logo: None,
                            home_goals: m.home_goals,
                            away_team_id: Option::from(m.away_team.unwrap_or(0)),
                            away_team_name: None,
                            away_team_logo: None,
                            away_goals: m.away_goals,
                            goals: Option::from(stats.0),
                            assists: Option::from(stats.1),
                            passes: Option::from(stats.2),
                            steals: Option::from(stats.3),
                            minutes_played: Option::from(time_spent_in_match).copied(),
                            points_rewarded: Option::from(stats.4),
                            created_on: m.created_on,
                        };

                        let _ = database::user_add_to_match_history(&**db_pool, &record).await;
                        let _ = database::user_increment_points(u.id.unwrap_or(0), &stats.4, &db_pool).await;
                        let _ = database::increment_field(u.id.unwrap_or(0), "users", "goals", stats.0, &db_pool).await;
                        let _ = database::increment_field(u.id.unwrap_or(0), "users", "assists", stats.1, &db_pool).await;

                        match_summary.players_rewards.insert(u.id.unwrap_or(0), stats.4);
                        let player_previous_level = utils::calculate_player_level(u.points.unwrap_or(0.0));
                        match_summary.players_previous_level.insert(u.id.unwrap_or(0), player_previous_level.to_string());
                        let player_new_level = utils::calculate_player_level(u.points.unwrap_or(0.0) + stats.4);
                        match_summary.players_new_level.insert(u.id.unwrap_or(0), player_new_level.to_string());

                        let _ = redis::del_keys_with_pattern(format!("{}{}:*", CACHE_KEY_USER_MATCH_HISTORY, u.id.unwrap_or(0)).as_str(), &**redis_pool).await;
                        let _ = redis::del(format!("{}{}", CACHE_KEY_USER_PROFILE, u.id.unwrap_or(0)).as_str(), &**redis_pool).await;
                    }
                }
            }

            match_summary.man_of_the_match = *utils::calculate_man_of_the_match(&mut match_summary);

            let _ = redis::del(format!("{}{}", CACHE_KEY_MATCH, path.0).as_str(), &**redis_pool).await;
            let _ = redis::del("should_refresh_user_rankings", &**redis_pool).await;
            let _ = redis::del("should_refresh_team_rankings", &**redis_pool).await;

            return HttpResponse::Ok().json(match_summary)
        }

        if event_type == "match_started" {
            return HttpResponse::Ok().finish()
        }

        if let Err(e) = database::match_add_event(&event, path.0, &**db_pool).await {
            return HttpResponse::Forbidden().body(format!("{:?}", e))
        }

        if event_type == "user_scored" {
            let mut field = "home_goals";
            if !event.is_home_team.unwrap_or(true) {
                field = "away_goals";
            }
            let _ = database::increment_field(path.0, "matches", field, 1, &**db_pool).await;
        }

        return HttpResponse::Ok().finish()
    }

    HttpResponse::Forbidden().finish()
}

#[get("{id}/events")]
async fn match_get_events(path: web::Path<(i32,)>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    if let Ok(events) = database::match_get_events(&**db_pool, Option::from(path.0), None).await {
        return HttpResponse::Ok().json(events)
    }

    HttpResponse::Ok().finish()
}

#[get("{id}")]
async fn match_get(path: web::Path<(i32,)>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    // 1. Find out the Redis cache key for the request.
    let cache_key = format!("{}{}", CACHE_KEY_MATCH, path.0);

    // 2.If Redis is available and key is set, load the response from there.
    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        return HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    // 3. Otherwise, load from the DB.
    if let Ok(mut game_match) = database::match_get(&db_pool, Option::from(path.0), None).await {

        // 4. If Redis is available, save response to Redis.
        let _ = redis::save_json(&game_match, &cache_key, &redis_pool).await;
        return HttpResponse::Ok().json(game_match)
    }

    HttpResponse::NotFound().finish()
}

#[put("")]
async fn match_create(auth: BearerAuth, match_from_request: web::Form<Match>, db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();
    dotenv().ok();

    if let Ok(env_token) = env::var("MASTER_SERVER_TOKEN") && env_token == token {
        let match_token = uuid::Uuid::new_v4().to_string();

        if let Ok(()) = database::match_insert(&match_from_request.into_inner(), &match_token, &db_pool).await {
            if let Ok(m) = database::match_get(&db_pool, None, Option::from(match_token)).await {
                return HttpResponse::Ok().json(m);
            }

        }
    }
    HttpResponse::Forbidden().finish()
}

#[get("")]
async fn matches_query(db_pool: Data<Pool>, query: web::Query<MatchQueryOptions>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let mut query = query.into_inner();

    if query.limit.is_none() || query.offset.is_none() {
        return HttpResponse::Forbidden().body("Limit must be set");
    }

    query.limit = Option::from(Option::from(query.limit.unwrap_or(50).clamp(0, 50)).unwrap_or(50));

    if query.team_id.is_some() {
        let cache_key = format!("{}{}:{}:{}", CACHE_KEY_TEAM_MATCH_HISTORY, query.team_id.unwrap_or(0), query.offset.unwrap_or(0), query.limit.unwrap_or(25));
        if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
            return HttpResponse::Ok()
                .append_header(("content-type", "application/json"))
                .append_header(("x-redis-cache", "hit"))
                .body(value)
        }
    }

    if let Ok(results) = database::matches_query(&query, &**db_pool).await {
        if query.team_id.is_some() {
            let cache_key = format!("{}{}:{}:{}", CACHE_KEY_TEAM_MATCH_HISTORY, query.team_id.unwrap_or(0), query.offset.unwrap_or(0), query.limit.unwrap_or(25));
            let _ = redis::save_json(&*results, &cache_key, &redis_pool).await;
        }
        return HttpResponse::Ok().json(results)
    }
    HttpResponse::NotFound().finish()
}

#[post("")]
async fn match_update(auth: BearerAuth, db_pool: Data<Pool>, match_from_request: web::Form<Match>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let token = auth.token();
    dotenv().ok();

    if let Ok(env_token) = env::var("MASTER_SERVER_TOKEN") && env_token == token {

        let match_from_request = match_from_request.into_inner();

        if match_from_request.id.is_none() {
            return HttpResponse::Forbidden().body(ACCESS_DENIED)
        }

        if let Ok(_) = database::match_update(&match_from_request, &**db_pool).await {
            let cache_key = format!("{}{}", CACHE_KEY_MATCH, match_from_request.id.unwrap());
            let _ = redis::del(&*cache_key, &**redis_pool).await;
            return HttpResponse::Ok().finish()
        }
    }

    HttpResponse::Forbidden().finish()
}


//**************************************************************************************************
// RANKINGS RELATED ROUTES
//**************************************************************************************************
#[get("")]
async fn rankings_get(query: web::Query<RankingQueryOptions>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let mut mode = "users".to_string();

    if query.mode.is_some() {
        mode = query.mode.clone().unwrap();
    }

    if query.country.is_some() && query.country.clone().unwrap().len() > 2 {
        return HttpResponse::Forbidden().finish();
    }

    if query.position.is_some() && query.position.unwrap() > 1 {
        return HttpResponse::Forbidden().finish();
    }

    let mut cache_tag: String = String::new();

    let mut position: String = "all".to_string();
    if query.position.is_some() {
        position = format!("{}", query.position.unwrap());
    }

    let mut country: String = "all".to_string();
    if query.country.is_some() {
        country = format!("{}", query.country.clone().unwrap());
    }

    if query.user_id.is_some() {
        cache_tag = format!("ranking:user:{}:{}:{}", query.user_id.unwrap(), country, position);
    }

    else if query.team_id.is_some() {
        cache_tag = format!("ranking:team:{}:{}", query.team_id.unwrap(), country);
    }

    else {
        if mode == "users" {
            cache_tag = format!("ranking:{}:{}:{}", mode, country, position);
        }
        else {
            cache_tag = format!("ranking:{}:{}", mode, country);
        }
    }

    if let Some(value) = redis::get(&*cache_tag, &**redis_pool).await {

        if query.offset.is_none() && query.limit.is_none() {
            return HttpResponse::Ok()
                .append_header(("content-type", "application/json"))
                .append_header(("x-redis-cache", "hit"))
                .body(value)
        }

        let mut offset = 0;
        if query.offset.is_some() {
            offset = query.offset.unwrap() as usize;
        }

        let mut limit = RANK_RECORDS_LIMIT as usize;
        if query.limit.is_some() {
            limit = query.limit.unwrap() as usize;
        }

        let list: Vec<QueryResultItem> = serde_json::from_str(&*value).unwrap_or(Vec::new());

        if let Some(slice) = list.get(offset..limit) {
            return HttpResponse::Ok()
                .append_header(("content-type", "application/json"))
                .append_header(("x-redis-cache", "hit"))
                .json(slice)
        }
    }

    HttpResponse::Ok().json(())
}


//**************************************************************************************************
// USER RELATED ROUTES
//**************************************************************************************************
#[post("auth")]
async fn users_auth(mut user_from_request: web::Form<User>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    if user_from_request.password.is_none() {
        return HttpResponse::Unauthorized().finish()
    }

    let hashed_password = utils::apply_hash(user_from_request.password.clone());
    user_from_request.password = hashed_password.clone();

    if let Ok(mut user) = database::user_get_from_password(&db_pool, user_from_request.email.clone(), &hashed_password).await {
        let auth_token = Option::from(utils::generate_token());

        if let Ok(()) = database::user_set_token(&db_pool, user.id, &auth_token).await {
            user.token = auth_token;

            // 1. Store token also in Redis if Redis is available.
            let cache_key = format!("{}{}", CACHE_KEY_USER_TOKEN, user.id.unwrap_or(0));
            redis::set(&*cache_key, user.token.clone().unwrap_or(String::new()).as_str(), &redis_pool).await;

            // 2. Update last login date, but don't care whether it works or not.
            let _ = database::user_set_last_login(&db_pool, user.id.unwrap_or(0)).await;

            // 3. Clear user data on Redis.
            let cache_key = format!("{}{}", CACHE_KEY_USER_PROFILE, user.id.unwrap_or(0));
            redis::del(&*cache_key, &redis_pool).await;

            return HttpResponse::Ok().json(user)
        }
        return HttpResponse::Ok().json(user)
    }

    HttpResponse::Forbidden().body(CANT_LOGIN)
}

#[put("")]
async fn user_create(user_from_request: web::Form<User>, db_pool: Data<Pool>) -> HttpResponse {

    if let Ok(()) = database::user_insert(&user_from_request.into_inner(), &db_pool).await {
        HttpResponse::Ok().body(CREATION_SUCCESSFUL)
    }

    else {
        HttpResponse::Forbidden().body(INVALID_EMAIL)
    }
}

#[get("{id}")]
async fn user_fetch(path: web::Path<(i32,)>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    // 1. Find out the Redis cache key for the request.
    let cache_key = format!("{}{}", CACHE_KEY_USER_PROFILE, path.0);

    // 2.If Redis is available and key is set, load the response from there.
    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    // 3. Otherwise, load from the DB.
    else if let Ok(user) = database::user_get(&db_pool, Some(path.0)).await {
        // 4. If Redis is available, save response to Redis.
        redis::save_json(&user, &cache_key, &redis_pool).await;
        HttpResponse::Ok().json(user)
    }

    else {
        HttpResponse::NotFound().finish()
    }
}

#[get("{id}/team-history")]
async fn user_get_history(path: web::Path<(i32,)>, mut query: web::Query<RankingQueryOptions>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let limit = Option::from(query.limit.unwrap_or(50).clamp(0, 50)).unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    // 1. Find out the Redis cache key for the request.
    let cache_key = format!("{}{}:{}:{}", CACHE_KEY_USER_TEAM_HISTORY, path.0, offset, limit);

    // 2.If Redis is available and key is set, load the response from there.
    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        return HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    // 3. Otherwise, load from the DB.
    if let Ok(history) = database::user_get_team_history(&db_pool, path.0, offset, limit).await {
        // 4. If Redis is available, save response to Redis.
        let _ = redis::save_json(&history, &cache_key, &redis_pool).await;
        HttpResponse::Ok().json(history)
    }

    else {
        HttpResponse::NotFound().finish()
    }
}

#[get("{id}/matches")]
pub async fn user_get_matches(path: web::Path<(i32,)>,mut query: web::Query<RankingQueryOptions>,db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let limit = Option::from(query.limit.unwrap_or(50).clamp(0, 50)).unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let cache_key = format!("{}{}:{}:{}", CACHE_KEY_USER_MATCH_HISTORY, path.0, offset, limit);

    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        return HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    if let Ok(records) = database::user_get_past_matches(&db_pool, path.0, offset, limit).await {

        let _ = redis::save_json(&records, &cache_key, &redis_pool).await;

        return HttpResponse::Ok().json(records)
    }

    HttpResponse::Forbidden().finish()
}

//users/1/leave
#[post("{id}/leave-team")]
async fn user_leave_team(auth: BearerAuth, path: web::Path<(i32,)>, redis_pool: Data<Option<deadpool_redis::Pool>>, db_pool: Data<Pool>) -> HttpResponse {

    if !authorize(auth.token(), path.0, &redis_pool, &db_pool).await {

        return HttpResponse::Unauthorized().finish()

    }

    if let Ok(user) = database::user_get_from_token(&db_pool, auth.token()).await {

        if user.team.is_none() {
            return HttpResponse::Forbidden().finish()
        }

        if let Ok(_) = database::user_set_team(&db_pool, user.id, None, user.team).await {

            let _ = redis::del(format!("{}{}", CACHE_KEY_USER_PROFILE, user.id.unwrap_or(0)).as_str(), &redis_pool).await;
            let _ = redis::del(format!("{}{}", CACHE_KEY_SQUAD, user.team.unwrap_or(0)).as_str(), &redis_pool).await;
            let _ = redis::del_keys_with_pattern(format!("{}{}:*", CACHE_KEY_USER_TEAM_HISTORY, user.id.unwrap_or_default()).as_str(), &redis_pool).await;
            return HttpResponse::Ok().finish()
        }

        else {
            return HttpResponse::Forbidden().finish()
        }

    }

    HttpResponse::Forbidden().finish()
}

#[post("")]
async fn user_update(user_from_request: web::Form<User>, auth: BearerAuth, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    if !authorize(auth.token(), user_from_request.id.unwrap_or(0), &redis_pool, &db_pool).await {
        return HttpResponse::Unauthorized().finish()
    }

    if user_from_request.id.is_none() {
        return HttpResponse::Forbidden().body(ACCESS_DENIED)
    }

    let mut user_from_request = user_from_request.into_inner();
    let mut is_user_premium = false;

    // 1. Check if user is premium, so we can apply restrictions on what he/she wants to update.
    if let Ok(value) = database::user_get_premium_end_date(&db_pool, user_from_request.id.unwrap()).await {
        if value.is_some() {
            is_user_premium = utils::check_user_premium_status(value).unwrap_or(false);
        }
    }

    // 2. Restrict the following features based on wheter or not the player is premium.
    if !is_user_premium {

        if user_from_request.name.is_some() {
            // Non-premium players can only change their name once.
            let user_has_changed_name = database::user_get_name_has_changed(&db_pool, user_from_request.id.unwrap()).await;
            if user_has_changed_name.unwrap_or(false) {
                return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "change name again"));
            }
        }

        if user_from_request.height.is_some() && PREMIUM_HEIGHT.contains(&user_from_request.height.unwrap()) {
            return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "use this height"));
        }
        else if user_from_request.skin.is_some() && PREMIUM_SKIN.contains(&user_from_request.skin.unwrap()) {
            return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "select this skin"));
        }
        else if user_from_request.shoes.is_some() && PREMIUM_SHOES.contains(&user_from_request.shoes.unwrap()) {
            return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "wear these shows"));
        }
        else if user_from_request.hair.is_some() && PREMIUM_HAIR.contains(&user_from_request.hair.unwrap()) {
            return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "select this hair"));
        }
        else if user_from_request.hair_color.is_some() && PREMIUM_HAIR_COLORS.contains(&user_from_request.hair_color.unwrap()) {
            return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "select this hair color"));
        }
        else if user_from_request.facial_hair.is_some() && PREMIUM_FACIAL_HAIR.contains(&user_from_request.facial_hair.unwrap()) {
            return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "select this facial hair"));
        }
        else if user_from_request.tattoos.is_some() && PREMIUM_TATTOOS.contains(&user_from_request.tattoos.unwrap()) {
            return HttpResponse::Forbidden().body(format!("{}{}", PREMIUM_REQUIRED_TO, "select these tattoos"));
        }
    }

    if user_from_request.password.is_some() {
        user_from_request.password = utils::apply_hash(user_from_request.password);
    }

    if let Ok(()) = database::user_update(&user_from_request, &db_pool).await {

        let _ = redis::del(format!("{}{}", CACHE_KEY_USER_PROFILE, user_from_request.id.unwrap_or(0)).as_str(), &redis_pool).await;

        HttpResponse::Ok().finish()
    }

    else {
        HttpResponse::Forbidden().body(NAME_OR_EMAIL_ALREADY_IN_USE)
    }
}

#[get("verify")]
async fn user_verify(db_pool: Data<Pool>, info: web::Query<User>) -> HttpResponse {

    let user = info.into_inner();
    let email = user.email;
    let email_verification_code = user.email_verification_code;

    if email.is_some() && email_verification_code.is_some() {
        if let Ok(()) = database::user_verify(&db_pool, email.unwrap(), email_verification_code.unwrap()).await {
            HttpResponse::Ok().body(EMAIL_VERIFIED)
        }
        else {
            HttpResponse::Forbidden().finish()
        }
    }
    else {
        HttpResponse::Forbidden().finish()
    }
}

#[post("password-reset")]
async fn user_password_reset(db_pool: Data<Pool>, user_from_request: web::Form<User>,) -> HttpResponse {

    let user_from_request = user_from_request.into_inner();
    if user_from_request.password.is_none()
        || user_from_request.email.is_none()
        || user_from_request.password_reset_code.is_none()  {
        return HttpResponse::Forbidden().body(ACCESS_DENIED)
    }

    let email = user_from_request.email.unwrap();
    let hashed_password = utils::apply_hash(user_from_request.password).unwrap();
    let code = user_from_request.password_reset_code.unwrap();

    if let Ok(()) = database::user_set_password(&db_pool, email, hashed_password, code).await {
        HttpResponse::Ok().body(PASSWORD_CHANGE_SUCCESSFUL)
    }

    else {
        HttpResponse::Forbidden().finish()
    }
}

#[get("password-reset")]
async fn user_generate_password_reset_code(db_pool: Data<Pool>, user_from_request: web::Query<User>) -> HttpResponse {

    let email = user_from_request.into_inner().email;

    if email.is_none() {
        return HttpResponse::Forbidden().finish();
    }

    let code = utils::generate_short_code().to_string();

    if let Ok(_) = database::user_set_password_change_code(&db_pool, email.unwrap(), code).await {
        HttpResponse::Ok().body(PASSWORD_RESET_CODE_HAS_BEEN_SENT)
    }

    else {
        HttpResponse::Forbidden().body(INVALID_EMAIL)
    }
}

#[get("")]
async fn users_query(db_pool: Data<Pool>, query: web::Query<QueryOptions>) -> HttpResponse {

    let query = query.into_inner();

    if query.name.is_none() || query.limit.is_none() || query.offset.is_none() {
        return HttpResponse::NotFound().finish()
    }

    let name = query.name.unwrap();

    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(10);

    if let Ok(users) = database::users_query(&*name, offset, limit, "users", &db_pool).await {
        HttpResponse::Ok().json(users)
    }

    else {
        HttpResponse::NotFound().finish()
    }
}

#[post("{id}/change-role")]
async fn user_change_role(path: web::Path<(i32,)>, auth: BearerAuth, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    if let Ok(manager) = database::user_get_from_token(&**db_pool, auth.token()).await {

        if manager.id == Option::from(path.0) {
            return HttpResponse::Forbidden().finish()
        }

        if manager.role != Option::from(MANAGER_ROLE) {
            return HttpResponse::Forbidden().finish()
        }

        if let Ok(promoted) = database::user_get(&**db_pool, Option::from(path.0)).await {
            if manager.team != promoted.team {
                return HttpResponse::Forbidden().finish()
            }
            let new_role = if promoted.role == Option::from(MANAGER_ROLE) { PLAYER_ROLE } else { MANAGER_ROLE };
            if let Ok(_) = database::user_set_role(&**db_pool, promoted.id, Option::from(new_role)).await {
                let _ = redis::del(format!("{}{}", CACHE_KEY_USER_PROFILE, promoted.id.unwrap_or(0)).as_str(), &**redis_pool).await;
                return HttpResponse::Ok().finish()
            }
        }

    }

    HttpResponse::Forbidden().finish()
}

#[post("update-subscription")]
async fn user_update_subscription(req: HttpRequest, mut payload: web::Bytes, db_pool: Data<Pool>) -> HttpResponse {

    dotenv().ok();
    let payload_str = std::str::from_utf8(&*payload).unwrap();

    if let Some(signature) = req.headers().get("Stripe-Signature") {

        let secret = env::var("STRIP_WEBHOOK_SECRET").unwrap_or(String::new());

        if let Ok(event) = Webhook::construct_event(payload_str, signature.to_str().unwrap_or_default(), &*secret) {
            match event.data.object {
                EventObject::InvoicePaid(data) => {
                    if let Ok(_) = database::renew_premium(&db_pool, data.customer_email).await {
                        return HttpResponse::Ok().finish()
                    }
                }
                _ => { return HttpResponse::Ok().finish() }
            }
        }
    }


    HttpResponse::InternalServerError().finish()
}

#[get("subscription-management-link")]
async fn user_get_subscription_management_link() -> HttpResponse {
    dotenv().ok();

    let link : String = env::var("SUBSCRIPTION_MANAGEMENT_LINK").unwrap_or(String::new());

    HttpResponse::Ok().body(link)
}

//**************************************************************************************************
// TEAM RELATED ROUTES
//**************************************************************************************************

#[get("{id}")]
async fn team_fetch(path: web::Path<(i32,)>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    // 1. Find out the cache key for the request.
    let cache_key = format!("{}{}", CACHE_KEY_TEAM_PROFILE, path.0);

    // 2.If Redis is available and key is set, load the response from there.
    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    // 3. Otherwise, load from the DB.
    else if let Ok(team) = database::team_get(&db_pool, Option::from(path.0)).await {
        // 4. If Redis is available, save response to Redis.
        redis::save_json(&team, &cache_key, &redis_pool).await;
        HttpResponse::Ok().json(team)
    }

    else {
        HttpResponse::NotFound().finish()
    }
}

#[get("{id}/squad")]
async fn team_get_squad(path: web::Path<(i32,)>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    // 1. Find out the cache key for the request.
    let cache_key = format!("{}{}", CACHE_KEY_SQUAD, path.0);

    // 2.If Redis is available and key is set, load the response from there.
    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    // 3. Otherwise, load from the DB.
    else if let Ok(squad_members) = database::team_get_squad(&db_pool, Option::from(path.0)).await {
        // 4. If Redis is available, save response to Redis.
        redis::save_json(&squad_members, &cache_key, &redis_pool).await;
        HttpResponse::Ok().json(squad_members)
    }

    else {
        HttpResponse::NotFound().finish()
    }
}

#[put("")]
async fn team_create(team_from_request: web::Form<Team>, auth: BearerAuth, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let token = auth.token();

    if let Ok(user) = database::user_get_from_token(&db_pool, token).await {

        // 1. Is the user already in a team? If so, cancel.
        if user.team.is_some() {
            return HttpResponse::Forbidden().body(GOTTA_LEAVE_TEAM_FIRST)
        }

        let team_name = team_from_request.into_inner().name;

        if team_name.is_none() {
            return HttpResponse::Forbidden().body(ACCESS_DENIED)
        }

        if let Ok(new_team_id) = database::team_insert(&db_pool, team_name.clone().unwrap(), user.id.unwrap()).await {

            // 2. Get ID of the newly created team, so we can assign the player to it.
            if new_team_id.is_none() {
                HttpResponse::Forbidden().body(ACCESS_DENIED)
            }

            else {

                //3. Assign player to his new team.

                // 3.a Clear cache for user profile.
                let _ = redis::del(format!("{}{}", CACHE_KEY_USER_PROFILE, user.id.unwrap_or(0)).as_str(), &redis_pool).await;

                if let Ok(_) = database::user_set_team(&db_pool, user.id, new_team_id, None).await {

                    //4. Assign new manager role to user
                    if let Ok(_) = database::user_set_role(&db_pool, user.id, Option::from(MANAGER_ROLE)).await {
                        let _ = redis::del_keys_with_pattern(format!("{}{}:*", CACHE_KEY_USER_TEAM_HISTORY,
                                                 user.id.unwrap_or_default()).as_str(), &redis_pool).await;
                        HttpResponse::Ok().body(format!("{}{}", TEAM_CHANGE_SUCCESSFUL, team_name.unwrap()))

                    }

                    else {

                        HttpResponse::Forbidden().body(ACCESS_DENIED)

                    }
                }
                else {
                    HttpResponse::Forbidden().body(ACCESS_DENIED)
                }
            }
        }

        else {

            HttpResponse::Forbidden().body(ACCESS_DENIED)

        }
    }

    else {

        HttpResponse::Forbidden().finish()

    }
}

#[get("{id}/rewards")]
async fn team_get_rewards(path: web::Path<(i32,)>, query: web::Query<QueryOptions>, db_pool: Data<Pool>) -> HttpResponse {

    if query.team_id.is_none() {
        return HttpResponse::Forbidden().finish()
    }

    let mut my_points: Option<i32> = None;
    let mut their_points: Option<i32> = None;

    if let Ok(them) = database::team_get(&db_pool, Option::from(path.0)).await {
        their_points = them.points;
    }

    if let Ok(me) = database::team_get(&db_pool, query.team_id).await {
        my_points = me.points;
    }

    if my_points.is_none() || their_points.is_none() {
        return HttpResponse::Forbidden().finish()
    }

    let my_points = my_points.unwrap();
    let their_points = their_points.unwrap();

    let rewards = utils::calculate_rewards(my_points, their_points);

    HttpResponse::Ok().json(
        Rewards {
            rewards_for_win: rewards.0,
            rewards_for_draw: rewards.1,
            rewards_for_loss: rewards.2,
        }
    )
}

#[post("")]
async fn team_update(team_from_request: web::Form<Team>, auth: BearerAuth, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let team_from_request = team_from_request.into_inner();

    if team_from_request.id.is_none() {
        return HttpResponse::Forbidden().finish()
    }

    if let Ok(user) = database::user_get_from_token(&db_pool, auth.token()).await {
        if
            user.team.is_none()
            || (user.role.unwrap_or(PLAYER_ROLE) != MANAGER_ROLE)
            ||  user.team.is_none()
            || (user.team != team_from_request.id) {
            // User has no team, doesn't belong to this one or is not manager. Cancel.
            return HttpResponse::Forbidden().finish()
        }

        if let Ok(_) = database::team_update(&team_from_request, &db_pool).await {

            // Clear Redis cache.
            let cache_key = format!("{}{}", CACHE_KEY_TEAM_PROFILE, team_from_request.id.unwrap());

            let _ = redis::del(&cache_key, &redis_pool).await;
            HttpResponse::Ok().finish()
        }

        else {
            HttpResponse::Forbidden().finish()
        }
    }

    else {
        HttpResponse::Forbidden().finish()
    }
}

#[post("{id}/join")]
async fn team_join(path: web::Path<(i32,)>, auth: BearerAuth, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let token = auth.token();

    if let Ok(user) = database::user_get_from_token(&db_pool, token).await {
        // 1. Is the user already in a team? If so, cancel.
        if user.team.is_some() {
            return HttpResponse::Forbidden().body(GOTTA_LEAVE_TEAM_FIRST)
        }

        //2. Is the team public?
        if let Ok(target_team) = database::team_get(&db_pool, Option::from(path.0)).await {

            if target_team.is_public.unwrap_or(false) {

                if let Ok(_) = database::user_set_team(&db_pool, user.id, target_team.id, None).await {

                    // Clear Redis cache for user profile and team squad.
                    let _ = redis::del(format!("{}{}", CACHE_KEY_SQUAD, target_team.id.unwrap_or(0)).as_str(), &redis_pool).await;
                    let _ = redis::del(format!("{}{}", CACHE_KEY_USER_PROFILE, user.id.unwrap_or(0)).as_str(), &redis_pool).await;
                    let _ = redis::del_keys_with_pattern(format!("{}{}:*", CACHE_KEY_USER_TEAM_HISTORY, user.id.unwrap_or_default()).as_str(), &redis_pool).await;
                    return HttpResponse::Ok().body(format!("{}{}", TEAM_CHANGE_SUCCESSFUL, target_team.name.unwrap_or("".to_string())))
                }
                else {
                    return HttpResponse::Forbidden().finish()
                }
            }
        }
    }
    HttpResponse::Forbidden().finish()
}

//**************************************************************************************************
// INVITATIONS RELATED ROUTES
//**************************************************************************************************

#[put("")]
async fn invitations_create(invitation_from_request: web::Form<Invitation>, auth: BearerAuth, db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();

    if let Ok(inviting_user) = database::user_get_from_token(&db_pool, token).await {

        if inviting_user.role.unwrap_or(PLAYER_ROLE) != MANAGER_ROLE || inviting_user.team.is_none() {
            return HttpResponse::Forbidden().finish();
        }

        let inviting_team = inviting_user.team;

        if inviting_user.id == invitation_from_request.user_id || inviting_team.is_none() {
            return HttpResponse::Forbidden().finish();
        }

        if let Ok(_) = database::invitation_insert(invitation_from_request.user_id, inviting_team, &db_pool).await {
            return HttpResponse::Ok().finish()
        }

        return HttpResponse::Forbidden().finish()
    }

    HttpResponse::Forbidden().finish()
}

#[post("{id}/accept")]
async fn invitations_accept(path: web::Path<(i32,)>, auth: BearerAuth, db_pool: Data<Pool>,redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let token = auth.token();

    if let Ok(accepting_user) = database::user_get_from_token(&db_pool, token).await {

        if accepting_user.team.is_some() {
            return HttpResponse::Forbidden().body(GOTTA_LEAVE_TEAM_FIRST)
        }

        if let Ok(invitation) = database::invitations_get(Option::from(path.0), &db_pool).await {

            if invitation.user_id != accepting_user.id {
                return HttpResponse::Forbidden().finish();
            }

            if let Ok(_) = database::invitation_delete(&invitation.id, &db_pool).await {

                if let Ok(_) = database::user_set_team(&db_pool, accepting_user.id, invitation.team_id, accepting_user.team).await {

                    let _ = redis::del(format!("{}{}", CACHE_KEY_USER_PROFILE, accepting_user.id.unwrap_or(0)).as_str(), &redis_pool).await;
                    let _ = redis::del(format!("{}{}", CACHE_KEY_SQUAD, invitation.team_id.unwrap_or(0)).as_str(), &redis_pool).await;
                    let _ = redis::del_keys_with_pattern(format!("{}{}:*", CACHE_KEY_USER_TEAM_HISTORY,
                                                                 accepting_user.id.unwrap_or_default()).as_str(), &redis_pool).await;

                    return HttpResponse::Ok().body(INVITATION_ACCEPTED)
                }
            }
        }

        return HttpResponse::Forbidden().finish()
    }

    HttpResponse::Forbidden().finish()
}

#[delete("{id}")]
async fn invitations_delete(path: web::Path<(i32,)>, auth: BearerAuth, db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();

    if let Ok(deleting_user) = database::user_get_from_token(&db_pool, token).await {

        if let Ok(invitation) = database::invitations_get(Option::from(path.0), &db_pool).await {

            let can_delete =
                invitation.user_id == deleting_user.id
                    || (deleting_user.role == Option::from(MANAGER_ROLE) && deleting_user.team == invitation.team_id);

            if !can_delete {
                return HttpResponse::Forbidden().finish();
            }

            if let Ok(_) = database::invitation_delete(&invitation.id, &db_pool).await {
                return HttpResponse::Ok().body(INVITATION_REJECTED)
            }
        }

        return HttpResponse::Forbidden().finish()
    }

    HttpResponse::Forbidden().finish()
}

#[get("")]
async fn invitations_get(query: web::Query<QueryOptions>,auth: BearerAuth, db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();

    if let Ok(token_owner) = database::user_get_from_token(&db_pool, token).await {

        // Load authenticated user's invitation by default, otherwise, load all invitations from team
        // with team_id.

        if query.team_id.is_some() {

            if token_owner.team != query.team_id {
                return HttpResponse::Forbidden().finish();
            }

            if let Ok(invitations) = database::invitations_get_list(None, query.team_id, &db_pool).await {
                return HttpResponse::Ok().json(invitations)
            }
        }

        if let Ok(invitations) = database::invitations_get_list(token_owner.id, None, &db_pool).await {
            return HttpResponse::Ok().json(invitations)
        }

        return HttpResponse::Ok().finish()
    }

    HttpResponse::Forbidden().finish()
}