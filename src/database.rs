use crate::messages::{ACCESS_DENIED, INVALID_EMAIL, NAME_OR_EMAIL_ALREADY_IN_USE};
use crate::models::{Invitation, Match, MatchEvent, MatchQueryOptions, QueryResultItem, Team, TeamHistoryRecord, TeamMember, User, UserMatchHistoryRecord, MANAGER_ROLE, PREMIUM_TEAM_REQUIRED_MININUM_PREMIUM_PLAYERS};
use crate::utils;
use actix_web::error::{ErrorBadRequest, ErrorForbidden, ErrorInternalServerError, ErrorNotFound};
use actix_web::Error;
use chrono::NaiveDateTime;
use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod, Runtime};
use dotenvy::dotenv;
use std::env;
use std::option::Option;
use struct_iterable::Iterable;
use tokio_pg_mapper::FromTokioPostgresRow;
use tokio_postgres::types::ToSql;
use tokio_postgres::NoTls;

pub const RANK_RECORDS_LIMIT:i32 = 500;

pub const MATCH_ADD_EVENT: &str = "UPDATE matches SET events = COALESCE(events, '[]'::jsonb) || '[serialized_event]'::jsonb WHERE id = $1;";
pub const MATCH_ADD_MATCH_HISTORY_RECORD_FOR_USER: &str = "INSERT INTO user_match_history(user_id, match_id, home_team_id, away_team_id, points_rewarded, goals, assists, passes, minutes_played, home_goals, away_goals, steals) \
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12);";
pub const MATCH_GET: &str = "SELECT
    matches.*,
    (SELECT name FROM teams WHERE id = matches.home_team) as home_team_name,
    (SELECT name FROM teams WHERE id = matches.away_team) as away_team_name,
    (SELECT logo_url FROM teams WHERE id = matches.home_team) as home_team_logo_url,
    (SELECT logo_url FROM teams WHERE id = matches.away_team) as away_team_logo_url,
    (SELECT name FROM servers WHERE id = matches.server) as server_name,
    (SELECT ip FROM servers WHERE id = matches.server) as ip,
    (SELECT port FROM servers WHERE id = matches.server) as port,
    (SELECT country FROM servers WHERE id = matches.server) as country
FROM matches WHERE id = $1 OR token = $2;";
pub const MATCH_GET_EVENTS: &str = "SELECT
    m.id as match_id,
    elem.value ->> 'event_type' as event_type,
    elem.value ->> 'user_id' as user_id,
    elem.value ->> 'user_name' as user_name,
    elem.value ->> 'team_id' as team_id,
    elem.value ->> 'team_name' as team_name,
    elem.value ->> 'time' as time,
    elem.value ->> 'extra' as extra
FROM
    matches AS m,
    jsonb_array_elements(m.events) AS elem
WHERE
    m.id=$1
    [additional_where_clause];";

pub const MATCH_SEARCH_QUERY: &str = "SELECT
    matches.*,
    (SELECT name FROM teams WHERE id = matches.home_team) as home_team_name,
    (SELECT name FROM teams WHERE id = matches.away_team) as away_team_name,
    (SELECT logo_url FROM teams WHERE id = matches.home_team) as home_team_logo_url,
    (SELECT logo_url FROM teams WHERE id = matches.away_team) as away_team_logo_url,
    (SELECT name FROM servers WHERE id = matches.server) as server_name,
    (SELECT ip FROM servers WHERE id = matches.server) as ip,
    (SELECT port FROM servers WHERE id = matches.server) as port,
    (SELECT country FROM servers WHERE id = matches.server) as country
FROM matches
[where_clause]
OFFSET [offset] LIMIT [limit];";
pub const MATCH_INSERT: &str = "INSERT INTO matches(away_team, home_team, server, duration, name, token) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id;";

pub const TEAM_GET: &str = "SELECT * FROM teams WHERE id = $1;";
pub const TEAM_GET_SQUAD: &str = "SELECT
    users.id,
    users.name,
    users.position,
    users.role,
    users.points,
    (SELECT sum(user_team_history.goals) FROM user_team_history WHERE user_team_history.user_id = users.id AND user_team_history.team_id=$1) AS goals,
    (SELECT sum(user_team_history.assists) FROM user_team_history WHERE user_team_history.user_id = users.id AND user_team_history.team_id=$1) AS assists,
    (SELECT sum(user_team_history.matches) FROM user_team_history WHERE user_team_history.user_id = users.id AND user_team_history.team_id=$1) AS matches,
    (SELECT user_team_history.joined_date FROM user_team_history WHERE user_team_history.user_id = users.id AND user_team_history.team_id=$1 ORDER by user_team_history.id DESC LIMIT 1) AS joined_date
    FROM users, user_team_history
    WHERE users.team=$1
    GROUP BY users.id
    ORDER BY users.name ASC;";
