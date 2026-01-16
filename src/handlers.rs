use crate::authentication::authorize;
use crate::messages::*;
use crate::models::*;
use crate::redis;
use crate::redis::{TEAM_PROFILE_KEY, TEAM_SQUAD_KEY, USER_PROFILE_KEY, USER_TOKEN};
use crate::{database, utils};
use actix_web::web::Data;
use actix_web::{delete, get, post, put, web, HttpResponse};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use deadpool_postgres::Pool;
use deadpool_redis::redis::AsyncCommands;
use sha2::Digest;
use crate::database::team_get;
//***********************************
// USER RELATED ROUTES
//***********************************

#[post("auth")]
async fn user_auth(mut user_from_request: web::Form<User>,db_pool: Data<Pool>,redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    if (user_from_request.password.is_none()) {
        return HttpResponse::Unauthorized().finish()
    }

    let hashed_password = utils::apply_hash(user_from_request.password.clone());
    user_from_request.password = hashed_password.clone();

    if let Ok(mut user) = database::user_get_from_password(&db_pool, user_from_request.email.clone(), &hashed_password).await {
        let auth_token = Option::from(utils::generate_token());

        if let Ok(()) = database::user_set_token(&db_pool, user.id, &auth_token).await {
            user.token = auth_token;

            // 1. Store token also in Redis if Redis is available.
            let cache_key = format!("{}{}", USER_TOKEN, user.id.unwrap_or(0));
            redis::set(&*cache_key, user.token.clone().unwrap_or(String::new()).as_str(), &redis_pool).await;

            // 2. Update last login date, but don't care whether it works or not.
            let _ = database::user_set_last_login(&db_pool, user.id.unwrap_or(0)).await;

            // 3. Clear user data on Redis.
            let cache_key = format!("{}{}", USER_PROFILE_KEY, user.id.unwrap_or(0));
            redis::del(&*cache_key, &redis_pool).await;

            return HttpResponse::Ok().json(user)
        }
        return HttpResponse::Ok().json(user)
    }

    HttpResponse::Forbidden().body(CANT_LOGIN)
}

#[put("")]
async fn user_create (mut user_from_request: web::Form<User>,db_pool: Data<Pool>,) -> HttpResponse {

    if let Ok(()) = database::user_insert(&user_from_request.into_inner(), &db_pool).await {
        HttpResponse::Ok().body(CREATION_SUCCESSFUL)
    }

    else {
        HttpResponse::Forbidden().body(INVALID_EMAIL)
    }
}

#[get("{id}")]
async fn user_fetch(path: web::Path<(i32,)>,db_pool: Data<Pool>,redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    // 1. Find out the cache key for the request.
    let cache_key = format!("{}{}", USER_PROFILE_KEY, path.0);

    // 2.If Redis is available and key is set, load the response from there.
    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    // 3. Otherwise, load from the DB.
    else if let Ok(mut user) = database::user_get(&db_pool, path.0).await {
        // 4. If Redis is available, save response to Redis.
        redis::save_json(&user, &cache_key, &redis_pool).await;
        HttpResponse::Ok().json(user)
    }

    else {
        HttpResponse::NotFound().finish()
    }
}

//users/1/leave
#[post("{id}/leave-team")]
async fn user_leave_team(auth: BearerAuth,path: web::Path<(i32,)>,redis_pool: Data<Option<deadpool_redis::Pool>>,db_pool: Data<Pool>) -> HttpResponse {

    if !authorize(auth.token(), path.0, &redis_pool, &db_pool).await {

        return HttpResponse::Unauthorized().finish()

    }

    if let Ok(user) = database::user_get_from_token(&db_pool, auth.token()).await {

        if user.team.is_none() {
            return HttpResponse::Forbidden().finish()
        }

        if let Ok(_) = database::user_set_team(&db_pool, user.id, None, user.team).await {
            return HttpResponse::Ok().finish()
        }

        else {
            return HttpResponse::Forbidden().finish()
        }

    }

    HttpResponse::Forbidden().finish()
}

