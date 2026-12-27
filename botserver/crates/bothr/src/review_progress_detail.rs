//! #4109 — one person-specific review, derived from the current roster row and
//! the canonical stage. Private drafts are returned only to their author; HR
//! sees the shared version, never the private text.

use axum::extract::{Json, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, NaiveDate, Utc};
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::review_progress::{
    cycle_from_query, ensure_review_schema, next_actor, normalize_stage, not_found, resolve_cycle,
    CycleQuery,
};

#[derive(diesel::QueryableByName)]
pub(crate) struct DetailRow {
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
    #[diesel(sql_type = diesel::sql_types::Text)]
    stage: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    self_draft: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    self_shared: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    self_shared_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    feedback_draft: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    feedback_shared: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    feedback_shared_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    acknowledged_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    agreement: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    revision_requested_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    version: i64,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    self_rating: Option<i32>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    manager_rating: Option<i32>,
}

#[derive(diesel::QueryableByName)]
struct EvidenceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    kind: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    body: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    visibility: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    occurred_at: NaiveDate,
}

#[derive(diesel::QueryableByName)]
struct FollowUpRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    owner_email: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    due_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

pub(crate) fn load_detail(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    cycle: Uuid,
    employee: Uuid,
    actor: &str,
) -> Result<serde_json::Value, (StatusCode, String)> {
    let row: DetailRow = diesel::sql_query(
        "SELECT e.id AS employee_id, e.name AS employee_name, e.email AS employee_email,
                p.id AS participant_id, p.reviewer_id,
                r.name AS reviewer_name, r.email AS reviewer_email,
                COALESCE(p.stage, 'self_assessment') AS stage,
                COALESCE(p.self_draft, '') AS self_draft,
                COALESCE(p.self_shared, '') AS self_shared,
                p.self_shared_at,
                COALESCE(p.feedback_draft, '') AS feedback_draft,
                COALESCE(p.feedback_shared, '') AS feedback_shared,
                p.feedback_shared_at, p.acknowledged_at,
                COALESCE(p.agreement, 'none') AS agreement,
                p.revision_requested_at, COALESCE(p.version, 0) AS version,
                p.self_rating, p.manager_rating
         FROM hr_employees e
         LEFT JOIN hr_review_participants p
                ON p.branch_id = e.branch_id AND p.cycle_id = $2 AND p.employee_id = e.id
         LEFT JOIN hr_employees r ON r.id = p.reviewer_id AND r.branch_id = p.branch_id
         WHERE e.id = $3 AND e.branch_id = $1 AND e.status IN ('active', 'on_leave')
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(cycle)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .get_result(conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .ok_or_else(|| not_found("Employee not found in this branch."))?;
    let stage = normalize_stage(Some(row.stage.as_str()));
    let is_employee = !actor.is_empty() && row.employee_email.eq_ignore_ascii_case(actor);
    let is_reviewer = !actor.is_empty()
        && row
            .reviewer_email
            .as_deref()
            .is_some_and(|email| email.eq_ignore_ascii_case(actor));
    let role = if is_employee {
        "employee"
    } else if is_reviewer {
        "reviewer"
    } else {
        "hr"
    };
    let is_hr_admin = !actor.is_empty() && !is_employee && !is_reviewer;
    let evidence: Vec<EvidenceRow> = diesel::sql_query(
        "SELECT id, kind, body, visibility, occurred_at FROM hr_review_evidence
         WHERE branch_id = $1 AND cycle_id = $2 AND employee_id = $3
         ORDER BY occurred_at DESC, created_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(cycle)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .load(conn)
    .map_err(db::map_diesel_err)?;
    let evidence_json: Vec<serde_json::Value> = evidence
        .into_iter()
        .filter(|item| item.visibility == "shared" || role == "reviewer")
        .map(|item| {
            serde_json::json!({
                "id": item.id, "kind": item.kind, "body": item.body,
                "visibility": item.visibility, "occurred_at": item.occurred_at.to_string(),
            })
        })
        .collect();
    let followups: Vec<FollowUpRow> = diesel::sql_query(
        "SELECT id, title, owner_email, due_date, status FROM hr_review_followups
         WHERE branch_id = $1 AND cycle_id = $2 AND employee_id = $3
         ORDER BY due_date ASC, created_at ASC LIMIT 200",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(cycle)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .load(conn)
    .map_err(db::map_diesel_err)?;
    let followups_json: Vec<serde_json::Value> = followups
        .into_iter()
        .map(|item| {
            serde_json::json!({
                "id": item.id, "title": item.title, "owner_email": item.owner_email,
                "due_date": item.due_date.to_string(), "status": item.status,
            })
        })
        .collect();
    Ok(serde_json::json!({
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
        "version": row.version,
        "agreement": row.agreement,
        "acknowledged_at": row.acknowledged_at,
        "revision_requested_at": row.revision_requested_at,
        "self_shared_at": row.self_shared_at,
        "feedback_shared_at": row.feedback_shared_at,
        "self_rating": row.self_rating,
        "manager_rating": row.manager_rating,
        "private": {
            "self_draft": if is_employee { row.self_draft } else { String::new() },
            "feedback_draft": if is_reviewer { row.feedback_draft } else { String::new() },
            "visibility": "owner_and_reviewer",
        },
        "shared": {
            "self": row.self_shared,
            "feedback": row.feedback_shared,
        },
        "evidence": evidence_json,
        "followups": followups_json,
        "viewer": {
            "email": actor,
            "role": role,
            "can_edit_self": is_employee,
            "can_edit_feedback": is_reviewer,
            "can_acknowledge": is_employee && stage == "completed",
            "can_finalize": is_reviewer || is_hr_admin,
            "can_manage_review": is_hr_admin,
            "can_assign_reviewer": is_reviewer || role == "hr",
            "can_add_followup": is_employee || is_reviewer || is_hr_admin,
        },
    }))
}

/// `GET /api/hr/reviews/:employee_id` — one person-specific review.
pub async fn get_review(
    headers: HeaderMap,
    Path(employee_id): Path<Uuid>,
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
    let cycle = resolve_cycle(&mut conn, branch, cycle_from_query(&query)?)?
        .ok_or_else(|| not_found("No active review cycle."))?;
    let actor = botcore::shared::tenant::email_from_request(&headers).unwrap_or_default();
    let detail = load_detail(&mut conn, branch, cycle.id, employee_id, &actor)?;
    Ok(Json(serde_json::json!({ "item": detail })))
}
