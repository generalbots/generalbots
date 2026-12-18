//! #4222 — turn a weekly exception into an assigned recovery task and verify
//! its impact from a subsequent trusted reading.
//!
//! The task reuses Tasks and `entity_links` (a durable `task -> key_result`
//! link plus a `task -> goal` link for the Related panel), carries a return
//! link to the review row, and is idempotent per `idempotency_key`. Completing
//! the task never verifies the outcome: only a trusted check-in after
//! completion that reaches the expected measurable change does.

use super::followup_rules::{
    parse_tag_value, verify_impact, FollowUpReading, BASELINE_PREFIX, DIRECTION_PREFIX,
    EXPECTED_PREFIX, RETURN_PREFIX,
};
use super::*;
use axum::http::HeaderMap;
use chrono::{DateTime, NaiveDate};
use diesel::sql_types::{Bool, Date, Double, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct ContextRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) key_result_id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) key_result_title: String,
    #[diesel(sql_type = SqlUuid)]
    pub(super) objective_id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) objective_title: String,
    #[diesel(sql_type = Text)]
    pub(super) period: String,
    #[diesel(sql_type = Text)]
    pub(super) objective_status: String,
    #[diesel(sql_type = Text)]
    pub(super) kr_status: String,
    #[diesel(sql_type = SqlUuid)]
    pub(super) key_result_owner: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub(super) objective_owner: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) owner_name: Option<String>,
    #[diesel(sql_type = Text)]
    pub(super) visibility: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(super) department_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(super) team_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) archived_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) unit: Option<String>,
    #[diesel(sql_type = Double)]
    pub(super) baseline: f64,
    #[diesel(sql_type = Double)]
    pub(super) current: f64,
    #[diesel(sql_type = Double)]
    pub(super) target: f64,
    #[diesel(sql_type = Nullable<Date>)]
    pub(super) due_date: Option<NaiveDate>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) last_evidence_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) last_evidence_source: Option<String>,
    #[diesel(sql_type = Nullable<Double>)]
    pub(super) previous_value: Option<f64>,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct CheckInRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
    #[diesel(sql_type = Double)]
    pub(super) value: f64,
    #[diesel(sql_type = Text)]
    pub(super) source: String,
    #[diesel(sql_type = Timestamptz)]
    pub(super) created_at: DateTime<Utc>,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct TaskRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) title: String,
    #[diesel(sql_type = Text)]
    pub(super) status: String,
    #[diesel(sql_type = Text)]
    pub(super) priority: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(super) assignee_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) assignee_name: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) due_date: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Date>)]
    pub(super) due_date_only: Option<NaiveDate>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) created_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) completed_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Text)]
    pub(super) tags_json: String,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct ApprovalRow {
    #[diesel(sql_type = Text)]
    pub(super) run_id: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub(super) slot: i64,
    #[diesel(sql_type = Nullable<Double>)]
    pub(super) value: Option<f64>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) output: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct UserOptionRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) name: String,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct AssigneeCheckRow {
    #[diesel(sql_type = Bool)]
    pub(super) is_active: bool,
    #[diesel(sql_type = Bool)]
    pub(super) has_orgs: bool,
    #[diesel(sql_type = Bool)]
    pub(super) in_org: bool,
    #[diesel(sql_type = Bool)]
    pub(super) contact_in_branch: bool,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct OrgRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) org_id: Uuid,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct UuidRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
}

pub(super) fn tags_of(row: &TaskRow) -> Vec<String> {
    serde_json::from_str::<Vec<Option<String>>>(&row.tags_json)
        .map(|tags| tags.into_iter().flatten().collect())
        .unwrap_or_default()
}

