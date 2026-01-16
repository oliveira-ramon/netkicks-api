SELECT * from users;
SELECT * from user_history;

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