pub const INCREMENT_FIELD: &str = "UPDATE [table] SET [attribute] = [attribute] + [amount] WHERE id = $1;";
pub const USER_INCREMENT_POINTS: &str = "UPDATE users SET points = points + [value] WHERE id = $1;";
pub const USER_INCREMENT_STATISTICS_IN_USER_TEAM_HISTORY: &str =
"UPDATE user_team_history
SET goals = goals + $1, assists = assists + $2, matches = matches + 1
WHERE user_team_history.id = (SELECT id FROM user_team_history WHERE user_id = $3 AND left_date IS NULL ORDER BY id DESC LIMIT 1);";

pub const USER_GET: &str = "SELECT * FROM users WHERE id = $1;";
pub const USER_GET_TEAM_HISTORY: &str = "SELECT
    user_team_history.id,
    user_team_history.user_id,
    user_team_history.team_id,
    user_team_history.goals,
    user_team_history.assists,
    user_team_history.matches,
    user_team_history.joined_date,
    user_team_history.left_date,
    teams.name as team_name,
    teams.country as team_country
FROM user_team_history, teams
WHERE user_team_history.user_id = teams.id AND user_team_history.user_id = $1
ORDER BY joined_date DESC
LIMIT [limit] OFFSET [offset];";

// pub const USER_GET_LATEST_MATCHES: &str = "SELECT DISTINCT m.id as id, m.home_team, m.away_team, m.home_goals, m.away_goals, m.created_on, m.duration FROM matches AS m, jsonb_array_elements(m.events) AS elem WHERE elem.value ->> 'user_id' = '[user_id]' ORDER BY m.created_on DESC OFFSET [offset] LIMIT [limit];";
pub const USER_GET_PAST_MATCHES: &str = "SELECT * FROM user_match_history WHERE user_id = $1 ORDER BY created_on DESC OFFSET [offset] LIMIT [limit];";

pub const USER_GET_FROM_PASSWORD: &str = "SELECT * FROM users WHERE email = $1 AND password = $2 AND email_verification_code IS NULL;";
pub const USER_GET_FROM_TOKEN: &str = "SELECT * FROM users WHERE token = $1;";
pub const USER_GET_HAS_CHANGED_NAME: &str = "SELECT has_changed_name FROM users WHERE id = $1;";
pub const USER_GET_NAME: &str = "SELECT name FROM users WHERE id = $1;";
pub const USER_GET_TOKEN: &str = "SELECT token FROM users WHERE id = $1;";
pub const USER_GET_PREMIUM_END_DATE: &str = "SELECT premium_ends_on FROM users WHERE id = $1;";
pub const USER_SET_TOKEN: &str = "UPDATE users SET token = $1 WHERE id = $2;";
pub const USER_SET_PASSWORD: &str = "UPDATE users SET password = $1, password_reset_code = NULL WHERE email = $2 AND password_reset_code = $3;";
pub const USER_SET_PASSWORD_RESET_CODE: &str = "UPDATE users SET password_reset_code = $1 WHERE email = $2;";
pub const USER_SET_ROLE: &str = "UPDATE users SET role = $1 WHERE id = $2;";
pub const USER_SET_TEAM: &str = "UPDATE users SET team = $1, role = 0 WHERE id = $2;";
pub const USER_UPDATE_HISTORY_LEFT_DATE: &str = "UPDATE user_team_history SET left_date = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM user_team_history WHERE user_id = $1 ORDER BY id DESC LIMIT 1);";
pub const USER_UPDATE_HISTORY_JOIN_DATE: &str = "INSERT INTO user_team_history (user_id, team_id) VALUES ($1, $2);";

pub const USER_SET_LAST_LOGIN: &str = "UPDATE users SET last_login_on = CURRENT_TIMESTAMP WHERE id = $1;";
pub const USER_VERIFY_EMAIL: &str = "UPDATE users SET email_verification_code=NULL WHERE email= $1 and email_verification_code = $2;";
pub const USER_INSERT: &str = "INSERT INTO users(email, password, name, email_verification_code) VALUES ($1, $2, $3, $4) RETURNING id;;";
pub const USER_RENEW_PREMIUM: &str = "UPDATE users SET premium_ends_on = premium_ends_on + INTERVAL '30 days' WHERE email = $1;";
pub const USER_SEARCH_QUERY: &str = "SELECT * FROM {table} WHERE name LIKE LOWER('%{name}%') ORDER BY name ASC OFFSET {offset} LIMIT {limit};";

