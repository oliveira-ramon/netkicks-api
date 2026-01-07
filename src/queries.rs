pub const USER_FETCH: &str = "SELECT * FROM users WHERE id = $1";

pub const USER_REGISTER: &str = "INSERT INTO users(email, name, password, email_verification_code) VALUES($1, $2, MD5($3), $4)";
pub const USER_AUTH: &str = "SELECT * FROM users WHERE email = $1 AND password = MD5($2) AND email_verification_code IS NULL";
// pub const VERIFY_EMAIL_ACTIVATION_CODE: &str = "SELECT id FROM users WHERE id = $1 AND email_verification_code = $2";
pub const USER_REMOVE_EMAIL_VERIFICATION_CODE: &str = "UPDATE users SET email_verification_code = null WHERE email = $1 AND email_verification_code = $2";
pub const USER_UPDATE_TOKEN: &str = "UPDATE users SET token = $1 WHERE id = $2";

pub const USER_CHECK_TOKEN: &str = "SELECT id FROM users WHERE id = $1 AND token = $2";
pub const USER_VERIFY_EMAIL_VERIFICATION_CODE: &str = "SELECT id FROM users WHERE email = $1 AND email_verification_code = $2";

pub const USER_UPDATE: &str = "UPDATE users SET [VALUES] WHERE id=$1";