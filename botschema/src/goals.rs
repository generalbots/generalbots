use crate::core::{branches};

diesel::table! {
    okr_objectives (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    owner_id -> Uuid,
    parent_id -> Nullable<Uuid>,
    #[max_length = 500]
    title -> Varchar,
    description -> Nullable<Text>,
    #[max_length = 50]
    period -> Varchar,
    period_start -> Nullable<Date>,
    period_end -> Nullable<Date>,
    #[max_length = 50]
    status -> Varchar,
    progress -> Numeric,
    #[max_length = 50]
    visibility -> Varchar,
    weight -> Numeric,
    tags -> Array<Nullable<Text>>,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    branch_id -> Uuid,
    // #3249 — reversible lifecycle. `NULL` means live; a timestamp means
    // archived (hidden from the default reads, read-only, restorable).
    archived_at -> Nullable<Timestamptz>,
    // #3251 — organization hierarchy. `level` is company/department/team/
    // individual; the two unit ids scope a department/team objective. Existing
    // rows defaulted to `individual` with both ids NULL, so nothing was
    // reassigned by the migration.
    #[max_length = 20]
    level -> Varchar,
    department_id -> Nullable<Uuid>,
    team_id -> Nullable<Uuid>,
    }
}


diesel::table! {
    okr_key_results (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    objective_id -> Uuid,
    owner_id -> Uuid,
    #[max_length = 500]
    title -> Varchar,
    description -> Nullable<Text>,
    #[max_length = 50]
    metric_type -> Varchar,
    start_value -> Numeric,
    target_value -> Numeric,
    current_value -> Numeric,
    #[max_length = 50]
    unit -> Nullable<Varchar>,
    weight -> Numeric,
    #[max_length = 50]
    status -> Varchar,
    due_date -> Nullable<Date>,
    #[max_length = 50]
    scoring_type -> Varchar,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    branch_id -> Uuid,
    }
}


diesel::table! {
    okr_checkins (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    key_result_id -> Uuid,
    user_id -> Uuid,
    previous_value -> Nullable<Numeric>,
    new_value -> Numeric,
    note -> Nullable<Text>,
    #[max_length = 50]
    confidence -> Nullable<Varchar>,
    blockers -> Nullable<Text>,
    #[max_length = 20]
    source -> Varchar,
    created_at -> Timestamptz,
    branch_id -> Uuid,
    // #4280 — the approved commitment revision that produced this check-in's
    // measurement definition. 0 marks a legacy check-in before commitments.
    commitment_revision -> Int4,
    }
}


// #4280 — append-only approved commitment revisions. The active key result
// carries the latest approved definition; pending/rejected rows are proposals
// and never relax the commitment. `previous_grade` and `impact_snapshot` keep
// the historical report/override and the approval preview as JSON snapshots.
diesel::table! {
    okr_commitment_revisions (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    branch_id -> Uuid,
    objective_id -> Uuid,
    key_result_id -> Uuid,
    revision -> Int4,
    #[max_length = 20]
    status -> Varchar,
    baseline -> Numeric,
    target_value -> Numeric,
    #[max_length = 50]
    unit -> Nullable<Varchar>,
    #[max_length = 100]
    measurement_method -> Varchar,
    #[max_length = 20]
    direction -> Varchar,
    tolerance -> Numeric,
    weight -> Numeric,
    deadline -> Nullable<Date>,
    owner_id -> Uuid,
    #[max_length = 500]
    evidence_source -> Nullable<Varchar>,
    #[max_length = 200]
    project_revision -> Nullable<Varchar>,
    reason -> Nullable<Text>,
    evidence -> Nullable<Text>,
    proposed_by -> Uuid,
    proposed_at -> Timestamptz,
    approved_by -> Nullable<Uuid>,
    approved_at -> Nullable<Timestamptz>,
    rejected_by -> Nullable<Uuid>,
    rejected_at -> Nullable<Timestamptz>,
    effective_at -> Nullable<Timestamptz>,
    base_revision -> Int4,
    previous_grade -> Jsonb,
    impact_snapshot -> Jsonb,
    created_at -> Timestamptz,
    }
}


