use crate::redis;
use deadpool_redis::redis::AsyncCommands;
use tokio_schedule::{every, Job};
use crate::database::RANK_RECORDS_LIMIT;
use crate::models::{QueryResultItem, ALLOWED_PLAYER_POSITIONS};
use crate::redis::TWO_HOURS_IN_SECONDS;

pub async fn refresh_rankings(period: u32, db_pool: deadpool_postgres::Pool, redis_pool: deadpool_redis::Pool) {
    let every_second = every(period)
        .seconds()
        .perform(|| async {

            let mut countries: Vec<String> = Vec::new();

            if let Some(countries_redis) = redis::get("countries", &Some(redis_pool.clone())).await {
                countries = countries_redis.split(",").map(|s| s.to_string()).collect();
            }
            else {
                let db_client = db_pool.get().await.unwrap();
                if let Ok(rows) = db_client.query("SELECT DISTINCT country FROM users", &[]).await {
                    for row in rows {
                        if let Ok(country) = row.try_get::<&str, String>("country") {
                            countries.push(country);
                        }
                    }
                    let serialized = countries.join(",");
                    redis::set_with_expiration("countries", &serialized, Some(redis_pool.clone()), TWO_HOURS_IN_SECONDS).await;
                }
            }

            countries.push("all".to_string());
            let mut positions: Vec<String> = ALLOWED_PLAYER_POSITIONS.to_vec().iter().map(|s| s.to_string()).collect();
            positions.push("all".to_string());

            let db_client = db_pool.get().await.unwrap();

            for country in countries {

                for position in positions.iter() {

                    if let None = redis::get("should_refresh_user_rankings", &Some(redis_pool.clone())).await {
                        continue;
                    }

                    let cache_key = format!("ranking:users:{}:{}", country, position);

                    let position_query = if position == "all" { " IS NOT NULL" } else { &*format!("={}", &*position) };
                    let country_query = if country == "all" { " IS NOT NULL" } else { &*format!("='{}'", &*country) };

                    let query = format!("SELECT ROW_NUMBER() OVER (ORDER BY users.points DESC) AS rank, users.id, users.name, users.points, \
                    users.premium_ends_on, users.country, users.position, teams.id AS team_id, teams.name AS team_name FROM users \
                    LEFT JOIN teams ON users.team = teams.id WHERE \
                    users.country{} AND users.position{} LIMIT {};", country_query, position_query, RANK_RECORDS_LIMIT);

                    if let Ok(rows) = db_client.query(query.as_str(), &[]).await {

                        let mut items: Vec<QueryResultItem> = Vec::new();

                        for row in rows {

                            let item = QueryResultItem::from_row_custom(row);

                            let cache_key_user = format!("ranking:user:{}:{}:{}", item.id.unwrap_or(0),  country, position);

                            if let Ok(serialized) = serde_json::to_string(&item) {
                                let _ = redis::set(&*cache_key_user, &*serialized, &Some(redis_pool.clone())).await;
                            }

                            items.push(item);
                        }

                        if let Ok(serialized) = serde_json::to_string(&items) {
                            let _ = redis::set(&*cache_key, &*serialized, &Some(redis_pool.clone())).await;
                        }
                    }

                }

                if let None = redis::get("should_refresh_team_rankings", &Some(redis_pool.clone())).await {
                    continue;
                }

                let cache_key = format!("ranking:teams:{}", country);

                let country_query = if country == "all" { " IS NOT NULL" } else { &*format!("='{}'", &*country) };

                let query = format!("SELECT ROW_NUMBER() OVER (ORDER BY points DESC) \
                AS rank, id, points, name, country FROM teams WHERE country{} LIMIT {};", country_query, RANK_RECORDS_LIMIT);

                if let Ok(rows) = db_client.query(query.as_str(), &[]).await {
                    let mut items: Vec<QueryResultItem> = Vec::new();
                    for row in rows {
                        let item = QueryResultItem::from_row_custom(row);

                        let cache_key_team = format!("ranking:team:{}:{}", item.id.unwrap_or(0), country);

                        if let Ok(serialized) = serde_json::to_string(&item) {
                            let _ = redis::set(&*cache_key_team, &*serialized, &Some(redis_pool.clone())).await;
                        }

                        items.push(item);
                    }

                    if let Ok(serialized) = serde_json::to_string(&items) {
                        let _ = redis::set(&*cache_key, &*serialized, &Some(redis_pool.clone())).await;
                    }
                }

            }

            let _ = redis::del("should_refresh_user_rankings", &Some(redis_pool.clone())).await;
            let _ = redis::del("should_refresh_team_rankings", &Some(redis_pool.clone())).await;
        });
    every_second.await;
}
