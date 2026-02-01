use std::collections::HashMap;
use crate::utils;
use serde::{Deserialize, Serialize};
use struct_iterable::Iterable;
use tokio_pg_mapper_derive::PostgresMapper;
use tokio_postgres::Row;

#[derive(Deserialize, Serialize)]
pub struct StripePayment {
    pub data: Option<StripeEvent>,
}

#[derive(Deserialize, Serialize)]
pub struct StripeEvent {
    pub object: Option<SripeEventData>,
}

#[derive(Deserialize, Serialize)]
pub struct SripeEventData {
    pub object: Option<String>,
    pub status: Option<String>,
    pub billing_details: Option<BillingDetails>,
}

#[derive(Deserialize, Serialize)]
pub struct BillingDetails {
    pub email: Option<String>,
}

pub const PREMIUM_HEIGHT: [i32; 2] = [0, 2];
pub const PREMIUM_HAIR: [i32; 4] = [3, 4, 5, 6];
pub const PREMIUM_HAIR_COLORS: [i32; 3] = [1, 2, 3];
pub const PREMIUM_SHOES: [i32; 7] = [1, 2, 3, 4, 5, 6, 7];
pub const PREMIUM_FACIAL_HAIR: [i32; 2] = [1, 3];
pub const PREMIUM_TATTOOS: [i32; 4] = [1, 2, 3, 4];
pub const PREMIUM_SKIN: [i32; 4] = [1, 2, 3, 4];
pub const PREMIUM_TEAM_REQUIRED_MININUM_PREMIUM_PLAYERS: i64 = 2;

pub const PLAYER_ROLE: i32 = 0;
pub const MANAGER_ROLE: i32 = 1;
pub const ALLOWED_PLAYER_POSITIONS: [i32; 3] = [0, 1, 2];

pub const PLAYER_LEVELS: [&str; 10] = ["Beginner", "Amateur", "Prospect", "Junior", "Semi-pro", "Professional", "National Star", "World Star", "National Legend", "World Legend"];

#[derive(Deserialize, PostgresMapper, Serialize, Debug, Iterable)]
#[pg_mapper(table = "matches")]
#[derive(Clone)]
pub struct Match {
    pub id: Option<i32>,
    pub id_in_server: Option<i32>,
    pub name: Option<String>,
    pub away_team: Option<i32>,
    pub away_goals: Option<i32>,
    pub away_points: Option<i32>,
    pub away_rewards: Option<i32>,
    pub away_team_name: Option<String>,
    pub away_team_logo_url: Option<String>,
    pub home_team: Option<i32>,
    pub home_team_name: Option<String>,
    pub home_team_logo_url: Option<String>,
    pub home_goals: Option<i32>,
    pub home_points: Option<i32>,
    pub home_rewards: Option<i32>,
    pub time: Option<i32>,
    pub duration: Option<i32>,
    pub is_training: Option<bool>,
    // #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<String>,
    pub server: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_on: Option<String>,
    pub ip: Option<String>,
    pub server_name: Option<String>,
    pub country: Option<String>,
    pub port: Option<i32>,
    pub max_players: Option<i32>,
    pub num_players: Option<i32>,
}

