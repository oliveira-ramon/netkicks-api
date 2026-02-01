use std::collections::HashMap;
use chrono::{NaiveDateTime, Utc};
use rand;
use rand::Rng;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use crate::models::{MatchEvent, MatchSummary, User, PLAYER_LEVELS};

pub fn apply_hash(value: Option<String>) -> Option<String> {
    if value.is_none() {
        None
    }
    else {
        let mut hasher = Sha256::new();
        hasher.update(value.unwrap_or(String::new()).as_bytes());
        let result = hasher.finalize();
        Option::from(format!("{:x}", result))
    }
}

pub fn calculate_man_of_the_match(match_summary: &mut MatchSummary) -> &i32 {
    // match_summary.players_rewards.insert(0, f32::NAN);
    match find_largest_float_entry(&match_summary.players_rewards) {
        Some((key, _)) => key,
        None => &0
    }
}

fn find_largest_float_entry<K: Clone>(map: &HashMap<K, f32>) -> Option<(&K, &f32)> {
    map.iter().max_by(|&(_, val1), &(_, val2)| {
        val1.total_cmp(val2)
    })
}

pub fn calculate_rewards(mut my_points: i32, mut their_points: i32) -> (i32, i32, i32) {

    if my_points == 0 || my_points == 1 { my_points = 2; }
    if their_points == 0 || their_points == 1 { their_points = 2; }

    if my_points < 0 && their_points > 0 {
        their_points += (my_points * -1);
        my_points = 2;
    }

    else if their_points < 0 && my_points > 0 {
        my_points += (their_points * -1);
        their_points = 2;
    }

    else if my_points < 0 && their_points < 0 {
        let temp = my_points;
        my_points = their_points;
        their_points = temp;
        my_points *= -1;
        their_points *= -1;
    }

    let mut win = (their_points / my_points);
    let mut loss = (my_points / their_points) * -1;

    let mut draw = win / 2;

    if their_points < my_points {
        draw = loss / 2;
    }


    if win <= 0 { win = 2; }
    if loss >= 0 { loss = -2; }
    if draw == 0 { draw = 1; }

    win = win.clamp(2, 300);
    loss = loss.clamp(-300, -2);
    draw = draw.clamp(-150, 150);

    (win, draw, loss)
}

pub fn calculate_player_level(points: f32) -> &'static str {
    if points < 50.0 { return PLAYER_LEVELS[0] }
    if points >= 50.0 && points < 240.0 { return PLAYER_LEVELS[1] }
    if points >= 240.0 && points < 320.0 { return PLAYER_LEVELS[2] }
    if points >= 320.0 && points < 620.0 { return PLAYER_LEVELS[3] }
    if points >= 620.0 && points < 860.0 { return PLAYER_LEVELS[4] }
    if points >= 860.0 && points < 1140.0 { return PLAYER_LEVELS[5] }
    if points >= 1140.0 && points < 1460.0 { return PLAYER_LEVELS[6] }
    if points >= 1460.0 && points < 1780.0 { return PLAYER_LEVELS[7] }
    if points >= 1780.0 && points < 2140.0 { return PLAYER_LEVELS[8] }
    if points >= 2140.0 { return PLAYER_LEVELS[9] }
    PLAYER_LEVELS[0]
}

pub fn calculate_user_time_spent_in_match(mut events: &Vec<MatchEvent>, match_duration: i32) -> i32 {

    let mut joined = 0;
    let mut left = 0;

    for e in events {

        if e.event_type.clone().unwrap_or_default() == "user_joined" {
            joined += e.time.unwrap_or_default();
        }

        else if e.event_type.clone().unwrap_or_default() == "user_left" {
            left += e.time.unwrap_or_default();
        }

    }

    if left == 0 {
        left = match_duration;
    }

    let mut total_minutes_in_match = left - joined;

    if total_minutes_in_match > match_duration {
        total_minutes_in_match = match_duration;
    }

    if total_minutes_in_match < 0 {

        total_minutes_in_match = (match_duration + left) - joined;
    }

    total_minutes_in_match

}

