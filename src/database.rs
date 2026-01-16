use crate::messages::{ACCESS_DENIED, INVALID_EMAIL, NAME_OR_EMAIL_ALREADY_IN_USE};
use crate::models::{Invitation, SearchResult, SquadMember, Team, User, MANAGER_ROLE};
use crate::utils;
use actix_web::error::{ErrorBadRequest, ErrorForbidden, ErrorInternalServerError, ErrorNotFound};
use actix_web::{Error, HttpResponse};
use chrono::{NaiveDate, NaiveDateTime};
use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod, Runtime};
use dotenvy::dotenv;
use std::env;
use std::option::Option;
use std::time::SystemTime;
use struct_iterable::Iterable;
use tokio_pg_mapper::FromTokioPostgresRow;
use tokio_postgres::types::ToSql;
use tokio_postgres::NoTls;

pub const TEAM_GET: &str = "SELECT * FROM teams WHERE id = $1;";
pub const TEAM_GET_SQUAD: &str = "SELECT
    users.id,
    users.name,
    users.position,
    users.role,
    (SELECT sum(user_history.goals) FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=$1) AS goals,
    (SELECT sum(user_history.assists) FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=$1) AS assists,
    (SELECT sum(user_history.matches) FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=$1) AS matches,
    (SELECT user_history.joined_date FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=$1 ORDER by user_history.id DESC LIMIT 1) AS joined_date
    FROM users, user_history
    WHERE team=$1
    GROUP BY users.id
    ORDER BY users.name ASC;";
pub const USER_GET: &str = "SELECT * FROM users WHERE id = $1;";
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
pub const USER_UPDATE_HISTORY_LEFT_DATE: &str = "UPDATE user_history SET left_date = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM user_history WHERE user_id = $1 ORDER BY id DESC LIMIT 1);";
pub const USER_UPDATE_HISTORY_JOIN_DATE: &str = "INSERT INTO user_history (user_id, team_id) VALUES ($1, $2);";

pub const USER_SET_LAST_LOGIN: &str = "UPDATE users SET last_login_on = CURRENT_TIMESTAMP WHERE id = $1;";
pub const USER_VERIFY_EMAIL: &str = "UPDATE users SET email_verification_code=NULL WHERE email= $1 and email_verification_code = $2;";
pub const USER_INSERT: &str = "INSERT INTO users(email, password, name, email_verification_code) VALUES ($1, $2, $3, $4);";
pub const USER_HISTORY_GET_SUM_GOALS: &str = "SELECT goals FROM user_history WHERE user_id = $1 AND team_id = $2;";
pub const USER_HISTORY_GET_SUM_ASSISTS: &str = "SELECT assists FROM user_history WHERE user_id = $1 AND team_id = $2;";
pub const USER_HISTORY_GET_SUM_MATCHES: &str = "SELECT matches FROM user_history WHERE user_id = $1 AND team_id = $2;";
pub const USER_HISTORY_GET_LAST_JOIN_DATE: &str = "SELECT joined_date FROM user_history WHERE user_id=$1 AND team_id=$2 ORDER BY id DESC LIMIT 1;";
pub const SEARCH_QUERY: &str = "SELECT * FROM {table} WHERE name LIKE LOWER('%{name}%') OFFSET {offset} LIMIT {limit};";

pub const TEAM_GET_NAME: &str = "SELECT name FROM teams WHERE id=$1";
pub const TEAM_GET_FROM_NAME: &str = "SELECT id FROM teams WHERE name=$1";
pub const TEAM_GET_MANAGERS: &str = "SELECT id FROM users WHERE team = $1 AND role = 1;";
pub const TEAM_SET_ALL_MANAGERS: &str = "UPDATE users SET role = 1 WHERE team = $1;";
pub const TEAM_INSERT: &str = "INSERT INTO teams(name, creator) VALUES ($1, $2) RETURNING id;";
pub const INVITATION_INSERT: &str = "INSERT INTO invitations(user_id, team_id) VALUES ($1, $2);";
pub const INVITATION_DELETE: &str = "DELETE FROM invitations WHERE id=$1;";
pub const INVITATION_GET: &str = "SELECT * FROM invitations WHERE id=$1;";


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

