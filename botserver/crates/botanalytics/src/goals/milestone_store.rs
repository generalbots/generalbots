//! #4270 — branch-scoped persistence for milestone links and gate events.
//!
//! Reads and writes are explicit `(org_id, branch_id)` queries. The project
//! snapshot is read from committed `project_snapshots` JSON, never from a
//! process cache, so an accepted gate records the actually committed revision.

use super::milestone_model::{self as model, OrgProjectSnapshot};
use super::metric_source::SourceKind;
pub(crate) use super::milestone_store_types::*;
pub(crate) use super::milestone_tracking_store::*;
use super::*;
use diesel::sql_types::{Array, BigInt, Bool, Jsonb, Nullable, Text, Uuid as SqlUuid};

#[derive(QueryableByName)]
struct PayloadRow {
    #[diesel(sql_type = Jsonb)]
    payload: serde_json::Value,
}

#[derive(QueryableByName)]
struct BoolRow {
    #[diesel(sql_type = Bool)]
    value: bool,
}

pub(crate) fn load_org_snapshots(
    conn: &mut PgConnection,
    org_ids: Option<&[Uuid]>,
) -> Result<Vec<OrgProjectSnapshot>, GoalsError> {
    let rows = match org_ids {
        Some(ids) if !ids.is_empty() => diesel::sql_query(
            "SELECT payload FROM project_snapshots WHERE org_id = ANY($1)",
        )
        .bind::<Array<SqlUuid>, _>(ids.to_vec())
        .load::<PayloadRow>(conn),
        _ => diesel::sql_query("SELECT payload FROM project_snapshots").load::<PayloadRow>(conn),
    }
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .filter_map(|row| model::parse_org_snapshot(&row.payload))
        .collect())
}

