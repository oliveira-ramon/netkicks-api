mod handlers;
mod redis;
mod database;
mod models;
mod utils;
mod messages;
mod authentication;
mod scheduler;

use crate::handlers::*;
use crate::redis::get_redis_pool;
use crate::scheduler::refresh_rankings;
use actix_web::web::Data;
use actix_web::{web, App, HttpServer};
use dotenvy::dotenv;
use std::env;
use std::net::SocketAddr;

#[actix_web::main]
async fn main() -> std::io::Result<()> {

    dotenv().ok();

    // unsafe { env::set_var("RUST_LOG", "debug"); }
    // env_logger::init();

    let redis_pool = get_redis_pool();
    let database_pool = database::get_pool();

    if redis_pool.is_some() {
        println!("Redis enabled");
        let database_pool_clone = database_pool.clone();
        let redis_pool_clone = redis_pool.clone();
        let cron_interval: u32 = env::var("CRON_INTERVAL")
            .unwrap().parse().expect("CRON_INTERVAL is not a positive integer!");
        actix_rt::spawn(async move {
            refresh_rankings(cron_interval, database_pool_clone, redis_pool_clone.unwrap()).await;
        });
    }

    let string_host = env::var("HTTP_HOST").expect("HTTP_HOST is missing");
    let socket: SocketAddr = string_host.parse().expect("Invalid HTTP_HOST");

    HttpServer::new(move || {
        App::new()
            .app_data(Data::new(database_pool.clone()))
            .app_data(Data::new(redis_pool.clone()))
            .service(
                web::scope("/users")
                    .service(users_auth)
                    .service(user_verify)
                    .service(user_get_subscription_management_link)
                    .service(user_generate_password_reset_code)
                    .service(user_password_reset)
                    .service(users_query)
                    .service(user_get_history)
                    .service(user_fetch)
                    .service(user_get_matches)
                    .service(user_create)
                    .service(user_update)
                    .service(user_leave_team)
                    .service(user_change_role)
                    .service(user_update_subscription)
            )
            .service(
                web::scope("/teams")
                    .service(team_fetch)
                    .service(team_get_rewards)
                    .service(team_create)
                    .service(team_update)
                    .service(team_join)
                    .service(team_get_squad)
            )
            .service(
                web::scope("/invitations")
                    .service(invitations_create)
                    .service(invitations_accept)
                    .service(invitations_delete)
                    .service(invitations_get)
            )
            .service(
                web::scope("/ranking")
                    .service(rankings_get)
            )
            .service(
                web::scope("/matches")
                    .service(matches_query)
                    .service(match_get)
                    .service(match_update)
                    .service(match_create)
                    .service(match_add_event)
                    .service(match_get_events)
            )
         })
        .bind(socket)?
        .run()
        .await
}