impl Match {
    pub fn from_row_custom(row: Row) -> Match {
        Match {
            id: row.try_get("id").ok(),
            id_in_server: row.try_get("id_in_server").ok(),
            name: row.try_get("name").ok(),
            home_team: row.try_get("home_team").ok(),
            home_team_name: row.try_get("home_team_name").ok(),
            home_team_logo_url: row.try_get("home_team_logo_url").ok(),
            home_goals: row.try_get("home_goals").ok(),
            home_points: row.try_get("home_points").ok(),
            home_rewards: row.try_get("home_rewards").ok(),
            away_team: row.try_get("away_team").ok(),
            away_team_name: row.try_get("away_team_name").ok(),
            away_team_logo_url: row.try_get("away_team_logo_url").ok(),
            away_goals: row.try_get("away_goals").ok(),
            away_points: row.try_get("away_points").ok(),
            away_rewards: row.try_get("away_rewards").ok(),
            time: row.try_get("time").ok(),
            duration: row.try_get("duration").ok(),
            is_training: row.try_get("is_training").ok(),
            events: row.try_get("events").ok(),
            server: row.try_get("server").ok(),
            created_on: row.try_get("country").ok(),
            server_name: row.try_get("server_name").ok(),
            ip: row.try_get("ip").ok(),
            port: row.try_get("port").ok(),
            country: row.try_get("country").ok(),
            max_players: row.try_get("max_players").ok(),
            num_players: row.try_get("num_players").ok(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone)]
pub struct MatchEvent {
    pub match_id: Option<i32>,
    pub event_type: Option<String>,
    pub user_id: Option<i32>,
    pub user_name: Option<String>,
    pub time: Option<i32>,
    pub extra: Option<i32>,
    pub is_home_team: Option<bool>,
}

impl MatchEvent {
    pub fn from_row_custom(row: Row) -> MatchEvent {
        let user_id: Option<String> = row.try_get("user_id").ok();
        let time: Option<String> =  row.try_get("time").ok();
        let extra: Option<String> =  row.try_get("extra").ok();

        let user_id: i32 = user_id.unwrap_or(String::new()).parse().unwrap_or(0);
        let time: i32 = time.unwrap_or(String::new()).parse().unwrap_or(0);
        let extra: i32 = extra.unwrap_or(String::new()).parse().unwrap_or(0);

        let user_id = if user_id == 0 { None } else { Some(user_id) };
        let time = if time == 0 { None } else { Some(time) };
        let extra = if extra == 0 { None } else { Some(extra) };

        MatchEvent {
            match_id: row.try_get("match_id").ok(),
            event_type: row.try_get("event_type").ok(),
            user_id,
            user_name: row.try_get("user_name").ok(),
            time,
            extra,
            is_home_team: row.try_get("user_name").ok()
        }
    }
}

#[derive(Deserialize, Serialize, Debug)]
pub struct MatchSummary {
    pub home_team_rewards: i32,
    pub away_team_rewards: i32,
    pub man_of_the_match: i32,
    pub players_rewards: HashMap<i32, f32>,
    pub players_previous_level: HashMap<i32, String>,
    pub players_new_level: HashMap<i32, String>,
}

impl MatchSummary {
    pub fn new() -> MatchSummary {
        MatchSummary {
            home_team_rewards: 0,
            away_team_rewards: 0,
            man_of_the_match: 0,
            players_rewards: Default::default(),
            players_previous_level: HashMap::new(),
            players_new_level: HashMap::new(),
        }
    }
}

#[derive(Deserialize, Serialize, Debug)]
pub struct MatchHistoryRecord {
    pub match_id: Option<i32>,
    pub home_team_id: Option<i32>,
    pub home_team_name: Option<String>,
    pub away_team_id: Option<i32>,
    pub away_team_name: Option<String>,
    pub home_goals: Option<i32>,
    pub away_goals: Option<i32>,
    pub goals: Option<i32>,
    pub assists: Option<i32>,
    pub mins_played: Option<i32>,
    pub points_rewarded: Option<f32>,
    pub match_time: Option<i32>,
}

#[derive(Deserialize, Serialize, Debug)]
pub struct UserMatchHistoryRecord {
    pub user_id: Option<i32>,
    pub match_id: Option<i32>,
    pub home_team_id: Option<i32>,
    pub home_team_name: Option<String>,
    pub home_team_logo: Option<String>,
    pub home_goals: Option<i32>,
    pub away_team_id: Option<i32>,
    pub away_team_name: Option<String>,
    pub away_team_logo: Option<String>,
    pub away_goals: Option<i32>,
    pub goals: Option<i32>,
    pub assists: Option<i32>,
    pub passes: Option<i32>,
    pub minutes_played: Option<i32>,
    pub points_rewarded: Option<f32>,
    pub created_on: Option<String>,
    pub steals: Option<i32>,
}

impl UserMatchHistoryRecord {
    pub fn from_row_custom(row: Row) -> UserMatchHistoryRecord {
        UserMatchHistoryRecord {
            user_id: row.try_get("user_id").ok(),
            match_id: row.try_get("match_id").ok(),
            home_team_id: row.try_get("home_team_id").ok(),
            home_team_name: row.try_get("home_team_name").ok(),
            home_team_logo: row.try_get("home_team_logo").ok(),
            home_goals: row.try_get("home_goals").ok(),
            away_team_id: row.try_get("away_team_id").ok(),
            away_team_name: row.try_get("away_team_name").ok(),
            away_team_logo: row.try_get("away_team_logo").ok(),
            away_goals: row.try_get("away_goals").ok(),
            goals: row.try_get("goals").ok(),
            assists: row.try_get("assists").ok(),
            passes: row.try_get("passes").ok(),
            minutes_played: row.try_get("minutes_played").ok(),
            points_rewarded: row.try_get("points_rewarded").ok(),
            created_on: utils::format_naive_time(row.try_get("created_on").ok()),
            steals: row.try_get("steals").ok(),
        }
    }
}

#[derive(Deserialize, Serialize, Debug)]
pub struct TeamHistoryRecord {
    pub id: Option<i32>,
    pub user_id: Option<i32>,
    pub team_id: Option<i32>,
    pub goals: Option<i32>,
    pub assists: Option<i32>,
    pub matches: Option<i32>,
    pub joined_date: Option<String>,
    pub left_date: Option<String>,
    pub team_name: Option<String>,
    pub team_country: Option<String>,
}

impl TeamHistoryRecord {
    pub fn from_row_custom(row: Row) -> TeamHistoryRecord {
        TeamHistoryRecord {
            id: row.try_get("id").ok(),
            user_id: row.try_get("user_id").ok(),
            team_id: row.try_get("team_id").ok(),
            goals: row.try_get("goals").ok(),
            assists: row.try_get("assists").ok(),
            matches: row.try_get("matches").ok(),
            joined_date: utils::format_naive_time(row.try_get("joined_date").ok()),
            left_date: utils::format_naive_time(row.try_get("left_date").ok()),
            team_name: row.try_get("team_name").ok(),
            team_country: row.try_get("joined_date").ok(),
        }
    }
}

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
    pub points: Option<f32>,
    pub country: Option<String>,
    pub level: Option<String>,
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
            is_premium: utils::check_user_premium_status(row.try_get("premium_ends_on").ok()),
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
            points: row.try_get("points").unwrap_or(Option::from(0.0)),
            country: row.try_get("country").unwrap_or(None),
            level: None,
        }
    }
}