pub(crate) fn load_kr_scope(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Option<KrScope>, GoalsError> {
    diesel::sql_query(
        "SELECT k.id AS key_result_id, k.objective_id, k.owner_id AS key_result_owner, \
                o.owner_id AS objective_owner, k.bot_id, \
                k.start_value::double precision AS start_value, \
                k.current_value::double precision AS current_value, \
                k.target_value::double precision AS target_value, \
                k.weight::double precision AS weight, k.scoring_type \
           FROM okr_key_results k \
           JOIN okr_objectives o ON o.id = k.objective_id \
          WHERE k.id = $1 AND k.org_id = $2 AND k.branch_id = $3",
    )
    .bind::<SqlUuid, _>(key_result_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<KrScope>(conn)
    .optional()
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_links_for_kr(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    project_id: Option<Uuid>,
) -> Result<Vec<MilestoneLinkRecord>, GoalsError> {
    let sql = format!(
        "SELECT {LINK_COLUMNS} FROM goal_milestone_links \
          WHERE org_id = $1 AND branch_id = $2 AND key_result_id = $3 AND active = TRUE \
            AND ($4::uuid IS NULL OR project_id = $4) \
          ORDER BY created_at ASC, id ASC"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(key_result_id)
        .bind::<Nullable<SqlUuid>, _>(project_id)
        .load::<MilestoneLinkRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_link(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    link_id: Uuid,
) -> Result<Option<MilestoneLinkRecord>, GoalsError> {
    let sql = format!(
        "SELECT {LINK_COLUMNS} FROM goal_milestone_links \
          WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND active = TRUE"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(link_id)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<MilestoneLinkRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_events_for_links(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    link_ids: &[Uuid],
) -> Result<Vec<MilestoneEventRecord>, GoalsError> {
    if link_ids.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM goal_milestone_events \
          WHERE org_id = $1 AND branch_id = $2 AND link_id = ANY($3) \
          ORDER BY created_at DESC, id DESC"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Array<SqlUuid>, _>(link_ids.to_vec())
        .load::<MilestoneEventRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn upsert_link(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    key_result_id: Uuid,
    project_id: Uuid,
    milestone_id: Uuid,
    milestone_source_uid: Option<i64>,
    mode: MeasurementMode,
    acceptance_criteria: Option<&str>,
    approver_id: Option<Uuid>,
    created_by: Uuid,
) -> Result<MilestoneLinkRecord, GoalsError> {
    let sql = format!(
        "INSERT INTO goal_milestone_links \
            (org_id, branch_id, bot_id, key_result_id, project_id, milestone_id, \
             milestone_source_uid, measurement_mode, acceptance_criteria, approver_id, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         ON CONFLICT (org_id, branch_id, key_result_id, project_id, milestone_id) DO UPDATE SET \
            milestone_source_uid = COALESCE(EXCLUDED.milestone_source_uid, goal_milestone_links.milestone_source_uid), \
            measurement_mode = EXCLUDED.measurement_mode, \
            acceptance_criteria = COALESCE(EXCLUDED.acceptance_criteria, goal_milestone_links.acceptance_criteria), \
            approver_id = COALESCE(EXCLUDED.approver_id, goal_milestone_links.approver_id), \
            active = TRUE, updated_at = NOW() \
         RETURNING {LINK_COLUMNS}"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<SqlUuid, _>(key_result_id)
        .bind::<SqlUuid, _>(project_id)
        .bind::<SqlUuid, _>(milestone_id)
        .bind::<Nullable<BigInt>, _>(milestone_source_uid)
        .bind::<Text, _>(mode.as_str())
        .bind::<Nullable<Text>, _>(acceptance_criteria)
        .bind::<Nullable<SqlUuid>, _>(approver_id)
        .bind::<SqlUuid, _>(created_by)
        .get_result::<MilestoneLinkRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn set_measurement_mode_for_kr(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    mode: MeasurementMode,
    acceptance_criteria: Option<&str>,
    approver_id: Option<Uuid>,
) -> Result<usize, GoalsError> {
    diesel::sql_query(
        "UPDATE goal_milestone_links SET measurement_mode = $4, \
                acceptance_criteria = COALESCE($5, acceptance_criteria), \
                approver_id = COALESCE($6, approver_id), updated_at = NOW() \
          WHERE org_id = $1 AND branch_id = $2 AND key_result_id = $3 AND active = TRUE",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(key_result_id)
    .bind::<Text, _>(mode.as_str())
    .bind::<Nullable<Text>, _>(acceptance_criteria)
    .bind::<Nullable<SqlUuid>, _>(approver_id)
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn soft_delete_link(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    link_id: Uuid,
) -> Result<usize, GoalsError> {
    diesel::sql_query(
        "UPDATE goal_milestone_links SET active = FALSE, updated_at = NOW() \
          WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND key_result_id = $4 AND active = TRUE",
    )
    .bind::<SqlUuid, _>(link_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(key_result_id)
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn find_event_by_id(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    event_id: Uuid,
) -> Result<Option<MilestoneEventRecord>, GoalsError> {
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM goal_milestone_events \
          WHERE id = $1 AND org_id = $2 AND branch_id = $3"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(event_id)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<MilestoneEventRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn find_event_by_idempotency(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    link_id: Uuid,
    key: &str,
) -> Result<Option<MilestoneEventRecord>, GoalsError> {
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM goal_milestone_events \
          WHERE org_id = $1 AND branch_id = $2 AND link_id = $3 AND idempotency_key = $4 \
          LIMIT 1"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(link_id)
        .bind::<Text, _>(key)
        .get_result::<MilestoneEventRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) struct NewMilestoneEvent<'a> {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub link_id: Uuid,
    pub key_result_id: Uuid,
    pub project_id: Uuid,
    pub milestone_id: Uuid,
    pub event_type: GateEventType,
    pub project_revision: u64,
    pub evidence_ref: Option<&'a str>,
    pub note: Option<&'a str>,
    pub actor_id: Uuid,
    pub idempotency_key: Option<&'a str>,
}

pub(crate) fn insert_event(
    conn: &mut PgConnection,
    event: &NewMilestoneEvent<'_>,
) -> Result<MilestoneEventRecord, GoalsError> {
    let revision = i64::try_from(event.project_revision).unwrap_or(i64::MAX);
    let sql = format!(
        "INSERT INTO goal_milestone_events \
            (id, org_id, branch_id, bot_id, link_id, key_result_id, project_id, milestone_id, \
             event_type, project_revision, evidence_ref, note, actor_id, idempotency_key) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
         RETURNING {EVENT_COLUMNS}"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(event.id)
        .bind::<SqlUuid, _>(event.org_id)
        .bind::<SqlUuid, _>(event.branch_id)
        .bind::<SqlUuid, _>(event.bot_id)
        .bind::<SqlUuid, _>(event.link_id)
        .bind::<SqlUuid, _>(event.key_result_id)
        .bind::<SqlUuid, _>(event.project_id)
        .bind::<SqlUuid, _>(event.milestone_id)
        .bind::<Text, _>(event.event_type.as_str())
        .bind::<BigInt, _>(revision)
        .bind::<Nullable<Text>, _>(event.evidence_ref)
        .bind::<Nullable<Text>, _>(event.note)
        .bind::<SqlUuid, _>(event.actor_id)
        .bind::<Nullable<Text>, _>(event.idempotency_key)
        .get_result::<MilestoneEventRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_metric_source_kind(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Option<String>, GoalsError> {
    let source = super::metric_source_store::load_metric_source(
        conn,
        org_id,
        branch_id,
        key_result_id,
    )?;
    Ok(source.map(|source| match source.kind {
        SourceKind::Manual => "manual",
        SourceKind::Sql => "sql",
        SourceKind::Sheet => "sheet",
        SourceKind::ApiCommand => "api_command",
    }
    .to_string()))
}

pub(crate) fn has_active_autotask_run(
    conn: &mut PgConnection,
    key_result_id: Uuid,
) -> Result<bool, GoalsError> {
    diesel::sql_query(
        "SELECT EXISTS ( \
            SELECT 1 FROM goal_runs \
             WHERE key_result_id = $1 AND status IN ('running', 'paused', 'failed') \
         ) AS value",
    )
    .bind::<SqlUuid, _>(key_result_id)
    .get_result::<BoolRow>(conn)
    .map(|row| row.value)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_links_with_context(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    project_id: Option<Uuid>,
) -> Result<Vec<LinkContextRow>, GoalsError> {
    diesel::sql_query(
        "SELECT l.id AS link_id, l.key_result_id, l.project_id, l.milestone_id, \
                l.milestone_source_uid, l.measurement_mode, l.acceptance_criteria, \
                l.approver_id, o.id AS objective_id, o.title AS objective_title, \
                o.period AS objective_period, o.visibility, o.owner_id AS objective_owner, \
                o.department_id, o.team_id, k.title AS key_result_title, \
                k.owner_id AS key_result_owner, \
                COALESCE(NULLIF(u.username, ''), u.email) AS owner_name \
           FROM goal_milestone_links l \
           JOIN okr_key_results k ON k.id = l.key_result_id \
           JOIN okr_objectives o ON o.id = k.objective_id \
           LEFT JOIN users u ON u.id = k.owner_id \
          WHERE l.org_id = $1 AND l.branch_id = $2 AND l.active = TRUE \
            AND o.archived_at IS NULL \
            AND ($3::uuid IS NULL OR l.project_id = $3) \
          ORDER BY l.created_at ASC, l.id ASC LIMIT 500",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Nullable<SqlUuid>, _>(project_id)
    .load::<LinkContextRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}