pub const TEAM_GET_NAME: &str = "SELECT name FROM teams WHERE id=$1";
pub const TEAM_GET_POINTS: &str = "SELECT points FROM teams WHERE id=$1";
pub const TEAM_GET_NUM_OF_PREMIUM_PLAYERS: &str = "SELECT count(id) FROM users WHERE team = $1 AND premium_ends_on >= CURRENT_TIMESTAMP;";
pub const TEAM_GET_FROM_NAME: &str = "SELECT id FROM teams WHERE name=$1";
pub const TEAM_GET_MANAGERS: &str = "SELECT id FROM users WHERE team = $1 AND role = 1;";
pub const TEAM_SET_ALL_MANAGERS: &str = "UPDATE users SET role = 1 WHERE team = $1;";
pub const TEAM_SET_POINTS: &str = "UPDATE teams SET points = points + $1 WHERE id = $2;";
pub const TEAM_INSERT: &str = "INSERT INTO teams(name, creator) VALUES ($1, $2) RETURNING id;";
pub const INVITATION_INSERT: &str = "INSERT INTO invitations(user_id, team_id) VALUES ($1, $2);";
pub const INVITATION_DELETE: &str = "DELETE FROM invitations WHERE id=$1;";
pub const INVITATION_GET_LIST: &str = "SELECT invitations.id, invitations.user_id, invitations.team_id, users.name AS user_name, teams.name AS team_name FROM invitations, users, teams WHERE invitations.user_id = users.id AND invitations.team_id = teams.id AND [field]=$1;";

// Creates a deadpool instance.
pub fn get_pool() -> Pool {
    dotenv().ok();

    let mut db_config = tokio_postgres::Config::new();

    db_config.host(env::var("DATABASE_HOST").expect("DATABASE_HOST must be set"));
    db_config.dbname(env::var("DATABASE_NAME").expect("DATABASE_NAME must be set"));
    db_config.user(env::var("DATABASE_USER").expect("DATABASE_USER must be set"));
    db_config.password(env::var("DATABASE_PASSWORD").expect("DATABASE_PASSWORD must be set"));

    let manager_config = ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    };

    let pool_size : usize = env::var("DATABASE_POOL_MAX_SIZE")
        .unwrap_or("24".parse().unwrap()).parse().unwrap();

    let manager = Manager::from_config(db_config, NoTls, manager_config);
    Pool::builder(manager)
        .max_size(pool_size)
        .runtime(Runtime::Tokio1)
        .build()
        .unwrap()
}

pub async fn get_client(pool: &&Pool) -> Result<deadpool::managed::Object<Manager>, Error> {
    match pool.get().await {
        Ok(conn) => { Ok(conn) }
        Err(e) => { Err(ErrorInternalServerError(e.to_string())) }
    }
}

pub async fn match_get(pool: &Pool, id: Option<i32>, token: Option<String>) -> Result<Match, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(MATCH_GET).await {
        if let Ok(row) = client.query_one(&statement, &[&id, &token]).await {
            Ok(Match::from_row_custom(row))
        }

        else { Err(ErrorNotFound("")) }
    }

    else { Err(ErrorInternalServerError("")) }

}

pub async fn match_add_event(event: &MatchEvent, match_id: i32, pool: &Pool) -> Result<(), Error> {

    let client = get_client(&pool).await?;

    if let Ok(serialized_event) = serde_json::to_string(event) {

        let query = MATCH_ADD_EVENT.replace("[serialized_event]", serialized_event.as_str());

        if let Ok(_) = client.execute(&query, &[&match_id]).await {

            return Ok(());
        }

    }

    Err(ErrorInternalServerError(""))
}

pub async fn match_get_events(pool: &Pool, match_id: Option<i32>, user_id: Option<i32>) -> Result<Vec<MatchEvent>, Error> {

    let client = get_client(&pool).await?;

    let mut events: Vec<MatchEvent> = Vec::new();

    let mut query = MATCH_GET_EVENTS.to_string();

    if user_id.is_some() {
        query = MATCH_GET_EVENTS.replace("[additional_where_clause]", "AND elem.value ->> 'user_id' = '[user_id]'");
        query = query.replace("[user_id]", user_id.unwrap_or_default().to_string().as_str());
    }
    else {
        query = MATCH_GET_EVENTS.replace("[additional_where_clause]", "");
    }

    if let Ok(rows) = client.query(&query.to_string(), &[&match_id]).await {
        for row in rows {
            events.push(MatchEvent::from_row_custom(row));
        }
        return Ok(events)
    }

    Err(ErrorInternalServerError(""))
}