#[derive(Deserialize, PostgresMapper, Serialize, Debug, Iterable)]
#[pg_mapper(table = "teams")]
pub struct Team {
    pub id: Option<i32>,
    pub name: Option<String>,
    pub logo_url: Option<String>,
    pub points: Option<i32>,
    pub creator: Option<i32>,
    pub creator_name: Option<String>,
    pub is_public: Option<bool>,
    pub created_on: Option<String>,
    pub is_premium: Option<bool>,
}

impl Team {
    pub fn from_row_custom(row: Row) -> Team {
        Team {
            id: row.try_get("id").ok(),
            name: row.try_get("name").ok(),
            logo_url: row.try_get("logo_url").ok(),
            points: row.try_get("points").ok(),
            creator: row.try_get("creator").ok(),
            creator_name: row.try_get("creator").ok(),
            is_public: row.try_get("is_public").ok(),
            created_on: utils::format_naive_time(row.try_get("created_on").ok()),
            is_premium: None,
        }
    }
}

#[derive(Deserialize, Serialize, Debug)]
pub struct QueryResultItem {
    pub id: Option<i32>,
    pub name: Option<String>,
    pub is_premium: Option<bool>,
    pub team_id: Option<i32>,
    pub team_name: Option<String>,
    pub points: Option<f32>,
    pub country: Option<String>,
    pub position: Option<i32>,
    pub rank: Option<i64>,
}

