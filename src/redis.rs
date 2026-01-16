use deadpool_redis::redis::{AsyncCommands, SetExpiry, SetOptions};
use deadpool_redis::{redis::cmd, Config, Pool, Runtime};
use dotenvy::dotenv;
use serde::Serialize;
use std::env;

pub const CACHE_EXPIRY_PERIOD: u64 = 86400;
pub const USER_PROFILE_KEY: &str = "user:";
pub const TEAM_PROFILE_KEY: &str = "team:";
pub const TEAM_SQUAD_KEY: &str = "team:squad";
pub const USER_TOKEN: &str = "user:token:";

pub fn get_redis_pool() -> Option<Pool> {
    dotenv().ok();
    if let Ok(url) = env::var("REDIS_URL") {
        let config = Config::from_url(url);
        config.create_pool(Some(Runtime::Tokio1)).ok()
    }
    else { None }
}

pub async fn del(key: &str, redis_pool: &Option<Pool>) -> Option<String> {
    if let Some(pool) = redis_pool {
        if let Ok(mut conn) = pool.get().await {
            if let Ok(value) = cmd("DEL").arg(&[key]).query_async(&mut conn).await {
                Some(value)
            }
            else { None }
        }
        else { None }
    }
    else { None }
}

pub async fn get(key: &str, redis_pool: &Option<Pool>) -> Option<String> {
    if let Some(pool) = redis_pool {
        if let Ok(mut conn) = pool.get().await {
            if let Ok(value) = cmd("GET").arg(&[key]).query_async(&mut conn).await {
                Some(value)
            }
            else { None }
        }
        else { None }
    }
    else { None }
}

pub async fn set(key: &str, value: &str, redis_pool: &Option<Pool>) -> Option<String> {
    if let Some(pool) = redis_pool {
        if let Ok(mut redis_client) = pool.get().await {
            let options = SetOptions::default().with_expiration(SetExpiry::EX(CACHE_EXPIRY_PERIOD));
            if let Ok(value) = redis_client.set_options(key, value, options).await {
                Some(value)
            }
            else { None }
        }
        else { None }
    }
    else { None }
}

pub async fn save_json<T>(entity: &T, cache_key: &str, redis_pool: &Option<Pool>) where T: Serialize {
    if let Ok(serialized) = serde_json::to_string(&entity) {
        set(
            &*cache_key,
            &*serialized,
            redis_pool
        ).await;
    }
}
