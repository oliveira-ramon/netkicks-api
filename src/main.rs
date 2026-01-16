mod handlers;
mod redis;
mod database;
mod models;
mod utils;
mod messages;
mod authentication;

use crate::redis::get_redis_pool;
use crate::handlers::*;
use actix_web::{web, App, HttpServer};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    unsafe { std::env::set_var("RUST_LOG", "debug"); }
    // env_logger::init();

    let redis_pool = get_redis_pool();
    let database_pool = database::get_pool();

    if (redis_pool.is_some()) {
        println!("Redis enabled");
    }

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(database_pool.clone()))
            .app_data(web::Data::new(redis_pool.clone()))
            .service(
                web::scope("/users")
                    .service(user_auth)
                    .service(user_verify)
                    .service(user_query)
                    .service(user_fetch)
                    .service(user_generate_password_reset_code)
                    .service(user_password_reset)
                    .service(user_create)
                    .service(user_update)
                    .service(user_leave_team)
            )
            .service(
                web::scope("/teams")
                    .service(team_fetch)
                    .service(team_create)
                    .service(team_update)
                    .service(team_join)
                    .service(team_get_squad)
            )
            .service(
                web::scope("/invitations")
                    .service(invitation_create)
                    .service(invitation_accept)
                    .service(invitation_delete)
            )
         })
        .bind(("127.0.0.1", 8080))?
        .run()
        .await
}