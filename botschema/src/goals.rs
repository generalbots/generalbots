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


diesel::joinable!(okr_alert_rules -> branches (branch_id));
diesel::joinable!(okr_alerts -> branches (branch_id));
diesel::joinable!(okr_objectives -> branches (branch_id));
diesel::joinable!(okr_key_results -> branches (branch_id));
diesel::joinable!(okr_key_results -> okr_objectives (objective_id));
diesel::joinable!(okr_checkins -> branches (branch_id));
diesel::joinable!(okr_checkins -> okr_key_results (key_result_id));
diesel::joinable!(okr_templates -> branches (branch_id));
diesel::joinable!(okr_comments -> branches (branch_id));
diesel::joinable!(okr_activity_log -> branches (branch_id));

#[cfg(test)]
mod tests {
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
