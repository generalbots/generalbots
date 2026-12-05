-- #3225 — cron schedules, a failure policy and one active run per key result.
--
-- #3223 made a run do real work; this migration adds *when* it runs and what
-- happens when it keeps failing. `goal_runs` remains the single table — no
-- parallel run store is introduced.
--
-- Schedule: `schedule_mode` is `interval` (the #3223 behaviour, bounded by the
-- existing 5s..24h `interval_seconds` cap) or `cron` (a five-field expression
-- with an IANA time zone). The expression itself is validated in Rust
-- (`botanalytics::goals::goal_schedule`) because SQL cannot evaluate a cron
-- string; the database enforces the *pairing* so a cron run can never exist
-- without an expression, and an interval run can never carry one.
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS schedule_mode TEXT NOT NULL DEFAULT 'interval';
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS cron TEXT;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS cron_tz TEXT NOT NULL DEFAULT 'UTC';
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS failure_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS max_failures INTEGER NOT NULL DEFAULT 3;

ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_schedule_mode_check;
ALTER TABLE goal_runs ADD CONSTRAINT goal_runs_schedule_mode_check
    CHECK (schedule_mode IN ('interval', 'cron'));

ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_cron_presence_check;
ALTER TABLE goal_runs ADD CONSTRAINT goal_runs_cron_presence_check
    CHECK (
        (schedule_mode = 'interval' AND cron IS NULL)
        OR (schedule_mode = 'cron' AND cron IS NOT NULL)
    );

ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_failure_count_check;
ALTER TABLE goal_runs ADD CONSTRAINT goal_runs_failure_count_check
    CHECK (failure_count >= 0);

ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_max_failures_check;
ALTER TABLE goal_runs ADD CONSTRAINT goal_runs_max_failures_check
    CHECK (max_failures BETWEEN 1 AND 100);

-- One active run per key result. A background runner may only be alive for one
-- run of a key result at a time, otherwise two tasks write the same key result.
-- Rows written before this migration may already violate the rule, so the
-- newest `running` run per key result keeps the slot and the rest are paused
-- (no value is rewritten; #3223 already retired the old simulations this way).
UPDATE goal_runs g
   SET status = 'paused', reason = 'duplicate_active_run', updated_at = NOW()
 WHERE g.status = 'running'
   AND g.key_result_id IS NOT NULL
   AND g.id NOT IN (
       SELECT id FROM (
           SELECT id,
                  ROW_NUMBER() OVER (
                      PARTITION BY key_result_id
                      ORDER BY created_at DESC, id DESC
                  ) AS position
             FROM goal_runs
            WHERE status = 'running' AND key_result_id IS NOT NULL
       ) ranked
       WHERE ranked.position = 1
   );

CREATE UNIQUE INDEX IF NOT EXISTS goal_runs_one_active_per_key_result
    ON goal_runs (key_result_id)
    WHERE status = 'running' AND key_result_id IS NOT NULL;
