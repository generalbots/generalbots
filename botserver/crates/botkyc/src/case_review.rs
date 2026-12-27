//! KYC case flagging and read-only timeline endpoints.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::cases::{case_http, clean, load_case_scope, parse_case_id};
use crate::commit::{http_error, KycUpdateError};
use crate::db;
use crate::decisions;
use crate::handlers::{audit_actor_from_request, resolve_branch};
use crate::lifecycle;
use crate::storage::ensure_schema_sync;
use crate::verification::{self, Verification, VerificationDocument};

const MAX_REASON: usize = 1000;

#[derive(Debug, Deserialize, Serialize)]
pub struct FlagVerification {
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineEvent {
    pub kind: String,
    pub at: DateTime<Utc>,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub from_status: Option<String>,
    #[serde(default)]
    pub to_status: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub document_type: Option<String>,
    #[serde(default)]
    pub document_number: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

/// `GET /api/kyc/verifications/:id` — one case with documents and decisions.
pub async fn get_verification(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Verification>, (StatusCode, String)> {
    let case_id = parse_case_id(&id).map_err(case_http)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    let case = verification::load_one(&mut conn, branch, case_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Verification {id} not found")))?;
    Ok(Json(case))
}

/// `POST /api/kyc/verifications/:id/flag` — records an explicit review flag
/// without deciding the case. A flag requires a reason and is idempotent for
/// the same open reason; approving/rejecting later clears it.
pub async fn flag_verification(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<FlagVerification>,
) -> Result<Json<Verification>, (StatusCode, String)> {
    let case_id = parse_case_id(&id).map_err(case_http)?;
    let reason = clean(Some(req.reason.as_str()), MAX_REASON).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "a flag requires a reason".to_string(),
        )
    })?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let actor = audit_actor_from_request(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    conn.transaction::<(), KycUpdateError, _>(|tx| {
        let scope = load_case_scope(tx, branch, case_id)?;
        if lifecycle::resolve_requested(&scope.status)
            .map(|state| state.is_terminal())
            .unwrap_or(false)
        {
            return Err(http_error(
                StatusCode::CONFLICT,
                format!("Verification {case_id} is closed"),
            ));
        }
        let seen = verification::load_one(tx, branch, case_id)?.ok_or_else(|| {
            http_error(
                StatusCode::NOT_FOUND,
                format!("Verification {case_id} not found"),
            )
        })?;
        if seen.flagged && seen.flag_reason.as_deref() == Some(reason.as_str()) {
            return Ok(());
        }
        decisions::insert(
            tx,
            branch,
            case_id,
            &actor,
            &scope.status,
            "flagged",
            Some(&reason),
            seen.risk_score,
        )?;
        diesel::sql_query(
            "UPDATE identity_kyc_workflows SET status = CASE \
                WHEN status IN ('pending','incomplete','liveness_required') \
                THEN 'under_review' ELSE status END, current_step = 'flagged' \
             WHERE id = $1 AND branch_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(case_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(tx)?;
        Ok(())
    })
    .map_err(case_http)?;
    let case = verification::load_one(&mut conn, branch, case_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Verification {id} not found")))?;
    Ok(Json(case))
}

/// `GET /api/kyc/verifications/:id/timeline` — created, document and decision
/// events of one branch-scoped case, oldest first.
pub async fn case_timeline(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Vec<TimelineEvent>>, (StatusCode, String)> {
    let case_id = parse_case_id(&id).map_err(case_http)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    let case = verification::load_one(&mut conn, branch, case_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Verification {id} not found")))?;
    let mut events = vec![TimelineEvent {
        kind: "created".to_string(),
        at: case.created_at,
        actor: None,
        from_status: None,
        to_status: None,
        reason: None,
        document_type: None,
        document_number: None,
        status: Some(case.status.clone()),
    }];
    for doc in &case.documents_detail {
        events.push(document_event(doc));
    }
    for entry in decisions::list(&mut conn, branch, case_id).map_err(db::map_diesel_err)? {
        events.push(TimelineEvent {
            kind: "decision".to_string(),
            at: entry.decided_at,
            actor: Some(entry.actor_name.unwrap_or(entry.actor)),
            from_status: Some(entry.from_status),
            to_status: Some(entry.to_status),
            reason: entry.reason,
            document_type: None,
            document_number: None,
            status: entry.risk_score.map(|score| score.to_string()),
        });
    }
    events.sort_by_key(|event| event.at);
    Ok(Json(events))
}

fn document_event(doc: &VerificationDocument) -> TimelineEvent {
    TimelineEvent {
        kind: "document".to_string(),
        at: doc.created_at,
        actor: None,
        from_status: None,
        to_status: None,
        reason: None,
        document_type: Some(doc.document_type.clone()),
        document_number: Some(doc.document_number.clone()),
        status: Some(doc.status.clone()),
    }
}
