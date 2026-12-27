//! #4109 — participant review progression.
//!
//! A cycle card only shows aggregate counts. Behind it each employee has one
//! review record per cycle: a private draft, the version they shared, the
//! reviewer's feedback and the follow-ups both agreed on. Counters are derived
//! from this roster and its canonical stage, so finalizing a review moves the
//! numerator once. Acknowledging receipt lives in its own column and never
//! writes the agreement column.

use axum::extract::{Json, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, NaiveDate, Utc};
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;

pub(crate) const STAGES: [&str; 4] =
    ["self_assessment", "manager_review", "revision_requested", "completed"];

#[derive(serde::Deserialize, Default)]
pub struct CycleQuery {
    cycle_id: Option<String>,
}

pub(crate) fn bad(message: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.to_string())
}

pub(crate) fn stale() -> (StatusCode, String) {
    (
        StatusCode::CONFLICT,
        "This review changed elsewhere; reload before saving again.".to_string(),
    )
}

pub(crate) fn forbidden(message: &str) -> (StatusCode, String) {
    (StatusCode::FORBIDDEN, message.to_string())
}

pub(crate) fn not_found(message: &str) -> (StatusCode, String) {
    (StatusCode::NOT_FOUND, message.to_string())
}

pub(crate) fn normalize_stage(raw: Option<&str>) -> &'static str {
    let value = raw.unwrap_or("").trim().to_ascii_lowercase().replace('-', "_");
    STAGES
        .iter()
        .copied()
        .find(|stage| *stage == value)
        .unwrap_or("self_assessment")
}

pub(crate) fn next_actor(stage: &str) -> Option<&'static str> {
    match stage {
        "manager_review" => Some("reviewer"),
        "completed" => None,
        _ => Some("employee"),
    }
}

pub(crate) fn cycle_from_query(query: &CycleQuery) -> Result<Option<Uuid>, (StatusCode, String)> {
    match query.cycle_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        None => Ok(None),
        Some(raw) => Uuid::parse_str(raw)
            .map(Some)
            .map_err(|_| bad("Invalid cycle id.")),
    }
}

pub(crate) fn ensure_review_schema() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {error}"),
        )
    })?;
    ensure_review_schema_on(&mut conn)
}

pub(crate) fn ensure_review_schema_on(
    conn: &mut diesel::PgConnection,
) -> Result<(), (StatusCode, String)> {
    crate::storage::ensure_schema_on(conn)?;
    for sql in [
        "CREATE TABLE IF NOT EXISTS hr_review_participants (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            cycle_id UUID NOT NULL,
            employee_id UUID NOT NULL,
            reviewer_id UUID,
            stage VARCHAR(30) NOT NULL DEFAULT 'self_assessment',
            self_draft TEXT NOT NULL DEFAULT '',
            self_shared TEXT NOT NULL DEFAULT '',
            self_shared_at TIMESTAMPTZ,
            feedback_draft TEXT NOT NULL DEFAULT '',
            feedback_shared TEXT NOT NULL DEFAULT '',
            feedback_shared_at TIMESTAMPTZ,
            acknowledged_at TIMESTAMPTZ,
            agreement VARCHAR(20) NOT NULL DEFAULT 'none',
            revision_requested_at TIMESTAMPTZ,
            version BIGINT NOT NULL DEFAULT 1,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            UNIQUE (branch_id, cycle_id, employee_id))",
        "CREATE TABLE IF NOT EXISTS hr_review_followups (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            cycle_id UUID NOT NULL,
            employee_id UUID NOT NULL,
            title TEXT NOT NULL,
            owner_email TEXT NOT NULL DEFAULT '',
            due_date DATE NOT NULL,
            status VARCHAR(20) NOT NULL DEFAULT 'open',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            UNIQUE (branch_id, cycle_id, employee_id, title))",
        "CREATE TABLE IF NOT EXISTS hr_review_evidence (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            cycle_id UUID NOT NULL,
            employee_id UUID NOT NULL,
            kind VARCHAR(30) NOT NULL DEFAULT 'note',
            body TEXT NOT NULL DEFAULT '',
            visibility VARCHAR(10) NOT NULL DEFAULT 'shared',
            occurred_at DATE NOT NULL,
            actor_email TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW())",
        "CREATE INDEX IF NOT EXISTS hr_review_participants_cycle
            ON hr_review_participants (branch_id, cycle_id)",
        "CREATE INDEX IF NOT EXISTS hr_review_followups_cycle
            ON hr_review_followups (branch_id, cycle_id, employee_id)",
        // #4747 — review ratings live beside the shared text.
        "ALTER TABLE hr_review_participants ADD COLUMN IF NOT EXISTS self_rating INTEGER
            CHECK (self_rating BETWEEN 1 AND 5)",
        "ALTER TABLE hr_review_participants ADD COLUMN IF NOT EXISTS manager_rating INTEGER
            CHECK (manager_rating BETWEEN 1 AND 5)",
    ] {
        diesel::sql_query(sql)
            .execute(conn)
            .map_err(db::map_diesel_err)?;
    }
    Ok(())
}

#[derive(diesel::QueryableByName)]
pub(crate) struct CycleRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) name: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    pub(crate) start_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Date)]
    pub(crate) end_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) status: String,
}