pub(super) fn load_context(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Option<ContextRow>, GoalsError> {
    diesel::sql_query(
        "SELECT k.id AS key_result_id, k.title AS key_result_title, o.id AS objective_id, \
                o.title AS objective_title, o.period, o.status AS objective_status, \
                k.status AS kr_status, k.owner_id AS key_result_owner, \
                o.owner_id AS objective_owner, COALESCE(NULLIF(u.username, ''), u.email) AS owner_name, \
                o.visibility, o.department_id, o.team_id, o.archived_at, k.unit, \
                k.start_value::double precision AS baseline, \
                k.current_value::double precision AS current, \
                k.target_value::double precision AS target, k.due_date, \
                last.created_at AS last_evidence_at, last.source AS last_evidence_source, \
                prev.new_value::double precision AS previous_value \
           FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
           LEFT JOIN users u ON u.id = k.owner_id \
           LEFT JOIN LATERAL (SELECT c.created_at, c.source FROM okr_checkins c \
                WHERE c.key_result_id = k.id ORDER BY c.created_at DESC LIMIT 1) last ON TRUE \
           LEFT JOIN LATERAL (SELECT p.new_value FROM okr_checkins p \
                WHERE p.key_result_id = k.id ORDER BY p.created_at DESC OFFSET 1 LIMIT 1) prev ON TRUE \
          WHERE k.id = $1 AND k.org_id = $2 AND k.branch_id = $3",
    )
    .bind::<SqlUuid, _>(key_result_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<ContextRow>(conn)
    .optional()
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(super) fn load_readings(
    conn: &mut PgConnection,
    key_result_id: Uuid,
) -> Result<Vec<CheckInRow>, GoalsError> {
    diesel::sql_query(
        "SELECT id, new_value::double precision AS value, source, created_at \
           FROM okr_checkins WHERE key_result_id = $1 \
          ORDER BY created_at DESC LIMIT 60",
    )
    .bind::<SqlUuid, _>(key_result_id)
    .load::<CheckInRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Resolves the task workspace the same way Tasks does, so a follow-up created
/// from Goals lands in the branch the caller's Tasks API/UI can see. Falls back
/// to the Goals tenant branch when a request has no verifiable branch.
pub(super) fn task_branch_for_request(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    goals_branch_id: Uuid,
) -> Uuid {
    botsecurity_core::tenant::branch_from_claims(headers)
        .or_else(|| botsecurity_core::scope::branch_from_jwt(headers, conn))
        .filter(|branch| !branch.is_nil())
        .unwrap_or(goals_branch_id)
}

pub(super) fn load_tasks(
    conn: &mut PgConnection,
    task_branch_id: Uuid,
    goals_branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Vec<TaskRow>, GoalsError> {
    diesel::sql_query(
        "SELECT t.id, t.title, t.status, t.priority, t.assignee_id, \
                COALESCE(NULLIF(au.username, ''), au.email) AS assignee_name, \
                t.due_date, t.due_date_only, t.created_at, t.completed_at, \
                COALESCE(array_to_json(t.tags), '[]'::json)::text AS tags_json \
           FROM tasks t LEFT JOIN users au ON au.id = t.assignee_id \
          WHERE t.branch_id IN ($1, $2) AND t.tags @> ARRAY['key-result:' || $3::text] \
          ORDER BY t.created_at DESC NULLS LAST LIMIT 60",
    )
    .bind::<SqlUuid, _>(task_branch_id)
    .bind::<SqlUuid, _>(goals_branch_id)
    .bind::<Text, _>(key_result_id.to_string())
    .load::<TaskRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(super) fn load_approvals(
    conn: &mut PgConnection,
    key_result_id: Uuid,
) -> Result<Vec<ApprovalRow>, GoalsError> {
    diesel::sql_query(
        "SELECT r.id::text AS run_id, c.slot, c.value::double precision AS value, \
                c.output, c.finished_at \
           FROM goal_run_checkpoints c JOIN goal_runs r ON r.id = c.run_id \
          WHERE r.key_result_id = $1 AND c.outcome = 'succeeded' \
            AND c.finished_at IS NOT NULL AND c.value IS NOT NULL \
            AND c.checkin_source IS NULL AND COALESCE(r.auto_check_in, false) = false \
          ORDER BY c.finished_at DESC LIMIT 10",
    )
    .bind::<SqlUuid, _>(key_result_id)
    .load::<ApprovalRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(super) fn can_manage(
    actor: &super::org_unit_rules::ActorScope,
    context: &ContextRow,
    viewer_ids: &[Uuid],
) -> bool {
    let is_owner = viewer_ids.contains(&context.key_result_owner)
        || viewer_ids.contains(&context.objective_owner);
    let leads_unit = context
        .team_id
        .is_some_and(|unit| actor.leads_subtree_of(unit))
        || context
            .department_id
            .is_some_and(|unit| actor.leads_subtree_of(unit));
    super::followup_rules::manages_followup(
        actor.is_admin,
        is_owner,
        leads_unit,
        context.archived_at.is_some(),
    )
}

pub(super) fn return_link(context: &ContextRow) -> String {
    format!(
        "/goals?view=review&okr_id={}&key_result_id={}",
        context.objective_id, context.key_result_id
    )
}

pub(super) fn visible_context(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    viewer_id: Uuid,
    viewer_ids: &[Uuid],
    is_admin: bool,
) -> Result<
    (
        ContextRow,
        super::org_unit_rules::ActorScope,
    ),
    GoalsError,
> {
    let actor = super::org_unit_store::load_scope(
        conn,
        org_id,
        branch_id,
        viewer_id,
        viewer_ids,
        is_admin,
    )?;
    let context = load_context(conn, org_id, branch_id, key_result_id)?
        .ok_or_else(|| GoalsError::NotFound(key_result_id.to_string()))?;
    if !super::objective_visible_in_scope(
        &actor,
        &context.visibility,
        context.objective_owner,
        context.department_id,
        context.team_id,
        viewer_ids,
    ) {
        return Err(GoalsError::NotFound(key_result_id.to_string()));
    }
    Ok((context, actor))
}

pub(super) fn eligible_assignees(
    conn: &mut PgConnection,
    org_id: Uuid,
) -> Result<Vec<UserOptionRow>, GoalsError> {
    diesel::sql_query(
        "SELECT u.id, COALESCE(NULLIF(u.username, ''), u.email) AS name \
           FROM users u \
          WHERE COALESCE(u.is_active, true) = true \
            AND (NOT EXISTS (SELECT 1 FROM user_organizations uo WHERE uo.user_id = u.id) \
                 OR EXISTS (SELECT 1 FROM user_organizations uo \
                            WHERE uo.user_id = u.id AND uo.org_id = $1)) \
          ORDER BY name, u.id LIMIT 200",
    )
    .bind::<SqlUuid, _>(org_id)
    .load::<UserOptionRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(super) fn verification_for_task(
    row: &TaskRow,
    tags: &[String],
    readings: &[CheckInRow],
) -> Value {
    let expected = parse_tag_value(tags, EXPECTED_PREFIX)
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite());
    let direction = parse_tag_value(tags, DIRECTION_PREFIX)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| value == "increase" || value == "decrease");
    let baseline = parse_tag_value(tags, BASELINE_PREFIX)
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite());
    let return_url = parse_tag_value(tags, RETURN_PREFIX).unwrap_or_default();
    // A malformed or legacy follow-up without a measurable expectation must
    // never be verified by a default threshold of zero.
    let (expected_value, direction_value) = match (expected, direction) {
        (Some(expected_value), Some(direction_value)) => (expected_value, direction_value),
        (expected_option, direction_option) => {
            return json!({
                "status": "unverifiable",
                "verified": false,
                "verified_at": null,
                "check_in_id": null,
                "observed_value": null,
                "source": null,
                "expected_value": expected_option,
                "baseline": baseline,
                "direction": direction_option,
                "return_link": return_url,
            });
        }
    };
    let parsed: Vec<FollowUpReading> = readings
        .iter()
        .map(|entry| FollowUpReading {
            id: entry.id,
            value: entry.value,
            source: entry.source.clone(),
            created_at: entry.created_at,
        })
        .collect();
    let verification = verify_impact(row.completed_at, expected_value, &direction_value, &parsed);
    json!({
        "status": verification.status,
        "verified": verification.verified,
        "verified_at": verification.verified_at,
        "check_in_id": verification.check_in_id,
        "observed_value": verification.observed_value,
        "source": verification.source,
        "expected_value": expected_value,
        "baseline": baseline.unwrap_or(expected_value),
        "direction": direction_value,
        "return_link": return_url,
    })
}

