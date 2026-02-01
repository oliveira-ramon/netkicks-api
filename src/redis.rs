use deadpool_redis::redis::{AsyncCommands, SetExpiry, SetOptions};
use deadpool_redis::{redis::cmd, Config, Pool, PoolError, Runtime};
use dotenvy::dotenv;
use redis::AsyncIter;
use serde::Serialize;
use std::env;

pub const CACHE_EXPIRY_PERIOD: u64 = 43200;
pub const COUNTRY_LIST_CACHE_EXPIRY_PERIOD: u64 = 7200;
pub const TWO_HOURS_IN_SECONDS: u64 = 7200;
pub const CACHE_KEY_USER_PROFILE: &str = "user:";
pub const CACHE_KEY_MATCH: &str = "match:";
pub const CACHE_KEY_TEAM_PROFILE: &str = "team:";
pub const CACHE_KEY_SQUAD: &str = "squad:";
pub const CACHE_KEY_USER_TOKEN: &str = "user:token:";
pub const CACHE_KEY_USER_MATCH_HISTORY: &str = "user:match-history:";
pub const CACHE_KEY_TEAM_MATCH_HISTORY: &str = "team:match-history:";
pub const CACHE_KEY_USER_TEAM_HISTORY: &str = "user:team-history:";
pub const CACHE_KEY_TEAM_MATCHES: &str = "team:matches:latest:";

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

pub async fn set_with_expiration(key: &str, value: &str, redis_pool: Option<deadpool_redis::Pool>, expiration: u64) -> Option<String> {
    if let Some(pool) = redis_pool {
        if let Ok(mut redis_client) = pool.get().await {
            let options = SetOptions::default().with_expiration(SetExpiry::EX(expiration));
            if let Ok(value) = redis_client.set_options(key, value, options).await {
                Some(value)
            }
            else { None }
        }
        else { None }
    }
    else { None }
}

pub async fn save_json<T>(entity: &T, cache_key: &str, redis_pool: &Option<Pool>) where T: Serialize + ?Sized {
    if let Ok(serialized) = serde_json::to_string(&entity) {
        set(
            &*cache_key,
            &*serialized,
            redis_pool
        ).await;
    }
}

pub async fn del_keys_with_pattern(pattern: &str, redis_pool: &Option<Pool>) -> Result<(), PoolError> {

    if let Some(pool) = redis_pool {
        if let Ok(mut conn) = pool.get().await {

            let mut keys: AsyncIter<String> = conn.scan_match(pattern).await?;

            while let Some(key) = keys.next_item().await {
                let k = key.unwrap_or_default();
                let _ = del(&k, &redis_pool).await;
            }

            return Ok(())
        }
    }
    Err(PoolError::Closed)
}