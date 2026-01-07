SELECT * FROM users;
DROP TABLE users;
DELETE FROM users;
SELECT * FROM users WHERE email = 'mike@test.com' AND password = MD5('ddd') AND email_verification_code IS NULL;
SELECT id FROM users WHERE id = 1 AND email_verification_code = 357655;
INSERT INTO users(email, name, password, email_verification_code) VALUES('a@test.com', 'test', MD5('test'));
SELECT id FROM users WHERE id = 1 AND email_verification_code = '26882';
UPDATE users SET email_verification_code = null WHERE id = 1 AND email_verification_code = null;
UPDATE users SET points = '6998999' WHERE id = 1;
UPDATE users SET is_public = 'true' WHERE id = 1;
UPDATE users SET name='test000',password='xxxxxx' WHERE id = 1;

CREATE TABLE IF NOT EXISTS users (
    id SERIAL PRIMARY KEY,
    name VARCHAR(20) NOT NULL UNIQUE,
    email VARCHAR(80) NOT NULL UNIQUE CHECK (email ~* '^[A-Za-z0-9._%-]+@[A-Za-z0-9.-]+[.][A-Za-z]+$'),
    password VARCHAR(32) NOT NULL,
    email_verification_code VARCHAR(6),
    token VARCHAR(36),
    points INTEGER DEFAULT 0
);

