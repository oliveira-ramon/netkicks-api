use crate::messages::{DATABASE_ERROR, INVALID_CREDENTIALS};
use crate::queries;
use actix_web::error::ErrorInternalServerError;
use actix_web::web::Data;
use actix_web::HttpRequest;
use deadpool_postgres::{Config, ManagerConfig, Pool, RecyclingMethod, Runtime};
use dotenv::dotenv;
use rand::Rng;
use std::env;
use std::process::exit;
use std::string::String;
use tokio_postgres::NoTls;

pub const DEFAULT_NUM_DB_THREADS: usize = 2;
pub const DEFAULT_DB_PORT: u16 = 5432;

pub async fn authorize(pool: &Data<Pool>, req: &HttpRequest, id: i32) -> Result<(), actix_web::Error> {
    let db_client = pool.get().await.or_else(|_| Err(ErrorInternalServerError(DATABASE_ERROR)));
    let header_token = get_header_token(req);

    match db_client?.query_one(queries::USER_CHECK_TOKEN, &[&id, &header_token]).await {
        Ok(_) => {
            // This is the user ID of the player who bears the token.
            Ok(())
        }
        Err(_) => {
            Err(ErrorInternalServerError(INVALID_CREDENTIALS))
        }
    }
}

pub fn get_db_pool() -> Pool {
    let mut postgres_config = Config::new();
    postgres_config.host = Some(get_config("DATABASE_HOST"));
    postgres_config.user = Some(get_config("DATABASE_USER"));
    postgres_config.port = Some(get_config("DATABASE_PORT")
        .parse()
        .unwrap_or(DEFAULT_DB_PORT));
    postgres_config.password = Some(get_config("DATABASE_PASSWORD"));
    postgres_config.dbname = Some(get_config("DATABASE_NAME"));
    postgres_config.manager = Some(ManagerConfig { recycling_method: RecyclingMethod::Fast });
    postgres_config
        .create_pool(Some(Runtime::Tokio1), NoTls)
        .unwrap_or_else(|err| { eprintln!("{:?}", err); exit(1); })
}

pub fn get_config(key: &str) -> String {
    dotenv().ok();
    match env::var(key) {
        Ok(v) => v,
        Err(_) => {
            eprintln!("Error: {} is missing from the .env file, please make sure it's present and correctly spelt", key);
            exit(1);
        }
    }
}

pub fn generate_name(email: String) -> String {
    let email = email
        .replace('.', "")
        .replace('_',"")
        .replace('-',"")
        .replace('@',"");
    let mut rng = rand::rng();
    let name = (&email[..4]).to_owned() + rng.random_range(1..999).to_string().as_str();
    name
}

pub fn generate_email_verification_code() -> String {
    let mut rng = rand::rng();
    rng.random_range(10000..32767).to_string()
}

pub fn get_header_token<'a>(req: &'a HttpRequest) -> Option<&'a str> {
    let full_token = req.headers().get("Authorization")?.to_str().ok();
    let token = full_token?.split(' ').collect::<Vec<&str>>();
    if token.len() > 0 {
        Some(token[1])
    }
    else {
        None
    }
}