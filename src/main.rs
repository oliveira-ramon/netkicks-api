mod utils;
mod models;
mod messages;
mod queries;

use crate::messages::{ACCESS_DENIED, DATABASE_ERROR, INVALID_CREDENTIALS, INVALID_EMAIL, INVALID_EMAIL_VERIFICATION_CODE, SUCCESS};
use crate::models::User;
use actix_web::error::{ErrorBadRequest, ErrorForbidden, ErrorInternalServerError, ErrorNotFound};
use actix_web::{web, App, Responder};
use actix_web::{HttpRequest, HttpResponse, HttpServer};
use deadpool_postgres::Pool;
use postgres_types::ToSql;
use struct_iterable::Iterable;
use tokio_postgres::fallible_iterator::FallibleIterator;
use uuid::Uuid;

//users/register
async fn user_register(user: web::Form<User>, pool: web::Data<Pool>) -> impl Responder {
    let db_client = pool.get()
        .await
        .or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));

    if let None = &user.email {
        Err(ErrorBadRequest(INVALID_EMAIL))
    }

    else {
        let name = utils::generate_name(user.email.clone().unwrap_or("user".to_string()));
        let email_verification_code = utils::generate_email_verification_code();
        match db_client?.execute(
            queries::USER_REGISTER, &[&user.email, &name, &user.password, &email_verification_code]).await {
            Ok(rows) => {
                if rows > 0 {
                    Ok(SUCCESS)
                } else {
                    Err(ErrorInternalServerError(DATABASE_ERROR))
                }
            }
            Err(_) => Err(ErrorForbidden(INVALID_EMAIL)),
        }
    }
}

//users/auth
async fn user_auth(user: web::Form<User>, pool: web::Data<Pool>) -> impl Responder {
    let db_client = pool.get().await.or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));

    match db_client?.query_one(queries::USER_AUTH, &[&user.email, &user.password]).await {
        Ok(row) => {
            if row.len() == 0 {
                Err(ErrorForbidden(INVALID_CREDENTIALS))
            }
            else {
                let token = Some(Uuid::new_v4().to_string());
                let mut user = User::from_row(row);
                let db_client = pool.get().await.or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));
                match db_client?.execute(
                    queries::USER_UPDATE_TOKEN, &[&token, &user.id]).await {
                    Ok(rows) => {
                        if rows > 0 {
                            user.token = token;
                            Ok(HttpResponse::Ok().json(user))
                        } else {
                            Err(ErrorInternalServerError(DATABASE_ERROR))
                        }
                    }
                    Err(_) => Err(ErrorForbidden(INVALID_EMAIL)),
                }
            }
        },
        Err(_) => {
            Err(ErrorForbidden(INVALID_CREDENTIALS))
        }
    }
}

async fn user_fetch(pool: web::Data<Pool>, id: web::Path<(i32,)>) -> impl Responder {
    let db_client = pool.get().await.or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));

    if let Ok(row) = db_client?.query_one(queries::USER_FETCH, &[&id.0]).await {
        let user = User::from_row(row);
        Ok(HttpResponse::Ok().json(user))
    }
    else {
        Err(ErrorNotFound(""))
    }
}

//users/verify
async fn user_verify(pool: web::Data<Pool>, query: web::Query<User>) -> impl Responder {

    let email = query.email.clone().unwrap_or("".to_string());
    let email_verification_code = query.email_verification_code.clone().unwrap_or("".to_string());

    if email.is_empty() || email_verification_code.is_empty() {
        Err(ErrorForbidden(INVALID_EMAIL))
    } else {
        let db_client = pool.get().await.or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));

        if let Ok(_) = db_client?.query_one(queries::USER_VERIFY_EMAIL_VERIFICATION_CODE, &[&email, &email_verification_code]).await {
            // Database does have combination email + code.
            let db_client = pool.get().await.or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));

            if let Ok(_) = db_client?.execute(
                // Remove the code so user can log in.
                queries::USER_REMOVE_EMAIL_VERIFICATION_CODE, &[&email, &email_verification_code]).await {
                Ok(SUCCESS)
            } else {
                Err(ErrorInternalServerError(INVALID_EMAIL_VERIFICATION_CODE))
            }
        }
        else {
            Err(ErrorForbidden(INVALID_EMAIL_VERIFICATION_CODE))
        }
    }
}