pub async fn match_update(m: &Match, pool: &Pool) -> Result<(), Error> {

    let mut parameter_count = 1;
    let mut values: Vec<&(dyn ToSql + Sync)> = Vec::new();
    let mut sets: Vec<String> = Vec::new();
    let mut id: std::option::Option<i32> = None;

    for (field_name, field_value) in m.iter() {
        if field_name == "id" {
            id = *field_value.downcast_ref::<Option<i32>>().unwrap_or(&None);
            continue;
        }

        if field_value.downcast_ref::<Option<i32>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<i32>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;

        }

        else if field_value.downcast_ref::<Option<bool>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<bool>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;
        }

        else if field_value.downcast_ref::<Option<String>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<String>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;
        }

    }

    let sets = sets.join(",");

    let update_query = format!("UPDATE matches SET {} WHERE id=${}", sets, parameter_count);

    values.push(&id);

    let client = get_client(&pool).await?;

    match client.execute(&update_query, &values).await {
        Ok(_) => {
            Ok(())
        }
        Err(_) => {
            Err(ErrorForbidden(NAME_OR_EMAIL_ALREADY_IN_USE))
        }
    }
}

pub async fn match_insert(m: &Match, match_token: &String, pool: &Pool) -> Result<(), Error> {

    let client = get_client(&pool).await?;
    if m.home_team.is_none() ||  m.away_team.is_none()
        || m.server.is_none() || m.duration.is_none() {
        return Err(ErrorInternalServerError("")) ;
    }

    match client.execute(MATCH_INSERT, &[&m.home_team, &m.away_team, &m.server, &m.duration, &m.name, &match_token]).await {
        Ok(_) => { return Ok(()) }
        Err(e) => {
            let a = e.as_db_error();
            return  Err(ErrorInternalServerError(e.to_string()))
        }
    }

    Err(ErrorForbidden(""))
    // if let Ok(_) = client.execute(MATCH_INSERT, &[&m.home_team, &m.away_team, &m.server, &m.duration, &m.name, &match_token]).await {
    //     Ok(())
    // }
    // else {
    //     Err(ErrorForbidden(""))
    // }
}

pub async fn matches_query(match_query: &MatchQueryOptions, pool: &Pool) -> Result<Vec<Match>, Error> {

    let mut results: Vec<Match> = Vec::new();

    let client = get_client(&pool).await?;

    let mut query: String = MATCH_SEARCH_QUERY.to_string();

    let mut values: &[&(dyn ToSql + Sync)] = &[&match_query.team_id];

    let mut where_clause = format!("WHERE 1=1");

    if match_query.is_training.is_some() {
        where_clause = format!("{} AND is_training={}", where_clause, match_query.is_training.unwrap());
    }

    if match_query.has_finished.unwrap_or(false) {
        where_clause = format!("{} AND time >= duration", where_clause);
    }

    if match_query.not_full.is_some() && match_query.not_full.unwrap() {
        where_clause = format!("{} AND num_players < max_players", where_clause);
    }

    if match_query.team_id.is_some() {
        where_clause = format!("{}{}", where_clause.clone(), " AND (away_team = $1 OR home_team = $1)").as_str().parse()?;
    }
    else {
        values = &[];
    }

    query = query.replace("[where_clause]", &*where_clause);
    query = query.replace("[offset]", match_query.offset.unwrap_or(0).to_string().as_str());
    query = query.replace("[limit]", match_query.limit.unwrap_or(25).to_string().as_str());

    if let Ok(statement) = client.prepare(&*query).await {
        if let Ok(rows) = client.query(&statement, values).await {
            for row in rows {
                results.push(Match::from_row_custom(row));
            }
        }

        else { return Err(ErrorNotFound("")) }
    }

    Ok(results)
}

pub async fn increment_field(entity_id: i32, table: &str, attribute: &str, amount: i32, pool: &Pool) -> Result<(), Error> {

    let client = get_client(&pool).await?;

    let mut query = INCREMENT_FIELD.replace("[attribute]", attribute);
    query = query.replace("[table]", table);
    query = query.replace("[amount]", amount.to_string().as_str());

    if let Ok(_) = client.execute(&query, &[&entity_id]).await {
        return Ok(())
    }

    Err(ErrorInternalServerError(""))
}

pub async fn user_add_to_match_history(pool: &Pool, record: &UserMatchHistoryRecord) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    match  client.execute(MATCH_ADD_MATCH_HISTORY_RECORD_FOR_USER, &[
        &record.user_id,
        &record.match_id,
        &record.home_team_id,
        &record.away_team_id,
        &record.points_rewarded,
        &record.goals,
        &record.assists,
        &record.passes,
        &record.minutes_played,
        &record.home_goals,
        &record.away_goals,
        &record.steals,
    ]).await {
        Ok(_) => {
            if let Ok(rows) = client.query(USER_INCREMENT_STATISTICS_IN_USER_TEAM_HISTORY,
                                           &[
                                               &record.goals,
                                               &record.assists,
                                               &record.user_id]).await {
                return Ok(())
            }
            Err(ErrorInternalServerError(""))
        }
        Err(e) => {
            Err(ErrorInternalServerError(e.to_string()))
        }
    }
}