pub async fn query(name: &str, offset: i32, limit: i32, table: &str, pool: &Pool) -> Result<Vec<SearchResult>, Error> {

    let client = get_client(&pool).await?;

    let query = SEARCH_QUERY.replace("{name}", name);
    let query = query.replace("{offset}", offset.to_string().as_str());
    let query = query.replace("{limit}", limit.to_string().as_str());
    let query = query.replace("{table}", table);
    match client.query(&query, &[]).await {
        Ok(rows) => {
            let mut results: Vec<SearchResult> = Vec::new();
            for row in rows.iter() {
                if table == "users" {
                    let mut user = User::from_row_custom(row.clone());

                    if user.team.is_some() {
                        if let Ok(row) = client.query_one(TEAM_GET_NAME, &[&user.team.unwrap()]).await {
                            user.team_name = row.try_get("name").ok();
                        }
                    }

                    results.push(
                        SearchResult::from_user(user)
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

pub async fn user_get(pool: &Pool, id: i32) -> Result<User, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(USER_GET).await {

        if let Ok(row) = client.query_one(&statement, &[&id]).await {

            let mut user = User::from_row_custom(row);

            if user.team.is_some() {
                if let Ok(row) = client.query_one(TEAM_GET_NAME, &[&user.team.unwrap()]).await {
                    user.team_name = row.try_get("name").ok();
                }
            }

            Ok(user)
        }

        else { Err(ErrorNotFound("")) }
    }

    else { Err(ErrorInternalServerError("")) }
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
        client.query_one(&statement, &[&user_id]).await;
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
            //2. User is joining team, add record to user_history.
            let _ = client.execute(USER_UPDATE_HISTORY_JOIN_DATE, &[&user_id, &new_team_id]).await;

            //2.1. If new team has no managers (for example: abandoned public team), make this player manager.
            if new_team_id.is_some() {
                if let Err(_) = client.query_one(TEAM_GET_MANAGERS, &[&new_team_id]).await {
                    let _ = client.execute(USER_SET_ROLE, &[&MANAGER_ROLE, &user_id]).await;
                }
            }
        }

        else {
            //3. User is leaving team, set "left_date" record to appropriate row on user_history.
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

    if (user.email.clone().unwrap_or(String::new()).len() < 5) {
        // a@b.cd is acceptable
        return Err(ErrorBadRequest(INVALID_EMAIL))
    }

    let client = get_client(&pool).await?;

    let hashed_password = utils::apply_hash(user.password.clone());
    let name = utils::generate_name(user.email.clone().unwrap_or(String::from("player")));
    let email_verification_code = utils::generate_short_code();

    if let Ok(_) = client.execute(USER_INSERT, &[&user.email, &hashed_password, &name, &email_verification_code]).await {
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
    for (field_name, mut field_value) in user.iter() {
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

pub async fn team_get(pool: &Pool, id: i32) -> Result<Team, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(TEAM_GET).await {

        if let Ok(row) = client.query_one(&statement, &[&id]).await {

            let mut team = Team::from_row_custom(row);

            team.creator_name = None;

            if let Ok(row) = client.query_one(USER_GET_NAME, &[&team.creator]).await {

                team.creator_name = row.try_get("name").ok();

            }

            Ok(team)
        }

        else { Err(ErrorNotFound("")) }
    }

    else { Err(ErrorInternalServerError("")) }
}

pub async fn team_get_squad(pool: &Pool, team_id: Option<i32>) -> Result<Vec<SquadMember>, Error> {

    let client = get_client(&pool).await?;

    if let Ok(statement) = client.prepare(TEAM_GET_SQUAD).await {

        if let Ok(rows) = client.query(&statement,&[&team_id]).await {

            let mut members: Vec<SquadMember> = Vec::with_capacity(rows.len());

            for row in rows {

                let mut member = SquadMember::from_row_custom(&row);

                member.goals = row.try_get("goals").ok().unwrap_or(0);
                member.assists = row.try_get("assists").ok().unwrap_or(0);
                member.matches = row.try_get("matches").ok().unwrap_or(0);
                member.joined_date = utils::format_naive_time(row.try_get("joined_date").ok());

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

pub async fn team_update(user: &Team, pool: &Pool) -> Result<(), Error> {

    let mut parameter_count = 1;
    let mut values: Vec<&(dyn ToSql + Sync)> = Vec::new();
    let mut sets: Vec<String> = Vec::new();
    let mut id = None;

    // Do not update these fields:


    for (field_name, mut field_value) in user.iter() {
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

pub async fn invitation_get(invitation_id: Option<i32>, pool: &Pool) -> Result<Invitation, Error> {
    let client = get_client(&pool).await?;

    if let Ok(row) = client.query_one(INVITATION_GET, &[&invitation_id]).await {
        if let Ok(invitation) = Invitation::from_row(row) {
            return Ok(invitation)
        }
    }

    Err(ErrorForbidden(ACCESS_DENIED))
}