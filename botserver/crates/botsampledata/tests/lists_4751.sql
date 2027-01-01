-- Run only in an explicit transaction on a sample-enabled branch.
-- Bind the same transaction-local settings as business::seed_lists.
SELECT set_config('gb.lists_sample_branch', :'branch_id'::uuid::text, true),
       set_config('gb.lists_sample_run', (SELECT id::text FROM sample_data_runs
           WHERE branch_id = :'branch_id' AND marker = 'gb-sample' AND status = 'enabled'), true),
       set_config('gb.lists_sample_bot', (SELECT id::text FROM bots
           WHERE branch_id = :'branch_id' ORDER BY is_default_for_branch DESC, created_at LIMIT 1), true);
\ir ../src/branch/common/lists.sql