pub(crate) fn resolve_cycle(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    wanted: Option<Uuid>,
) -> Result<Option<CycleRow>, (StatusCode, String)> {
    if let Some(cycle) = wanted {
        return diesel::sql_query(
            "SELECT id, name, start_date, end_date, status FROM hr_review_cycles
             WHERE branch_id = $1 AND id = $2 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(cycle)
        .get_result::<CycleRow>(conn)
        .optional()
        .map_err(db::map_diesel_err);
    }
    diesel::sql_query(
        "SELECT id, name, start_date, end_date, status FROM hr_review_cycles
         WHERE branch_id = $1 AND status = 'active'
           AND CURRENT_DATE BETWEEN start_date AND end_date
         ORDER BY start_date DESC, updated_at DESC NULLS LAST, id LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<CycleRow>(conn)
    .optional()
    .map_err(db::map_diesel_err)
}

fn cycle_json(cycle: &CycleRow) -> serde_json::Value {
    serde_json::json!({
        "id": &cycle.id,
        "name": &cycle.name,
        "start_date": cycle.start_date.to_string(),
        "end_date": cycle.end_date.to_string(),
        "status": &cycle.status,
    })
}

#[derive(diesel::QueryableByName)]
struct RosterRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    employee_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    employee_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    employee_email: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    participant_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    reviewer_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    reviewer_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    reviewer_email: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    stage: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    acknowledged_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    agreement: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    version: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    self_shared_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    feedback_shared_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    open_followups: i64,
}

fn roster_json(row: RosterRow, cycle: Uuid) -> serde_json::Value {
    let stage = normalize_stage(row.stage.as_deref());
    serde_json::json!({
        "id": row.participant_id,
        "cycle_id": cycle,
        "employee_id": row.employee_id,
        "employee_name": row.employee_name,
        "employee_email": row.employee_email,
        "reviewer_id": row.reviewer_id,
        "reviewer_name": row.reviewer_name,
        "reviewer_email": row.reviewer_email,
        "stage": stage,
        "next_actor": next_actor(stage),
        "acknowledged_at": row.acknowledged_at,
        "agreement": row.agreement.unwrap_or_else(|| "none".to_string()),
        "version": row.version.unwrap_or(0),
        "self_shared_at": row.self_shared_at,
        "feedback_shared_at": row.feedback_shared_at,
        "open_followups": row.open_followups,
    })
}

/// `GET /api/hr/reviews` — the roster grouped by canonical stage.
pub async fn list_review_roster(
    headers: HeaderMap,
    Query(query): Query<CycleQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_review_schema()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {error}"),
        )
    })?;
    let wanted = cycle_from_query(&query)?;
    let cycle = resolve_cycle(&mut conn, branch, wanted)?;
    let actor = botcore::shared::tenant::email_from_request(&headers).unwrap_or_default();
    let Some(cycle) = cycle else {
        return Ok(Json(serde_json::json!({
            "cycle": serde_json::Value::Null,
            "viewer": { "email": actor },
            "stages": [],
            "items": [],
        })));
    };
    let rows: Vec<RosterRow> = diesel::sql_query(
        "SELECT e.id AS employee_id, e.name AS employee_name, e.email AS employee_email,
                p.id AS participant_id, p.reviewer_id,
                r.name AS reviewer_name, r.email AS reviewer_email,
                p.stage, p.acknowledged_at, p.agreement, p.version,
                p.self_shared_at, p.feedback_shared_at,
                (SELECT count(*) FROM hr_review_followups f
                  WHERE f.branch_id = e.branch_id AND f.cycle_id = $2
                    AND f.employee_id = e.id AND f.status = 'open') AS open_followups
         FROM hr_employees e
         LEFT JOIN hr_review_participants p
                ON p.branch_id = e.branch_id AND p.cycle_id = $2 AND p.employee_id = e.id
         LEFT JOIN hr_employees r ON r.id = p.reviewer_id AND r.branch_id = p.branch_id
         WHERE e.branch_id = $1 AND e.status IN ('active', 'on_leave')
         ORDER BY e.name ASC, e.email ASC, e.id ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| roster_json(row, cycle.id))
        .collect();
    let stages: Vec<serde_json::Value> = STAGES
        .iter()
        .map(|stage| {
            let count = items
                .iter()
                .filter(|item| item.get("stage").and_then(|value| value.as_str()) == Some(*stage))
                .count();
            serde_json::json!({ "stage": stage, "count": count })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "cycle": cycle_json(&cycle),
        "viewer": { "email": actor },
        "stages": stages,
        "items": items,
    })))
}

#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn stages_normalize_and_fall_back() {
        assert_eq!(normalize_stage(Some("manager-review")), "manager_review");
        assert_eq!(normalize_stage(Some(" Completed ")), "completed");
        assert_eq!(normalize_stage(Some("nonsense")), "self_assessment");
        assert_eq!(normalize_stage(None), "self_assessment");
    }

    #[test]
    fn the_next_actor_follows_the_stage() {
        assert_eq!(next_actor("self_assessment"), Some("employee"));
        assert_eq!(next_actor("revision_requested"), Some("employee"));
        assert_eq!(next_actor("manager_review"), Some("reviewer"));
        assert_eq!(next_actor("completed"), None);
    }

    #[test]
    fn only_known_stages_are_canonical() {
        assert!(STAGES.contains(&"completed"));
        assert!(!STAGES.contains(&"acknowledged"));
    }
}