pub async fn user_get(pool: &Pool, id: Option<i32>) -> Result<User, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(USER_GET).await {

        if let Ok(row) = client.query_one(&statement, &[&id]).await {

            let mut user = User::from_row_custom(row);

            if user.team.is_some() {
                if let Ok(row) = client.query_one(TEAM_GET_NAME, &[&user.team.unwrap()]).await {
                    user.team_name = row.try_get("name").ok();
                }
            }

            user.level = Option::from(utils::calculate_player_level(user.points.unwrap_or(0.0)).to_string());

            Ok(user)
        }

        else { Err(ErrorNotFound("")) }
    }

    else { Err(ErrorInternalServerError("")) }
}

pub async fn user_get_team_history(pool: &Pool, id: i32, offset: i32, limit: i32) -> Result<Vec<TeamHistoryRecord>, Error> {

    let client = get_client(&pool).await?;

    let mut query = USER_GET_TEAM_HISTORY.to_string();
    query = query.replace("[limit]", limit.to_string().as_str());
    query = query.replace("[offset]", offset.to_string().as_str());

    if let Ok(statement) = client.prepare(&*query).await {

        if let Ok(rows) = client.query(&statement, &[&id]).await {
            let mut records: Vec<TeamHistoryRecord> = Vec::new();

            for row in rows {

                let mut record = TeamHistoryRecord::from_row_custom(row);

                records.push(record);
            }

            Ok(records)
        }

        else { Err(ErrorNotFound("")) }
    }

    else { Err(ErrorInternalServerError("")) }
}

pub async fn user_get_past_matches(pool: &Pool, id: i32, offset: i32, limit: i32) -> Result<Vec<UserMatchHistoryRecord>, Error> {

    let client = get_client(&pool).await?;
    let mut latest_matches: Vec<UserMatchHistoryRecord> = Vec::new();

    let mut query = USER_GET_PAST_MATCHES.replace("[offset]", offset.to_string().as_str());
    query = query.replace("[limit]", limit.to_string().as_str());

    if let Ok(statement) = client.prepare(&*query).await {
        if let Ok(records) = client.query(&statement, &[&id]).await {
            for row in records {

                let mut m = UserMatchHistoryRecord::from_row_custom(row);

                if let Ok(team) = team_get(pool, m.away_team_id).await {
                    m.away_team_name = team.name;
                    m.away_team_logo = team.logo_url;
                }

                if let Ok(team) = team_get(pool, m.home_team_id).await {
                    m.home_team_name = team.name;
                    m.home_team_logo = team.logo_url;
                }

                latest_matches.push(m);
            }
        }
    }

    Ok(latest_matches)
}

pub async fn user_get_from_password(pool: &Pool, email: Option<String>, password: &Option<String>) -> Result<User, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(USER_GET_FROM_PASSWORD).await {

        let email = email.unwrap_or(String::new());
        let password = password.clone().unwrap_or(String::new());

        if let Ok(row) = client.query_one(&statement, &[&email, &password]).await {
            Ok(User::from_row_custom(row))
        }
        else {
            Err(ErrorForbidden(""))
        }
    }

    else { Err(ErrorInternalServerError("")) }
}

pub async fn user_get_from_token(pool: &Pool, token: &str) -> Result<User, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(USER_GET_FROM_TOKEN).await {

        if let Ok(row) = client.query_one(&statement, &[&token]).await {
            Ok(User::from_row_custom(row))
        }
        else {
            Err(ErrorForbidden(""))
        }
    }

    else { Err(ErrorInternalServerError("")) }
}

pub async fn user_increment_points(user_id: i32, value: &f32, pool: &Pool) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    let query = USER_INCREMENT_POINTS.replace("[value]", value.to_string().as_str());

    if let Ok(_) = client.query(&query, &[&user_id]).await {
        Ok(())
    }

    else { Err(ErrorInternalServerError("")) }
}

pub async fn user_verify(pool: &Pool, email: String, email_verification_code: String) -> Result<(), Error> {

    let client = get_client(&pool).await?;

    if let Ok(num_rows_affected) = client.execute(USER_VERIFY_EMAIL, &[&email, &email_verification_code]).await {
        println!("rows affected: {}", num_rows_affected);
        if num_rows_affected > 0 {
            Ok(())
        }
        else {
            Err(ErrorForbidden(""))
        }
    }

    else { Err(ErrorForbidden("")) }
}

pub async fn user_get_name_has_changed(pool: &Pool, id: i32) -> Result<bool, Error> {

    let client = get_client(&pool).await?;

    if let Ok(row) = client.query_one(USER_GET_HAS_CHANGED_NAME, &[&id]).await {
        let has_changed_name: Option<bool> = row.try_get("has_changed_name").ok();
        Ok(has_changed_name.unwrap_or(false))
    }

    else { Ok(false) }
}

