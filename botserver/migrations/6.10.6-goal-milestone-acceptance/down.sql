DROP INDEX IF EXISTS idx_goal_milestone_events_key_result;
DROP INDEX IF EXISTS idx_goal_milestone_events_link;
DROP INDEX IF EXISTS uq_goal_milestone_events_idempotency;
DROP TABLE IF EXISTS goal_milestone_events;

DROP INDEX IF EXISTS idx_goal_milestone_links_project;
DROP INDEX IF EXISTS idx_goal_milestone_links_key_result;
DROP INDEX IF EXISTS uq_goal_milestone_links_pair;
DROP TABLE IF EXISTS goal_milestone_links;
