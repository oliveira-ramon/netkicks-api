SELECT * from users;
SELECT * from user_team_history;
SELECT * from invitations;
SELECT * from matches;
SELECT * from teams;
SELECT * from user_match_history;

TRUNCATE users CASCADE;
TRUNCATE teams CASCADE;
TRUNCATE user_team_history CASCADE;
TRUNCATE matches CASCADE;
TRUNCATE invitations CASCADE;
TRUNCATE user_match_history CASCADE;

DROP TABLE users CASCADE;
DROP TABLE teams CASCADE;
DROP TABLE user_team_history CASCADE;
DROP TABLE invitations CASCADE;
DROP TABLE matches CASCADE;
DROP TABLE user_match_history CASCADE;

SELECT SUM(goals)::INTEGER from user_history WHERE team_id = 1 AND user_id = 1;

SELECT SUM(goals) as goals, SUM(assists) as assists, SUM(matches) as matches from user_history WHERE user_id = 1 AND team_id = 1;

SELECT SUM(goals) as goals FROM user_history WHERE user_id = 1 AND team_id = 1;

SELECT goals FROM user_history WHERE user_id=1 AND team_id=1;

SELECT user_id FROM user_history WHERE user_id=1 LIMIT 1;

SELECT joined_date FROM user_history WHERE user_id = 1 AND team_id = 1 ORDER BY id DESC LIMIT 1;

SELECT * from user_history;

SELECT
    users.id,
    users.name,
    users.position,
    users.role,
    (SELECT sum(user_history.goals) FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=1) AS goals,
    (SELECT sum(user_history.assists) FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=1) AS assists,
    (SELECT sum(user_history.matches) FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=1) AS matches,
    (SELECT user_history.joined_date FROM user_history WHERE user_history.user_id = users.id AND user_history.team_id=1 ORDER by user_history.id DESC LIMIT 1) AS joined_date
FROM users, user_history
WHERE team=1
GROUP BY users.id;

SELECT invitations.id, invitations.user_id, invitations.team_id, users.name AS user_name, teams.name AS team_name
FROM invitations, users, teams
WHERE
invitations.user_id = users.id
AND invitations.team_id = teams.id
AND user_id=11;

SELECT users.id, users.name, users.country, users.points, users.position, users.team, teams.name AS team_name
FROM users
LEFT JOIN teams ON users.team = teams.id OR (users.team IS NULL)
-- WHERE users.country='us' AND users.position=1
ORDER BY users.points DESC LIMIT 100;

SELECT
    users.id,
    users.name,
    users.points,
    users.premium_ends_on,
    users.country,
    teams.id AS team_id,
    teams.name AS team_name,
    ROW_NUMBER() OVER (ORDER BY users.points DESC) AS rank
FROM users
LEFT JOIN teams
ON users.team = teams.id
WHERE
    users.country='us' AND users.position=1
LIMIT 2;

SELECT
    users.id,
    users.name,
    users.points,
    users.premium_ends_on,
    users.country,
    teams.id AS team_id,
    teams.name AS team_name,
    ROW_NUMBER() OVER (ORDER BY users.points DESC) AS rank
FROM users
LEFT JOIN teams ON users.team = teams.id
LIMIT 500;

SELECT
    ROW_NUMBER() OVER (ORDER BY users.points DESC) AS rank,
    users.id,
    users.name,
    users.points,
    users.premium_ends_on,
    users.country,
    users.position,
    teams.id AS team_id,
    teams.name AS team_name
FROM users
LEFT JOIN teams ON users.team = teams.id
WHERE users.country IS NOT NULL AND position=1 LIMIT 500;

SELECT * FROM matches  ORDER BY created_on DESC OFFSET 0 LIMIT 100;

UPDATE matches SET events = NULL;

SELECT
    m.id as match_id,
    elem.value ->> 'type' AS type,
    elem.value ->> 'user_id' AS user_id,
    elem.value ->> 'user_name' AS user_name,
    elem.value ->> 'time' AS time
FROM
    matches AS m,
    jsonb_array_elements(m.events) AS elem
WHERE
    elem.value ->> 'user_id' = '6';


SELECT
    m.id as match_id,
    elem.value ->> 'type' AS type,
    elem.value ->> 'user_id' AS user_id,
    elem.value ->> 'user_name' AS user_name,
    elem.value ->> 'time' AS time
FROM
    matches AS m,
    jsonb_array_elements(m.events) AS elem
WHERE
    elem.value ->> 'user_id' = '6';


SELECT
    DISTINCT m.id as id
FROM
    matches AS m,
    jsonb_array_elements(m.events) AS elem
WHERE
    elem.value ->> 'user_id' = '6';

SELECT DISTINCT
    m.id as id,
    m.home_team,
    m.away_team,
    m.home_goals,
    m.away_goals,
    m.created_on,
    m.duration