pub async fn user_get_token(pool: &Pool, user_id_from_path: i32) -> Result<Option<String>, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(USER_GET_TOKEN).await {

        if let Ok(row) = client.query_one(&statement, &[&user_id_from_path]).await {

           let stored_token =  row.try_get("token").unwrap_or(None);

           Ok(stored_token)

        }

        else { Err(ErrorNotFound("")) }
    }

    else { Err(ErrorInternalServerError(""))  }
}

pub async fn user_get_premium_end_date(pool: &Pool, id: i32) -> Result<Option<NaiveDateTime>, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(USER_GET_PREMIUM_END_DATE).await {

        if let Ok(row) = client.query_one(&statement, &[&id]).await {
            Ok(row.try_get("premium_ends_on").ok())
        }

        else { Err(ErrorForbidden("")) }

    }

    else { Err(ErrorForbidden("")) }
}

pub async fn user_set_token(pool: &Pool, user_id: Option<i32>, token: &Option<String>) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    if user_id.is_none() || token.is_none(){
        return Err(ErrorForbidden(""))
    }

    if let Ok(_) = client.execute(USER_SET_TOKEN, &[&token, &user_id]).await {
        Ok(())
    }

    else { Err(ErrorForbidden("")) }
}

pub async fn user_set_last_login(pool: &Pool, user_id: i32) -> Result<(), Error>{
    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(USER_SET_LAST_LOGIN).await {
        let _ = client.query_one(&statement, &[&user_id]).await;
        Ok(())
    }

    else {
        Err(ErrorInternalServerError(""))
    }
}

pub async fn user_set_password(pool: &Pool, email: String, new_password: String, code: String) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    if let Ok(rows) = client.execute(USER_SET_PASSWORD, &[&new_password, &email, &code]).await {
        if rows > 0 {
            Ok(())
        }
        else {
            Err(ErrorInternalServerError(""))
        }
    }
    else {
        Err(ErrorInternalServerError(""))
    }
}

pub async fn user_set_password_change_code(pool: &Pool, email: String, code: String) -> Result<(), Error> {
    let client = get_client(&pool).await?;
    if let Ok(rows) = client.execute(USER_SET_PASSWORD_RESET_CODE, &[&code, &email]).await {
        if rows > 0 {
            Ok(())
        }
        else {
            Err(ErrorForbidden(INVALID_EMAIL))
        }
    }
    else {
        Err(ErrorForbidden(ACCESS_DENIED))
    }
}

pub async fn user_set_role(pool: &Pool, user_id: Option<i32>, role: Option<i32>) -> Result<(), Error> {

    let client = get_client(&pool).await?;

    if let Ok(_) = client.execute(USER_SET_ROLE, &[&role, &user_id]).await {
        Ok(())
    }
    else {
        Err(ErrorInternalServerError(""))
    }
}

pub async fn user_set_team(pool: &Pool, user_id: Option<i32>, new_team_id: Option<i32>, old_team_id: Option<i32>) -> Result<(), Error> {

    let client = get_client(&pool).await?;

    // 1. Set user team value on users table to NULL.
    if let Ok(_) = client.execute(USER_SET_TEAM, &[&new_team_id, &user_id]).await {

        if new_team_id.is_some() {
            //2. User is joining team, add record to user_team_history.
            let _ = client.execute(USER_UPDATE_HISTORY_JOIN_DATE, &[&user_id, &new_team_id]).await;

            //2.1. If new team has no managers (for example: abandoned public team), make this player manager.
            if new_team_id.is_some() {
                if let Err(_) = client.query_one(TEAM_GET_MANAGERS, &[&new_team_id]).await {
                    let _ = client.execute(USER_SET_ROLE, &[&MANAGER_ROLE, &user_id]).await;
                }
            }
        }

        else {
            //3. User is leaving team, set "left_date" record to appropriate row on user_team_history.
            let _ = client.execute(USER_UPDATE_HISTORY_LEFT_DATE, &[&user_id]).await;

            //4. If user was the last manager, make all other players also managers.
            if old_team_id.is_some() {
                if let Err(_) = client.query_one(TEAM_GET_MANAGERS, &[&old_team_id]).await {
                    let _ = client.execute(TEAM_SET_ALL_MANAGERS, &[&old_team_id]).await;
                }
            }
        }

        Ok(())

    }

    else {
        Err(ErrorInternalServerError(""))
    }

}

pub async fn user_insert(user: &User, pool: &Pool) -> Result<(), Error> {

    if user.email.clone().unwrap_or(String::new()).len() < 5 {
        // a@b.cd is acceptable
        return Err(ErrorBadRequest(INVALID_EMAIL))
    }

    let client = get_client(&pool).await?;

    let hashed_password = utils::apply_hash(user.password.clone());
    let name = utils::generate_name(user.email.clone().unwrap_or(String::from("player")));
    let email_verification_code = utils::generate_short_code();

    if let Ok(r) = client.execute(USER_INSERT, &[&user.email, &hashed_password, &name, &email_verification_code]).await {
        println!("{:?}", r);
        Ok(())
    }

    else {
        Err(ErrorForbidden(INVALID_EMAIL))
    }
}