impl QueryResultItem {
    pub fn from_user(user: User) -> QueryResultItem {
        QueryResultItem {
            id: user.id,
            name: user.name,
            is_premium: user.is_premium,
            team_id: user.team,
            team_name: user.team_name,
            points: user.points,
            country: user.country,
            position: user.position,
            rank: Option::from(0),
        }
    }
    pub fn from_row_custom(row: Row) -> QueryResultItem {
        QueryResultItem {
            id: row.try_get("id").ok(),
            name: row.try_get("name").ok(),
            is_premium: utils::check_user_premium_status(row.try_get("premium_ends_on").ok()),
            team_id: row.try_get("team_id").ok(),
            team_name: row.try_get("team_name").ok(),
            points: row.try_get("points").ok(),
            country: row.try_get("country").ok(),
            position: row.try_get("position").ok(),
            rank: row.try_get("rank").ok(),
        }
    }
}

#[derive(Deserialize, Serialize, Debug, Iterable)]
pub struct QueryOptions {
    pub name: Option<String>,
    pub offset: Option<i32>,
    pub limit: Option<i32>,
    pub user_id: Option<i32>,
    pub team_id: Option<i32>,
    pub position: Option<i32>,
    pub country: Option<String>,
    pub is_training: Option<bool>,
}

#[derive(Deserialize, Serialize, Debug, Iterable)]
pub struct MatchQueryOptions {
    pub team_id: Option<i32>,
    pub country: Option<String>,
    pub is_training: Option<bool>,
    pub has_finished: Option<bool>,
    pub offset: Option<i32>,
    pub limit: Option<i32>,
    pub not_full: Option<bool>,
}

#[derive(Deserialize, Serialize, Iterable, Debug, Clone)]
pub struct RankingQueryOptions {
    pub position: Option<i32>,
    pub country: Option<String>,
    pub limit: Option<i32>,
    pub user_id: Option<i32>,
    pub team_id: Option<i32>,
    pub offset: Option<i32>,
    pub mode: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct Rewards {
    pub rewards_for_win: i32,
    pub rewards_for_draw: i32,
    pub rewards_for_loss: i32,
}

#[derive(Deserialize, PostgresMapper, Serialize, Debug, Iterable)]
#[pg_mapper(table = "invitations")]
pub struct Invitation {
    pub id: Option<i32>,
    pub user_id: Option<i32>,
    pub team_id: Option<i32>,
    pub team_name: Option<String>,
    pub user_name: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct TeamMember {
    pub id: Option<i32>,
    pub name: Option<String>,
    pub role: Option<i32>,
    pub position: Option<i32>,
    pub is_premium: Option<bool>,
    pub goals: i64,
    pub assists: i64,
    pub matches: i64,
    pub joined_date: Option<String>,
    pub level: Option<String>,
    pub points: Option<f32>,
}

impl TeamMember {
    pub fn from_row_custom(row: &Row) -> TeamMember {
        TeamMember {
            id: row.try_get("id").unwrap_or(Option::from(0)),
            name: row.try_get("name").ok(),
            role: row.try_get("role").unwrap_or(Option::from(0)),
            position: row.try_get("position").unwrap_or(Option::from(0)),
            is_premium: utils::check_user_premium_status(row.try_get("premium_ends_on").ok()),
            goals: 0, //row.try_get("goals").unwrap_or(Option::from(0)),
            assists: 0, //row.try_get("assists").unwrap_or(Option::from(0)),
            matches: 0, //row.try_get("matches").unwrap_or(Option::from(0)),
            points: row.try_get("points").unwrap_or(Option::from(0.0)),
            joined_date: None,
            level: None,
        }
    }

}

#[derive(Deserialize, PostgresMapper, Serialize)]
#[pg_mapper(table = "servers")]
pub struct Server {
    id: Option<i32>,
    ip: Option<String>,
    port: Option<i32>,
    name: Option<String>,
    country: Option<String>,
}