// #3223/#3225 — long-horizon goal runs. Columns mirror the migrations
// (6.8.13, 6.8.10, 6.9.17, 6.9.18); the query layer still uses raw SQL because
// a checkpoint reads a joined key-result snapshot, but the table lives here so
// the #1497 rule holds: one `table!` source, no local copies.
diesel::table! {
    goal_runs (id) {

    id -> Uuid,
    objective_id -> Uuid,
    key_result_id -> Nullable<Uuid>,
    user_id -> Uuid,
    step_value -> Numeric,
    interval_seconds -> Int4,
    status -> Text,
    checkpoints -> Int4,
    last_value -> Nullable<Numeric>,
    next_checkpoint_at -> Nullable<Timestamptz>,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    instruction -> Nullable<Text>,
    program_ref -> Nullable<Text>,
    mode -> Text,
    auto_check_in -> Bool,
    timeout_seconds -> Int4,
    reason -> Nullable<Text>,
    last_output -> Nullable<Text>,
    last_slot -> Nullable<BigInt>,
    last_run_at -> Nullable<Timestamptz>,
    schedule_mode -> Text,
    cron -> Nullable<Text>,
    cron_tz -> Text,
    failure_count -> Int4,
    max_failures -> Int4,
    }
}


diesel::table! {
    okr_templates (id) {
    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    #[max_length = 255]
    name -> Varchar,
    description -> Nullable<Text>,
    #[max_length = 100]
    category -> Nullable<Varchar>,
    objective_template -> Jsonb,
    key_result_templates -> Jsonb,
    is_system -> Bool,
    usage_count -> Int4,
    created_by -> Nullable<Uuid>,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    branch_id -> Uuid,
    }
}


diesel::table! {
    okr_comments (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    objective_id -> Nullable<Uuid>,
    key_result_id -> Nullable<Uuid>,
    user_id -> Uuid,
    content -> Text,
    parent_comment_id -> Nullable<Uuid>,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    branch_id -> Uuid,
    }
}


diesel::table! {
    okr_activity_log (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    objective_id -> Nullable<Uuid>,
    key_result_id -> Nullable<Uuid>,
    user_id -> Uuid,
    #[max_length = 50]
    activity_type -> Varchar,
    description -> Nullable<Text>,
    old_value -> Nullable<Text>,
    new_value -> Nullable<Text>,
    metadata -> Jsonb,
    created_at -> Timestamptz,
    branch_id -> Uuid,
    }
}


// #3248 — the human side of OKR grading. The score itself is derived from the
// key results on every read; this table keeps the manual score/status override
// (who, when, why) and the grade pinned when a period closed. The key is
// (objective, period), so a new cycle gets its own row and a closed grade is
// never rewritten.
diesel::table! {
    okr_objective_grades (objective_id, period) {

    objective_id -> Uuid,
    #[max_length = 50]
    period -> Varchar,
    org_id -> Uuid,
    bot_id -> Uuid,
    branch_id -> Uuid,
    score_override -> Nullable<Numeric>,
    override_reason -> Nullable<Text>,
    override_by -> Nullable<Uuid>,
    override_at -> Nullable<Timestamptz>,
    #[max_length = 50]
    status_override -> Nullable<Varchar>,
    status_reason -> Nullable<Text>,
    status_by -> Nullable<Uuid>,
    status_at -> Nullable<Timestamptz>,
    pinned_grade -> Nullable<Numeric>,
    pinned_at -> Nullable<Timestamptz>,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    }
}


// #3251 — the organization hierarchy the objective level names. `okr_org_units`
// is the company → department → team tree (one company root and one slug per
// branch); `okr_org_unit_members` says who leads and who belongs to a unit, and
// is what the RBAC and visibility rules read.
diesel::table! {
    okr_org_units (id) {

    id -> Uuid,
    org_id -> Uuid,
    branch_id -> Uuid,
    parent_id -> Nullable<Uuid>,
    #[max_length = 20]
    kind -> Varchar,
    #[max_length = 255]
    name -> Varchar,
    #[max_length = 80]
    slug -> Varchar,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    }
}


diesel::table! {
    okr_org_unit_members (id) {

    id -> Uuid,
    org_id -> Uuid,
    branch_id -> Uuid,
    unit_id -> Uuid,
    user_id -> Uuid,
    #[max_length = 20]
    role -> Varchar,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    }
}


// #3217 — goals alerts and reminders. `okr_alert_rules` is the rule set,
// `okr_alerts` the crossing history (open / acked / resolved).
diesel::table! {
    okr_alert_rules (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    branch_id -> Uuid,
    objective_id -> Nullable<Uuid>,
    key_result_id -> Nullable<Uuid>,
    #[max_length = 20]
    scope -> Varchar,
    #[max_length = 50]
    rule_kind -> Varchar,
    threshold_days -> Nullable<Int4>,
    #[max_length = 50]
    channel -> Varchar,
    enabled -> Bool,
    created_by -> Nullable<Uuid>,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    }
}


