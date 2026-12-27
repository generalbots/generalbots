//! #4747 — candidate stage progression for stored vacancy applications.
//!
//! Applications enter as `received` (shown as Applied) and move forward through
//! screening, interview and hired, or leave the pipeline as rejected. Counts are
//! derived from these rows so the pipeline overview always matches the records.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use diesel::{OptionalExtension, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::storage::ensure_schema_sync;

pub(crate) const STAGE_RECEIVED: &str = "received";
pub(crate) const STAGE_SCREENING: &str = "screening";
pub(crate) const STAGE_INTERVIEW: &str = "interview";
pub(crate) const STAGE_HIRED: &str = "hired";
pub(crate) const STAGE_REJECTED: &str = "rejected";

pub(crate) fn normalize_stage(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "received" | "applied" => Some(STAGE_RECEIVED),
        "screening" => Some(STAGE_SCREENING),
        "interview" => Some(STAGE_INTERVIEW),
        "hired" => Some(STAGE_HIRED),
        "rejected" | "declined" => Some(STAGE_REJECTED),
        _ => None,
    }
}

fn rank(stage: &str) -> Option<u8> {
    match stage {
        STAGE_RECEIVED => Some(0),
        STAGE_SCREENING => Some(1),
        STAGE_INTERVIEW => Some(2),
        STAGE_HIRED => Some(3),
        _ => None,
    }
}

/// Forward movement through the pipeline, rejection from any active stage and
/// reopening a rejected application back into screening.
pub(crate) fn can_move(from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    if to == STAGE_REJECTED {
        return from != STAGE_HIRED && from != STAGE_REJECTED;
    }
    if from == STAGE_REJECTED {
        return matches!(to, STAGE_RECEIVED | STAGE_SCREENING);
    }
    if from == STAGE_HIRED {
        return false;
    }
    match (rank(from), rank(to)) {
        (Some(current), Some(next)) => next > current,
        _ => false,
    }
}

pub(crate) fn next_stage(stage: &str) -> Option<&'static str> {
    match stage {
        STAGE_RECEIVED => Some(STAGE_SCREENING),
        STAGE_SCREENING => Some(STAGE_INTERVIEW),
        STAGE_INTERVIEW => Some(STAGE_HIRED),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PipelineCounts {
    pub total: i64,
    pub applied: i64,
    pub screening: i64,
    pub interview: i64,
    pub hired: i64,
    pub rejected: i64,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    total: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    applied: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    screening: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    interview: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    hired: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    rejected: i64,
}

pub(crate) fn pipeline_counts(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<PipelineCounts, (StatusCode, String)> {
    let row = diesel::sql_query(
        "SELECT COUNT(*) AS total,
                COUNT(*) FILTER (WHERE lower(status) IN ('received', 'applied')) AS applied,
                COUNT(*) FILTER (WHERE lower(status) = 'screening') AS screening,
                COUNT(*) FILTER (WHERE lower(status) = 'interview') AS interview,
                COUNT(*) FILTER (WHERE lower(status) = 'hired') AS hired,
                COUNT(*) FILTER (WHERE lower(status) IN ('rejected', 'declined')) AS rejected
         FROM hr_job_applications WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<CountRow>(conn)
    .map_err(db::map_diesel_err)?;
    Ok(PipelineCounts {
        total: row.total,
        applied: row.applied,
        screening: row.screening,
        interview: row.interview,
        hired: row.hired,
        rejected: row.rejected,
    })
}

#[derive(diesel::QueryableByName)]
struct StatusRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

pub async fn update_application_stage(
    headers: HeaderMap,
    Path((vacancy_id, application_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let raw = body
        .get("stage")
        .or_else(|| body.get("status"))
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let target = normalize_stage(raw).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Stage must be received, screening, interview, hired or rejected.".to_string(),
        )
    })?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let current = diesel::sql_query(
        "SELECT status FROM hr_job_applications
         WHERE id = $1 AND vacancy_id = $2 AND branch_id = $3 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(application_id)
    .bind::<diesel::sql_types::Uuid, _>(vacancy_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<StatusRow>(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .ok_or_else(|| (StatusCode::NOT_FOUND, "Application not found.".to_string()))?;
    let from = normalize_stage(&current.status).unwrap_or(STAGE_RECEIVED);
    if !can_move(from, target) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "This application cannot move to that stage.".to_string(),
        ));
    }
    let status: String = diesel::sql_query(
        "UPDATE hr_job_applications
         SET status = $1, updated_at = NOW()
         WHERE id = $2 AND vacancy_id = $3 AND branch_id = $4
         RETURNING status",
    )
    .bind::<diesel::sql_types::Text, _>(target)
    .bind::<diesel::sql_types::Uuid, _>(application_id)
    .bind::<diesel::sql_types::Uuid, _>(vacancy_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<StatusRow>(&mut conn)
    .map_err(db::map_diesel_err)?
    .status;
    let counts = pipeline_counts(&mut conn, branch)?;
    Ok(Json(json!({
        "item": {
            "id": application_id,
            "vacancy_id": vacancy_id,
            "status": status,
            "next_stage": next_stage(&status),
        },
        "pipeline": {
            "applied": counts.applied,
            "screening": counts.screening,
            "interview": counts.interview,
            "hired": counts.hired,
            "rejected": counts.rejected,
        },
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_accept_aliases_and_refuse_unknown_values() {
        assert_eq!(normalize_stage(" Applied "), Some(STAGE_RECEIVED));
        assert_eq!(normalize_stage("SCREENING"), Some(STAGE_SCREENING));
        assert_eq!(normalize_stage("interview"), Some(STAGE_INTERVIEW));
        assert_eq!(normalize_stage("hired"), Some(STAGE_HIRED));
        assert_eq!(normalize_stage("rejected"), Some(STAGE_REJECTED));
        assert_eq!(normalize_stage("offer"), None);
        assert_eq!(normalize_stage(""), None);
    }

    #[test]
    fn progression_is_forward_or_rejected() {
        assert!(can_move(STAGE_RECEIVED, STAGE_SCREENING));
        assert!(can_move(STAGE_RECEIVED, STAGE_INTERVIEW));
        assert!(can_move(STAGE_SCREENING, STAGE_HIRED));
        assert!(can_move(STAGE_INTERVIEW, STAGE_HIRED));
        assert!(can_move(STAGE_INTERVIEW, STAGE_REJECTED));
        assert!(can_move(STAGE_REJECTED, STAGE_SCREENING));
        assert!(can_move(STAGE_SCREENING, STAGE_SCREENING));
        assert!(!can_move(STAGE_SCREENING, STAGE_RECEIVED));
        assert!(!can_move(STAGE_HIRED, STAGE_REJECTED));
        assert!(!can_move(STAGE_HIRED, STAGE_INTERVIEW));
        assert_eq!(next_stage(STAGE_RECEIVED), Some(STAGE_SCREENING));
        assert_eq!(next_stage(STAGE_SCREENING), Some(STAGE_INTERVIEW));
        assert_eq!(next_stage(STAGE_INTERVIEW), Some(STAGE_HIRED));
        assert_eq!(next_stage(STAGE_HIRED), None);
    }
}