pub async fn user_update(user: &User, pool: &Pool) -> Result<(), Error> {

    let mut parameter_count = 1;
    let mut values: Vec<&(dyn ToSql + Sync)> = Vec::new();
    let mut sets: Vec<String> = Vec::new();
    let mut id = None;
    for (field_name, field_value) in user.iter() {
        if field_name == "id" {
            id = *field_value.downcast_ref::<Option<i32>>().unwrap_or(&None);
            continue;
        }

        if field_name == "name" && field_value.downcast_ref::<Option<String>>().unwrap_or(&None).is_some() {
            sets.push("has_changed_name=true".to_string());
        }

        if field_value.downcast_ref::<Option<i32>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<i32>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;

        }

        else if field_value.downcast_ref::<Option<String>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<String>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;
        }

    }

    let sets = sets.join(",");

    let update_query = format!("UPDATE users SET {} WHERE id=${}", sets, parameter_count);

    values.push(&id);

    let client = get_client(&pool).await?;

    match client.execute(&update_query, &values).await {
        Ok(_) => {
            Ok(())
        }
        Err(_) => {
            Err(ErrorForbidden(NAME_OR_EMAIL_ALREADY_IN_USE))
        }
    }
}

pub async fn users_query(name: &str, offset: i32, limit: i32, table: &str, pool: &Pool) -> Result<Vec<QueryResultItem>, Error> {

    let client = get_client(&pool).await?;

    let query = USER_SEARCH_QUERY.replace("{name}", name);
    let query = query.replace("{offset}", offset.to_string().as_str());
    let query = query.replace("{limit}", limit.to_string().as_str());
    let query = query.replace("{table}", table);
    match client.query(&query, &[]).await {
        Ok(rows) => {
            let mut results: Vec<QueryResultItem> = Vec::new();
            for row in rows.iter() {
                if table == "users" {
                    let mut user = User::from_row_custom(row.clone());

                    if user.team.is_some() {
                        if let Ok(row) = client.query_one(TEAM_GET_NAME, &[&user.team.unwrap()]).await {
                            user.team_name = row.try_get("name").ok();
                        }
                    }

                    results.push(
                        QueryResultItem::from_user(user)
                    );
                }
            }
            Ok(results)
        }
        Err(e) => {
            println!("{}", e);
            Err(ErrorForbidden(ACCESS_DENIED))
        }
    }
}

pub async fn team_get(pool: &Pool, id: Option<i32>) -> Result<Team, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(TEAM_GET).await {

        if let Ok(row) = client.query_one(&statement, &[&id]).await {

            let mut team = Team::from_row_custom(row);

            team.creator_name = None;

            if let Ok(row) = client.query_one(USER_GET_NAME, &[&team.creator]).await {
                team.creator_name = row.try_get("name").ok();
            }

            if let Ok(row) = client.query_one(TEAM_GET_NUM_OF_PREMIUM_PLAYERS, &[&id]).await {
                let num_premium_players: i64 = row.try_get("count").ok().unwrap_or(0);
                team.is_premium = Option::from(num_premium_players >= PREMIUM_TEAM_REQUIRED_MININUM_PREMIUM_PLAYERS);
            }

            Ok(team)
        }

        else { Err(ErrorNotFound("")) }
    }

    else { Err(ErrorInternalServerError("")) }
}

pub async fn team_get_points(pool: &Pool, team_id: Option<i32>) -> Result<Option<i32>, Error> {
    let client = get_client(&pool).await?;

    if let Ok(points) = client.query_one(TEAM_GET_POINTS, &[&team_id]).await {
        Ok(points.try_get("points").ok())
    }
    else { Err(ErrorInternalServerError("")) }
}

pub async fn team_get_squad(pool: &Pool, team_id: Option<i32>) -> Result<Vec<TeamMember>, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(TEAM_GET_SQUAD).await {

        if let Ok(rows) = client.query(&statement,&[&team_id]).await {

            let mut members: Vec<TeamMember> = Vec::with_capacity(rows.len());

            for row in rows {

                let mut member = TeamMember::from_row_custom(&row);

                member.goals = row.try_get("goals").ok().unwrap_or(0);
                member.assists = row.try_get("assists").ok().unwrap_or(0);
                member.matches = row.try_get("matches").ok().unwrap_or(0);
                member.joined_date = utils::format_naive_time(row.try_get("joined_date").ok());
                member.level = Option::from(utils::calculate_player_level(member.points.unwrap_or(0.0)).to_string());

                members.push(member);

            }

            return Ok(members)

        }
        Err(ErrorInternalServerError(""))
    }
    else { Err(ErrorInternalServerError("")) }
}