FROM matches AS m, jsonb_array_elements(m.events) AS elem
WHERE elem.value ->> 'user_id' = '6' ORDER BY m.created_on DESC OFFSET 1 LIMIT 2;

SELECT DISTINCT m.id as id FROM matches AS m, jsonb_array_elements(m.events) AS elem WHERE elem.value ->> 'user_id' = '6';

SELECT DISTINCT m.id as id, m.home_team, m.away_team, m.created_on FROM matches AS m, jsonb_array_elements(m.events) AS elem WHERE elem.value ->> 'user_id' = '6' ORDER BY m.created_on DESC;

SELECT DISTINCT m.id as id, m.home_team, m.away_team, m.home_goals, m.away_goals, m.created_on FROM matches AS m, jsonb_array_elements(m.events) AS elem WHERE elem.value ->> 'user_id' = '6' ORDER BY m.created_on DESC;

SELECT * from user_history;

UPDATE users
SET goals = goals + 1
WHERE id = 6;

UPDATE user_history
SET goals = user_history.goals + 1
WHERE user_history.id = (SELECT id FROM user_history WHERE user_id = 6 AND left_date IS NULL ORDER BY id DESC LIMIT 1);

SELECT team FROM users WHERE users.id = 6;

SELECT id FROM user_history WHERE user_id = 6 AND left_date IS NULL ORDER BY id DESC LIMIT 1;

UPDATE matches SET events = NULL WHERE id = 1;

SELECT * FROM matches;

UPDATE matches
SET events = COALESCE(events, '[]'::jsonb) || '{"time":4,"team_id":8}'::jsonb
WHERE id = 2;

SELECT
    user_history.id,
    user_history.user_id,
    user_history.team_id,
    user_history.goals,
    user_history.assists,
    user_history.matches,
    user_history.joined_date,
    user_history.left_date,
    teams.name as team_name,
    teams.country as team_country
FROM user_history, teams
WHERE user_history.user_id = teams.id AND user_history.user_id = 12 ORDER BY joined_date DESC LIMIT 50 OFFSET 0;

INSERT INTO teams(name) VALUES ('TeamB');

INSERT INTO teams(name) VALUES ('TeamB');

INSERT INTO users(name, email, password, team) VALUES ('w', 'w@w.com', 'asd', 1);

SELECT count(id) FROM users WHERE team = 1 AND premium_ends_on >= CURRENT_TIMESTAMP;

SELECT * FROM users;
SELECT * FROM teams;
SELECT * FROM matches;

ALTER TABLE users
    ALTER COLUMN points TYPE REAL;

SELECT * FROM user_match_history WHERE user_id = 1 OFFSET 0 LIMIT 2;

UPDATE user_team_history
SET goals = goals + 2, assists = assists + 2, matches = matches + 1
WHERE user_team_history.id = (SELECT id FROM user_team_history WHERE user_id = 1 AND left_date IS NULL ORDER BY id DESC LIMIT 1);

SELECT * FROM matches WHERE id = $1 OR token = $2;

SELECT
    m.*,
    t.name as home_team_name,
    t.name as away_team_name
FROM
    matches AS m
        JOIN
    teams AS t ON m.home_team = t.id AND m.away_team = t.id;

select * from teams;
select * from matches;
select * from servers;


SELECT
    matches.*,
    (SELECT name FROM teams WHERE id = matches.home_team) as home_team_name,
    (SELECT name FROM teams WHERE id = matches.away_team) as away_team_name,
    (SELECT logo_url FROM teams WHERE id = matches.home_team) as home_logo_url,
    (SELECT logo_url FROM teams WHERE id = matches.away_team) as away_logo_url,
    (SELECT name FROM servers WHERE id = matches.server) as server_name,
    (SELECT ip FROM servers WHERE id = matches.server) as ip,
    (SELECT port FROM servers WHERE id = matches.server) as port,
    (SELECT country FROM servers WHERE id = matches.server) as country
FROM matches WHERE id = 6;

SELECT
    matches.*,
    (SELECT name FROM teams WHERE id = matches.home_team) as home_team_name,
    (SELECT name FROM teams WHERE id = matches.away_team) as away_team_name,
    (SELECT logo_url FROM teams WHERE id = matches.home_team) as home_logo_url,
    (SELECT logo_url FROM teams WHERE id = matches.away_team) as away_logo_url,
    (SELECT name FROM servers WHERE id = matches.server) as server_name,
    (SELECT ip FROM servers WHERE id = matches.server) as ip,
    (SELECT port FROM servers WHERE id = matches.server) as port,
    (SELECT country FROM servers WHERE id = matches.server) as country
FROM matches
WHERE (is_training=true) AND (away_team = 1 OR home_team = 1)
OFFSET 0 LIMIT 22;