//users/{id}
async fn user_update(req: HttpRequest, user: web::Form<User>, pool: web::Data<Pool>, user_id_to_be_updated: web::Path<(i32,)>) -> impl Responder {
    if let Ok(_) = utils::authorize(&pool, &req, user_id_to_be_updated.0).await {
        if let Some(id) = user.id && id == user_id_to_be_updated.0 {
            // User ID from the form matches the one from the path /users/{id}.

            let mut values_to_update: Vec<Option<String>> = Vec::new();
            values_to_update.push(Some(id.to_string()));
            let mut fields_to_update: Vec<String> = Vec::new();
            // fields_to_update.push("id=$1".to_string());
            let mut parameter_count = 2;
            for (field_name, field_value) in user.iter() {
                if field_name == "id" || field_name == "token" {
                    continue;
                }
                if let Some(value) = field_value.downcast_ref::<Option<String>>().as_deref() && value.is_some() {
                    values_to_update.push(value.clone());
                    fields_to_update
                        .push(field_name.parse().unwrap_or(String::new()) + "=$" + parameter_count.to_string().as_str());
                    parameter_count += 1;
                }
                else if let Some(value) = field_value.downcast_ref::<Option<i32>>().as_deref() && value.is_some()  {
                    values_to_update.push(Some(value.unwrap().to_string()));
                    fields_to_update
                        .push(field_name.parse().unwrap_or(String::new())+ "=$" + parameter_count.to_string().as_str());
                    parameter_count += 1;
                }
            }

            let fields_string = fields_to_update.join(",");

            let mut values: Vec<&(dyn ToSql + Sync)> = values_to_update
                .iter()
                .map(|p| p as &(dyn ToSql + Sync))
                .collect();

            let db_client = pool.get().await.or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));

            let query = queries::USER_UPDATE.replace("[VALUES]", &fields_string);

            println!("{:?}", fields_to_update);
            println!("{}", query);
            println!("{:?}", values);

            values[0] = &user_id_to_be_updated.0;

            match db_client?.execute(&query, &values).await {
                Ok(_) => { Ok("".to_string()) }
                Err(err) => {
                    // println!("{}", err.as_db_error().unwrap().to_string());
                    // println!("{}", err.as_db_error().expect("REASON").to_string());
                    println!("{}", err.to_string());
                    Err(ErrorInternalServerError(DATABASE_ERROR)) },
            }
        }
        else {
            Err(ErrorForbidden(ACCESS_DENIED))
        }
    }
    else {
        Err(ErrorForbidden(ACCESS_DENIED))
    }
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {

    let pool = utils::get_db_pool();
    let number_of_threads = utils::get_config("DATABASE_NUM_THREADS")
        .parse()
        .unwrap_or(utils::DEFAULT_NUM_DB_THREADS);
    pool.resize(number_of_threads);

    let http_host = utils::get_config("HTTP_HOST");
    let http_port = utils::get_config("HTTP_PORT")
        .parse()
        .unwrap_or(utils::DEFAULT_DB_PORT);

    println!("Starting the HTTP server at https://{}:{}", http_host, http_port);

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(pool.clone()))
            .service(
                web::scope("/users")
                    .route("/auth", web::post().to(user_auth))
                    .route("/register", web::post().to(user_register))
                    .route("/verify", web::get().to(user_verify))
                    .route("/{id}", web::post().to(user_update))
                    .route("/{id}", web::get().to(user_fetch))
            )
        }
    )
        .bind((http_host, http_port))?
        .run()
        .await
}