diesel::table! {
    okr_alerts (id) {

    id -> Uuid,
    org_id -> Uuid,
    bot_id -> Uuid,
    branch_id -> Uuid,
    rule_id -> Nullable<Uuid>,
    #[max_length = 50]
    rule_kind -> Varchar,
    #[max_length = 20]
    scope -> Varchar,
    objective_id -> Nullable<Uuid>,
    key_result_id -> Nullable<Uuid>,
    owner_id -> Nullable<Uuid>,
    #[max_length = 20]
    severity -> Varchar,
    #[max_length = 100]
    code -> Varchar,
    #[max_length = 20]
    state -> Varchar,
    payload -> Jsonb,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    acked_at -> Nullable<Timestamptz>,
    acked_by -> Nullable<Uuid>,
    resolved_at -> Nullable<Timestamptz>,
    }
}


// #4270 — durable links from a key result to engineering milestones, plus the
// append-only sign-off history. The tables are modelled here (#1497) even
// though the Goals handlers use scoped raw SQL for the joined reads.
diesel::table! {
    goal_milestone_links (id) {

    id -> Uuid,
    org_id -> Uuid,
    branch_id -> Uuid,
    bot_id -> Uuid,
    key_result_id -> Uuid,
    project_id -> Uuid,
    milestone_id -> Uuid,
    milestone_source_uid -> Nullable<BigInt>,
    #[max_length = 20]
    measurement_mode -> Varchar,
    acceptance_criteria -> Nullable<Text>,
    approver_id -> Nullable<Uuid>,
    active -> Bool,
    created_by -> Uuid,
    created_at -> Timestamptz,
    updated_at -> Timestamptz,
    }
}

diesel::table! {
    goal_milestone_events (id) {

    id -> Uuid,
    org_id -> Uuid,
    branch_id -> Uuid,
    bot_id -> Uuid,
    link_id -> Uuid,
    key_result_id -> Uuid,
    project_id -> Uuid,
    milestone_id -> Uuid,
    #[max_length = 20]
    event_type -> Varchar,
    project_revision -> BigInt,
    evidence_ref -> Nullable<Text>,
    note -> Nullable<Text>,
    actor_id -> Uuid,
    #[max_length = 128]
    idempotency_key -> Nullable<Varchar>,
    created_at -> Timestamptz,
    }
}

diesel::joinable!(goal_milestone_links -> okr_key_results (key_result_id));
diesel::joinable!(goal_milestone_events -> goal_milestone_links (link_id));
diesel::joinable!(goal_milestone_events -> okr_key_results (key_result_id));
diesel::joinable!(okr_alert_rules -> branches (branch_id));
diesel::joinable!(okr_alerts -> branches (branch_id));
diesel::joinable!(goal_runs -> okr_objectives (objective_id));
diesel::joinable!(goal_runs -> okr_key_results (key_result_id));
diesel::joinable!(okr_objectives -> branches (branch_id));
diesel::joinable!(okr_key_results -> branches (branch_id));
diesel::joinable!(okr_key_results -> okr_objectives (objective_id));
diesel::joinable!(okr_checkins -> branches (branch_id));
diesel::joinable!(okr_checkins -> okr_key_results (key_result_id));
diesel::joinable!(okr_commitment_revisions -> branches (branch_id));
diesel::joinable!(okr_commitment_revisions -> okr_objectives (objective_id));
diesel::joinable!(okr_commitment_revisions -> okr_key_results (key_result_id));
diesel::joinable!(okr_templates -> branches (branch_id));
diesel::joinable!(okr_comments -> branches (branch_id));
diesel::joinable!(okr_activity_log -> branches (branch_id));
diesel::joinable!(okr_objective_grades -> okr_objectives (objective_id));
diesel::joinable!(okr_objective_grades -> branches (branch_id));
diesel::joinable!(okr_org_units -> branches (branch_id));
diesel::joinable!(okr_org_unit_members -> okr_org_units (unit_id));
diesel::joinable!(okr_org_unit_members -> branches (branch_id));

#[cfg(test)]
#[path = "goals_archive_tests.rs"]
mod archive_tests;

#[cfg(test)]
mod tests {
    /// #3225: the schedule/failure-policy columns and the one-active-run rule
    /// must ship with a reversible migration, and the table must be modelled
    /// here (#1497) rather than copied into a feature crate.
    const RUN_UP: &str = include_str!("../../botserver/migrations/6.9.19-goal-run-schedule-policy/up.sql");
    const RUN_DOWN: &str =
        include_str!("../../botserver/migrations/6.9.19-goal-run-schedule-policy/down.sql");