pub async fn team_insert(pool: &Pool, team_name: String, user_id: i32) -> Result<Option<i32>, Error> {
    let client = get_client(&pool).await?;

    if let Ok(_) = client.execute(TEAM_INSERT, &[&team_name, &user_id]).await {

        if let Ok(row) = client.query_one(TEAM_GET_FROM_NAME, &[&team_name]).await {
            let team_name: Option<i32> = row.try_get("id").ok();
            return Ok(team_name)
        }

        else {
            return Err(ErrorForbidden(ACCESS_DENIED))
        }
    }

    Err(ErrorForbidden(ACCESS_DENIED))
}

pub async fn team_update(team: &Team, pool: &Pool) -> Result<(), Error> {

    let mut parameter_count = 1;
    let mut values: Vec<&(dyn ToSql + Sync)> = Vec::new();
    let mut sets: Vec<String> = Vec::new();
    let mut id = None;

    // Do not update these fields:

    for (field_name, field_value) in team.iter() {
        if field_name == "id" {
            id = *field_value.downcast_ref::<Option<i32>>().unwrap_or(&None);
            continue;
        }

        if field_value.downcast_ref::<Option<i32>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<i32>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;

        }

        else if field_value.downcast_ref::<Option<bool>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<bool>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;
        }

        else if field_value.downcast_ref::<Option<String>>().unwrap_or(&None).is_some() {
            values.push(field_value.downcast_ref::<Option<String>>().unwrap_or(&None));
            sets.push(format!("{}=${}", field_name, parameter_count));
            parameter_count += 1;
        }
    }

    let sets = sets.join(",");

    let update_query = format!("UPDATE teams SET {} WHERE id=${}", sets, parameter_count);

    values.push(&id);

    let client = get_client(&pool).await?;

    match client.execute(&update_query, &values).await {
        Ok(_) => {
            Ok(())
        }
        Err(_) => {
            Err(ErrorForbidden(NAME_OR_EMAIL_ALREADY_IN_USE))
        }
    }
}

pub async fn team_add_points(pool: &Pool, points: Option<i32>, team_id: Option<i32>) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    if let Ok(_) = client.execute(TEAM_SET_POINTS, &[&points, &team_id]).await {
        Ok(())
    }
    else { Err(ErrorInternalServerError("")) }
}

pub async fn invitation_insert(invited_user_id: Option<i32>, inviting_team_id: Option<i32>, pool: &Pool) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    if let Ok(_) = client.execute(INVITATION_INSERT, &[&invited_user_id, &inviting_team_id]).await {
        return Ok(())
    }

    Err(ErrorForbidden(ACCESS_DENIED))
}

pub async fn invitation_delete(invitation_id: &Option<i32>, pool: &Pool) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    if let Ok(rows) = client.execute(INVITATION_DELETE, &[&invitation_id]).await {
        if rows > 0 {
            return Ok(())
        }
    }

    Err(ErrorForbidden(ACCESS_DENIED))
}

pub async fn invitations_get(invitation_id: Option<i32>, pool: &Pool) -> Result<Invitation, Error> {
    let client = get_client(&pool).await?;

    let query_field = "invitations.id";
    let value = invitation_id;

    let query = INVITATION_GET_LIST.replace("[field]", query_field);

    if let Ok(row) = client.query_one(&query, &[&value]).await {
        if let Ok(invitation) = Invitation::from_row(row) {
            return Ok(invitation)
        }
    }

    Err(ErrorForbidden(ACCESS_DENIED))
}

pub async fn invitations_get_list(user_id: Option<i32>, team_id: Option<i32>, pool: &Pool) -> Result<Vec<Invitation>, Error> {
    let client = get_client(&pool).await?;

    let mut invitations: Vec<Invitation> = Vec::new();
    let mut query_field = "team_id";
    let mut value = team_id;

    if user_id.is_some() {
        query_field = "user_id";
        value = user_id;
    }

    let query = INVITATION_GET_LIST.replace("[field]", query_field);

    if let Ok(rows) = client.query(&query, &[&value]).await {
        for invitation in rows {
            if let Ok(invitation) = Invitation::from_row(invitation) {
                invitations.push(invitation);
            }
        }
    }

    Ok(invitations)
}

pub async fn renew_premium( pool: &Pool, customer_email: Option<String>) -> Result<(), Error> {
    let client = get_client(&pool).await?;

    if let Ok(rows) = client.query(USER_RENEW_PREMIUM, &[&customer_email]).await {
        Ok(())
    }
    else
    {
        Err(ErrorForbidden(ACCESS_DENIED))
    }


}