#[post("")]
async fn user_update (mut user_from_request: web::Form<User>,auth: BearerAuth,db_pool: Data<Pool>,redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    if !authorize(auth.token(), user_from_request.id.unwrap_or(0), &redis_pool, &db_pool).await {
        return HttpResponse::Unauthorized().finish()
    }

    if user_from_request.id.is_none() {
        return HttpResponse::Forbidden().body(ACCESS_DENIED)
    }

    // if user_from_request.id.unwrap() != path.0 {
    //     return HttpResponse::Forbidden().body(ACCESS_DENIED)
    // }

    let mut user_from_request = user_from_request.into_inner();
    let mut is_user_premium = false;

    // 1. Check if user is premium, so we can apply restrictions on what he/she wants to update.
    if let Ok(value) = database::user_get_premium_end_date(&db_pool, user_from_request.id.unwrap()).await {
        if value.is_some() {
            is_user_premium = utils::check_premium_status(value).unwrap_or(false);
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
async fn user_password_reset (db_pool: Data<Pool>,mut user_from_request: web::Form<User>,) -> HttpResponse {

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
async fn user_generate_password_reset_code(db_pool: Data<Pool>, user_from_request: web::Query<User>)-> HttpResponse {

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
async fn user_query(db_pool: Data<Pool>, query: web::Query<QueryOptions>) -> HttpResponse {

    let query = query.into_inner();

    if query.name.is_none() || query.limit.is_none() || query.offset.is_none() {

        return HttpResponse::NotFound().finish()
    }

    let name = query.name.unwrap();

    let mut offset: i32 = 0;
    let mut limit: i32 = 0;

    if let Ok(value) = query.offset.unwrap().trim().parse::<i32>() {
        offset = value;
    }
    else { return HttpResponse::NotFound().finish() }

    if let Ok(value) = query.limit.unwrap().trim().parse::<i32>() {
        limit = value;
    }
    else { return HttpResponse::NotFound().finish() }

    if let Ok(users) = database::query(&*name, offset, limit, "users", &db_pool).await {
        HttpResponse::Ok().json(users)
    }

    else {
        HttpResponse::NotFound().finish()
    }
}

//***********************************
// TEAM RELATED ROUTES
//***********************************

#[get("{id}")]
async fn team_fetch(path: web::Path<(i32,)>, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    // 1. Find out the cache key for the request.
    let cache_key = format!("{}{}", TEAM_PROFILE_KEY, path.0);

    // 2.If Redis is available and key is set, load the response from there.
    if let Some(value) = redis::get(&*cache_key, &redis_pool).await {
        HttpResponse::Ok()
            .append_header(("content-type", "application/json"))
            .append_header(("x-redis-cache", "hit"))
            .body(value)
    }

    // 3. Otherwise, load from the DB.
    else if let Ok(team) = database::team_get(&db_pool, path.0).await {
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
    let cache_key = format!("{}{}", TEAM_SQUAD_KEY, path.0);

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
async fn team_create(mut team_from_request: web::Form<Team>,auth: BearerAuth, db_pool: Data<Pool>, redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

    let token = auth.token();

    if let Ok(user) = database::user_get_from_token(&db_pool, token).await {

        // 1. Is the user already in a team? If so, cancel.
        if (user.team.is_some()) {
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
                if let Ok(_) = database::user_set_team(&db_pool, user.id, new_team_id, None).await {

                    //4. Assign new manager role to user
                    if let Ok(_) = database::user_set_role(&db_pool, user.id, Option::from(MANAGER_ROLE)).await {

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

#[post("")]
async fn team_update(team_from_request: web::Form<Team>,auth: BearerAuth,db_pool: Data<Pool>,redis_pool: Data<Option<deadpool_redis::Pool>>) -> HttpResponse {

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
async fn team_join(path: web::Path<(i32,)>,auth: BearerAuth,db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();

    if let Ok(user) = database::user_get_from_token(&db_pool, token).await {
        // 1. Is the user already in a team? If so, cancel.
        if (user.team.is_some()) {
            return HttpResponse::Forbidden().body(GOTTA_LEAVE_TEAM_FIRST)
        }

        //2. Is the team public?
        if let Ok(target_team) = database::team_get(&db_pool, path.0).await {

            if target_team.is_public.unwrap_or(false) {

                if let Ok(_) = database::user_set_team(&db_pool, user.id, target_team.id, None).await {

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

//***********************************
// INVITATIONS RELATED ROUTES
//***********************************

#[put("")]
async fn invitation_create(mut invited_user_from_request: web::Form<User>, auth: BearerAuth, db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();

    if let Ok(inviting_user) = database::user_get_from_token(&db_pool, token).await {

        if inviting_user.role.unwrap_or(PLAYER_ROLE) != MANAGER_ROLE || inviting_user.team.is_none() {
            return HttpResponse::Forbidden().finish();
        }

        let inviting_team = inviting_user.team;

        if inviting_user.id == invited_user_from_request.id || inviting_team.is_none() {
            return HttpResponse::Forbidden().finish();
        }

        if let Ok(_) = database::invitation_insert(invited_user_from_request.id, inviting_team, &db_pool).await {
            return HttpResponse::Ok().finish()
        }

        return HttpResponse::Forbidden().finish()
    }

    HttpResponse::Forbidden().finish()
}

#[post("{id}/accept")]
async fn invitation_accept(path: web::Path<(i32,)>, auth: BearerAuth, db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();

    if let Ok(accepting_user) = database::user_get_from_token(&db_pool, token).await {

        if accepting_user.team.is_some() {
            return HttpResponse::Forbidden().body(GOTTA_LEAVE_TEAM_FIRST)
        }

        if let Ok(invitation) = database::invitation_get(Option::from(path.0), &db_pool).await {

            if invitation.user_id != accepting_user.id {
                return HttpResponse::Forbidden().finish();
            }

            if let Ok(_) = database::invitation_delete(&invitation.id, &db_pool).await {
                if let Ok(_) = database::user_set_team(&db_pool, accepting_user.id, invitation.team_id, accepting_user.team).await {
                    return HttpResponse::Ok().body(INVITATION_ACCEPTED)
                }
            }
        }

        return HttpResponse::Forbidden().finish()
    }

    HttpResponse::Forbidden().finish()
}

#[delete("{id}")]
async fn invitation_delete(path: web::Path<(i32,)>, auth: BearerAuth, db_pool: Data<Pool>) -> HttpResponse {

    let token = auth.token();

    if let Ok(deleting_user) = database::user_get_from_token(&db_pool, token).await {

        if let Ok(invitation) = database::invitation_get(Option::from(path.0), &db_pool).await {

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