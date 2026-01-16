use crate::redis::USER_TOKEN;
use crate::{database, redis};
use deadpool_redis::Pool;
use std::option::Option;

pub async fn authorize(
        header_token: &str,
        user_id_from_path: i32,
        redis_pool: &Option<Pool>,
        db_pool: &deadpool_postgres::Pool,
    ) -> bool {

    let mut stored_token = None;
    // 1. Is token stored on Redis? Does it match the request token?
    let cache_key = format!("{}{}", USER_TOKEN, user_id_from_path);
    if let Some(redis_stored_token) =  redis::get(&*cache_key, redis_pool).await {
        let mut stored_token = Some(redis_stored_token);
        let does_match_request_token = stored_token.is_some() && header_token == stored_token.unwrap();
        if (does_match_request_token) {
             return true
        }
        else { stored_token = None; }
    }

    // 2. No, fetch it from the DB.
     if stored_token.is_none() {
        stored_token = database::user_get_token(db_pool, user_id_from_path).await.unwrap_or(None);
    }

    // 3. Compare the stored token with the provided Header token.
    stored_token.is_some() && header_token == stored_token.unwrap()
}