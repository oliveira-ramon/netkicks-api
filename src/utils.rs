use chrono::{NaiveDateTime, Utc};
use rand;
use rand::Rng;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub fn apply_hash(value: Option<String>) -> Option<String> {
    if (value.is_none()) {
        None
    }
    else {
        let mut hasher = Sha256::new();
        hasher.update(value.unwrap_or(String::new()).as_bytes());
        let result = hasher.finalize();
        Option::from(format!("{:x}", result))
    }
}

pub fn format_naive_time(timestamp: Option<NaiveDateTime>) -> Option<String> {
    if (timestamp.is_none()) {
         None
    }
    else {
        if let (timestamp) = timestamp.unwrap() {
            let stringified_timestamp = timestamp.format("%b %d %Y").to_string();
            Some(stringified_timestamp)
        }
        else {
            None
        }
    }
}

pub fn check_premium_status(premium_ends_on: Option<NaiveDateTime>) -> Option<bool> {
    if premium_ends_on.is_none() {
        return Some(false)
    }
    let now = Utc::now().naive_local();
    let end = premium_ends_on.unwrap_or(now);
    Some(end >= now)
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

