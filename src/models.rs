use crate::utils;
use serde::{Deserialize, Serialize};
use struct_iterable::Iterable;
use tokio_pg_mapper_derive::PostgresMapper;
use tokio_postgres::Row;

pub const PREMIUM_HEIGHT: [i32; 2] = [0, 2];
pub const PREMIUM_HAIR: [i32; 4] = [3, 4, 5, 6];
pub const PREMIUM_HAIR_COLORS: [i32; 3] = [1, 2, 3];
pub const PREMIUM_SHOES: [i32; 7] = [1, 2, 3, 4, 5, 6, 7];
pub const PREMIUM_FACIAL_HAIR: [i32; 2] = [1, 3];
pub const PREMIUM_TATTOOS: [i32; 4] = [1, 2, 3, 4];
pub const PREMIUM_SKIN: [i32; 4] = [1, 2, 3, 4];

pub const PLAYER_ROLE: i32 = 0;
pub const MANAGER_ROLE: i32 = 1;

#[derive(Deserialize, PostgresMapper, Serialize, Debug, Iterable)]
#[pg_mapper(table = "users")]
pub struct User {
    pub id: Option<i32>,
    #[serde(skip_serializing)]
    pub email: Option<String>,
    pub name: Option<String>,
    pub team: Option<i32>,
    pub team_name: Option<String>,
    #[serde(skip_serializing)]
    pub password: Option<String>,
    pub role: Option<i32>,
    #[serde(skip_serializing)]
    pub email_verification_code: Option<String>,
    #[serde(skip_serializing)]
    pub password_reset_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_login_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_on: Option<String>,
    // pub has_changed_name: Option<bool>, only used in a DB query, no need to show it here
    pub position: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub premium_ends_on: Option<String>,
    pub is_premium: Option<bool>,
    pub height: Option<i32>,
    pub skin: Option<i32>,
    pub shoes : Option<i32>,
    pub hair: Option<i32>,
    pub hair_color: Option<i32>,
    pub eyes_color: Option<i32>,
    pub facial_hair: Option<i32>,
    pub tattoos: Option<i32>,
    pub goals: Option<i32>,
    pub assists: Option<i32>,
    pub matches: Option<i32>,
}

impl User {
    pub fn from_row_custom(row: Row) -> User {
        User {
            id: row.try_get("id").ok(),
            email: None,
            name: row.try_get("name").ok(),
            password: None,
            team: row.try_get("team").ok(),
            role: row.try_get("role").ok(),
            team_name: row.try_get("team").ok(),
            email_verification_code: None,
            password_reset_code: None,
            token: None,
            last_login_on: utils::format_naive_time(row.try_get("last_login_on").ok()),
            created_on: utils::format_naive_time(row.try_get("created_on").ok()),
            position: row.try_get("position").unwrap_or(Option::from(1)),
            premium_ends_on: utils::format_naive_time(row.try_get("premium_ends_on").ok()),
            is_premium: utils::check_premium_status(row.try_get("premium_ends_on").ok()),
            height: row.try_get("height").unwrap_or(Option::from(1)),
            skin: row.try_get("skin").unwrap_or(Option::from(0)),
            shoes : row.try_get("shoes").unwrap_or(Option::from(0)),
            hair: row.try_get("hair").unwrap_or(Option::from(0)),
            hair_color: row.try_get("hair_color").unwrap_or(Option::from(0)),
            eyes_color: row.try_get("eyes_color").unwrap_or(Option::from(0)),
            facial_hair: row.try_get("facial_hair").unwrap_or(Option::from(0)),
            tattoos: row.try_get("tattoos").unwrap_or(Option::from(0)),
            goals: row.try_get("goals").unwrap_or(Option::from(0)),
            assists: row.try_get("assists").unwrap_or(Option::from(0)),
            matches: row.try_get("matches").unwrap_or(Option::from(0)),
        }
    }
}

#[derive(Deserialize, PostgresMapper, Serialize, Debug, Iterable)]
#[pg_mapper(table = "teams")]
pub struct Team {
    pub id: Option<i32>,
    pub name: Option<String>,
    pub creator: Option<i32>,
    pub creator_name: Option<String>,
    pub is_public: Option<bool>,
}

impl Team {
    pub fn from_row_custom(row: Row) -> Team {
        Team {
            id: row.try_get("id").ok(),
            name: row.try_get("name").ok(),
            creator: row.try_get("creator").ok(),
            creator_name: row.try_get("creator").ok(),
            is_public: row.try_get("is_public").ok(),
        }
    }
}

#[derive(Deserialize, Serialize, Debug)]
pub struct SearchResult {
    pub id: Option<i32>,
    pub name: Option<String>,
    pub is_premium: Option<bool>,
    pub team_id: Option<i32>,
    pub team_name: Option<String>,
}

impl SearchResult {
    pub fn from_user(user: User) -> SearchResult {
        SearchResult {
            id: user.id,
            name: user.name,
            is_premium: user.is_premium,
            team_id: user.team,
            team_name: user.team_name,
        }
    }
}

#[derive(Deserialize, Serialize, Debug)]
pub struct QueryOptions {
    pub name: Option<String>,
    pub offset: Option<String>,
    pub limit: Option<String>,
}

#[derive(Deserialize, PostgresMapper, Serialize, Debug, Iterable)]
#[pg_mapper(table = "invitations")]
pub struct Invitation {
    pub id: Option<i32>,
    pub user_id: Option<i32>,
    pub team_id: Option<i32>,
}

#[derive(Serialize, Debug)]
pub struct SquadMember {
    pub id: Option<i32>,
    pub name: Option<String>,
    pub role: Option<i32>,
    pub position: Option<i32>,
    pub is_premium: Option<bool>,
    pub goals: i64,
    pub assists: i64,
    pub matches: i64,
    pub joined_date: Option<String>,
}

impl SquadMember {
    pub fn from_row_custom(row: &Row) -> SquadMember {
        SquadMember {
            id: row.try_get("id").unwrap_or(Option::from(0)),
            name: row.try_get("name").ok(),
            role: row.try_get("role").unwrap_or(Option::from(0)),
            position: row.try_get("position").unwrap_or(Option::from(0)),
            is_premium: utils::check_premium_status(row.try_get("premium_ends_on").ok()),
            goals: 0, //row.try_get("goals").unwrap_or(Option::from(0)),
            assists: 0, //row.try_get("assists").unwrap_or(Option::from(0)),
            matches: 0, //row.try_get("matches").unwrap_or(Option::from(0)),
            joined_date: None,
        }
    }

}