    #[test]
    fn goal_run_schedule_and_failure_policy_are_reversible() {
        for column in ["schedule_mode", "cron", "cron_tz", "failure_count", "max_failures"] {
            assert!(
                RUN_UP.contains(&format!("ADD COLUMN IF NOT EXISTS {column}")),
                "up.sql must add {column}"
            );
            assert!(
                RUN_DOWN.contains(&format!("DROP COLUMN IF EXISTS {column}")),
                "down.sql must drop {column}"
            );
        }
        assert!(
            RUN_UP.contains("CHECK (schedule_mode IN ('interval', 'cron'))"),
            "the schedule mode is constrained"
        );
        assert!(
            RUN_UP.contains("(schedule_mode = 'cron' AND cron IS NOT NULL)"),
            "cron mode requires an expression"
        );
        assert!(
            RUN_UP.contains("CHECK (max_failures BETWEEN 1 AND 100)"),
            "the failure budget is bounded"
        );
        assert!(
            RUN_DOWN.contains("DROP INDEX IF EXISTS goal_runs_one_active_per_key_result"),
            "down.sql must drop the partial unique index"
        );
        for default in ["DEFAULT 'interval'", "DEFAULT 'UTC'", "DEFAULT 3"] {
            assert!(
                RUN_UP.contains(default),
                "existing runs must keep working with {default}"
            );
        }
        assert!(
            !RUN_UP.contains("last_value"),
            "the schedule migration must not rewrite a key-result value"
        );
        assert!(
            !RUN_DOWN.contains("status = 'running'"),
            "rollback must not resurrect duplicate active runs"
        );
    }

    #[test]
    fn one_active_run_per_key_result_is_database_enforced() {
        assert!(
            RUN_UP.contains("CREATE UNIQUE INDEX IF NOT EXISTS goal_runs_one_active_per_key_result"),
            "the index must be unique"
        );
        assert!(
            RUN_UP.contains("WHERE status = 'running' AND key_result_id IS NOT NULL"),
            "the index is partial: paused and orphan runs may coexist"
        );
        assert!(
            RUN_UP.contains("reason = 'duplicate_active_run'"),
            "pre-existing duplicates are paused, never silently deleted"
        );
    }

    #[test]
    fn goal_runs_columns_are_declared_once_in_botschema() {
        let source = include_str!("goals.rs");
        for column in [
            ["schedule_", "mode -> Text"].concat(),
            ["cron -> ", "Nullable<Text>"].concat(),
            ["cron_", "tz -> Text"].concat(),
            ["failure_", "count -> Int4"].concat(),
            ["max_", "failures -> Int4"].concat(),
            ["last_slot -> ", "Nullable<BigInt>"].concat(),
        ] {
            assert!(
                source.contains(&column),
                "botschema::goal_runs must model {column}"
            );
        }
        let joinable = ["goal_runs -> okr_", "key_results (key_result_id)"].concat();
        assert!(
            source.contains(&joinable),
            "goal_runs is joinable to its key result"
        );
    }
}

#[cfg(test)]
mod alignment_tests {
    /// #3231: alignment is `okr_objectives.parent_id` only, so the many-to-many
    /// `okr_alignments` table is no longer part of the schema. Including both
    /// migration files here also keeps the drop reversible: a build fails when
    /// either side disappears.
    const UP: &str = include_str!("../../botserver/migrations/6.9.14-drop-okr-alignments/up.sql");
    const DOWN: &str =
        include_str!("../../botserver/migrations/6.9.14-drop-okr-alignments/down.sql");

    #[test]
    fn alignments_table_is_gone_and_the_drop_is_reversible() {
        // Built at runtime so this test's own source is not a false positive.
        let source = include_str!("goals.rs");
        let table_macro = ["okr_", "alignments (id)"].concat();
        let joinable = ["okr_alignments -> ", "branches (branch_id)"].concat();
        assert!(
            !source.contains(&table_macro),
            "the table! macro must be gone"
        );
        assert!(
            !source.contains(&joinable),
            "the joinable! entry must be gone"
        );

        assert!(
            UP.contains("DROP TABLE IF EXISTS okr_alignments CASCADE"),
            "up.sql must drop the table"
        );
        assert!(
            DOWN.contains("CREATE TABLE IF NOT EXISTS okr_alignments"),
            "down.sql must recreate the table"
        );
        assert!(
            DOWN.contains("UNIQUE(child_objective_id, parent_objective_id)"),
            "down.sql must restore the original uniqueness constraint"
        );
    }
}