pub fn calculate_user_points_in_match(user_position: i32, total_goals: f32, total_assists: f32, total_passes: f32, total_steals: f32, time_spent_in_match: f32, match_duration: i32) -> f32 {

    let mut percentage_of_match_completed = (time_spent_in_match / (match_duration as f32)) * 10.0;

    percentage_of_match_completed = percentage_of_match_completed.clamp(2.0, 10.0);

    let mut goals_weight = 1;
    let mut assists_weight = 2;
    let mut passes_weight = 3;
    let mut steals_weight = 4;

    if user_position == 0 { goals_weight = 1; assists_weight = 2; passes_weight = 3; steals_weight = 4; }
    else if user_position == 1 { goals_weight = 1; assists_weight = 3; passes_weight = 4; steals_weight = 2;}
    else if user_position == 2 { goals_weight = 4; assists_weight = 3; passes_weight = 2; steals_weight = 1;}

    ((total_assists * assists_weight as f32) + (total_goals * goals_weight as f32) + (total_passes * passes_weight as f32) + (total_steals * steals_weight as f32)) / percentage_of_match_completed

}

pub fn calculate_user_statistics_in_match_from_events(events: &Vec<MatchEvent>, user_position: i32, time_spent_in_match: i32, match_duration: i32) -> (i32, i32, i32, i32, f32) {

    let total_goals = events.iter()
        .filter(|&n| n.event_type.as_ref() == Some(&"user_scored".to_string()))
        .count();

    let total_assists = events.iter()
        .filter(|&n| n.event_type.as_ref() == Some(&"user_assisted".to_string()))
        .count();

    let total_steals = events.iter()
        .filter(|&n| n.event_type.as_ref() == Some(&"user_stole".to_string()))
        .count();

    let mut total_passes = 0;

    if let Some(e) = events.iter()
        .find(|&n| n.event_type.as_ref() == Some(&"sum_user_passes".to_string())) {
        total_passes = e.extra.unwrap_or_default();
    }

    let points = 0;

    if time_spent_in_match > 0 {
        // We only process players that have spent the whole match.
        let points = calculate_user_points_in_match(user_position, total_goals as f32, total_assists as f32, total_passes as f32, total_steals as f32, time_spent_in_match as f32, match_duration);
        (total_goals.try_into().unwrap_or(0), total_assists.try_into().unwrap_or(0), total_passes, total_steals.try_into().unwrap_or(0), points)
    }
    else {
        (total_goals.try_into().unwrap_or(0), total_assists.try_into().unwrap_or(0), total_passes, total_steals.try_into().unwrap_or(0), 0.0)
    }
}

pub fn format_naive_time(timestamp: Option<NaiveDateTime>) -> Option<String> {
    if timestamp.is_none() {
         None
    }
    else {
        match timestamp.unwrap() {
            timestamp => {
                let stringified_timestamp = timestamp.format("%b %d %Y").to_string();
                Some(stringified_timestamp)
            }
        }
    }
}

pub fn check_user_premium_status(premium_ends_on: Option<NaiveDateTime>) -> Option<bool> {
    if premium_ends_on.is_none() {
        return Some(false)
    }
    let now = Utc::now().naive_local();
    let end = premium_ends_on.unwrap_or(now);
    Some(end >= now)
}

pub fn check_team_premium_status(premium_ends_on: Option<NaiveDateTime>) -> Option<bool> {
    Option::from(true)
}

pub fn generate_short_code() -> String {
    let mut rng = rand::rng();
    let number = rng.random_range(11111..99999);
    number.to_string()
}

pub fn generate_name(mut email: String) -> String {
    email = remove_special_chars_filter(&*email);
    let substring = &email[0..3];
    let mut rng = rand::rng();
    let number = rng.random_range(0..999);
    format!("{}{}", substring, number)
}

pub fn generate_token() -> String {
    let my_uuid = Uuid::new_v4();
    my_uuid.to_string()
}

fn remove_special_chars_filter(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect()
}

