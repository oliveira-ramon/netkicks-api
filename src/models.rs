use serde::{Deserialize, Serialize};
use struct_iterable::Iterable;
use tokio_postgres::Row;

#[derive(Deserialize, Serialize, Iterable, Debug)]
pub struct User {
    pub id: Option<i32>,
    pub email: Option<String>,
    pub name: Option<String>,
    pub password: Option<String>,
    pub email_verification_code: Option<String>,
    pub token: Option<String>,
    pub points: Option<i32>,
}

impl User {
    pub fn from_row(row: Row) -> User {
        User {
            id: row.try_get("id").unwrap_or_else(|_| None),
            email: row.try_get("email").unwrap_or_else(|_| None),
            name: row.try_get("name").unwrap_or_else(|_| None),
            password: None,
            email_verification_code: None,
            token: None,
            points: row.try_get("points").unwrap_or_else(|_| None)
        }
    }
}