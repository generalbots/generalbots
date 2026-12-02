//! KYC case endpoints: list the tenant's cases and record a decision on one.
//!
//! A terminal status (approved / rejected / expired) is a compliance decision,
//! so it needs an explicit confirmation and is appended to the decision trail
//! (`identity_kyc_decisions`) and to the linked contact's CRM timeline (#3080).

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use botbiometry::kyc::KycState;

use crate::actor;
use crate::approval;
use crate::db;
use crate::decisions;
use crate::lifecycle;
use crate::storage::ensure_schema_sync;
use crate::timeline;
use crate::verification::{self, Verification};

/// Cases returned by the list endpoint.
const LIST_LIMIT: i64 = 500;

/// Tenant branch of the caller.
///
/// #2066 — this used to fall back to `Uuid::nil()`, so a request that carried no
/// valid claims wrote into the global branch instead of being refused. A KYC
/// write must never be globalized by accident.
pub(crate) fn resolve_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    botcore::shared::tenant::branch_from_claims(headers).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            "missing tenant claims: sign in again".to_string(),
        )
    })
}

/// Maps the verified JWT subject to the KYC audit actor (#2873).
///
/// The request body is deliberately NOT an input: a caller must not be able to
/// attribute a compliance decision to a reviewer who never acted. An absent or
/// blank claim degrades to `system`, never to a client-supplied value.
fn audit_actor_from_claim(claim: Option<String>) -> String {
    claim
        .map(|subject| subject.trim().to_string())
        .filter(|subject| !subject.is_empty())
        .unwrap_or_else(|| "system".to_string())
}

/// Builds the append-only audit event for a KYC state transition. Both the
/// actor and the timestamp come from the server, never from the client body.
fn build_state_change_audit(
    actor: &str,
    branch: Uuid,
    case_id: Uuid,
    from: &str,
    to: &str,
    at: chrono::DateTime<Utc>,
) -> botbiometry::audit::BiometricAuditEvent {
    botbiometry::audit::BiometricAuditEvent {
        id: Uuid::new_v4(),
        tenant_id: branch.to_string(),
        actor_id: actor.to_string(),
        action: botbiometry::audit::AuditAction::KycStateChanged,
        payload_json: format!(
            "{{\"verification_id\":\"{case_id}\",\"from\":\"{from}\",\"to\":\"{to}\"}}"
        ),
        at,
    }
}

/// KYC state-change request wire type (#2873).
///
/// `reviewed_by` was removed on purpose: the audit actor is the verified JWT
/// subject, never a caller-supplied field echoed back in the response.
/// #3080 — `confirmed` makes a terminal decision explicit, and `reason` is
/// mandatory to reject.
#[derive(Debug, Deserialize, Serialize)]
pub struct UpdateVerification {
    // The verb routes (`/verify`, `/reject`) carry the status in the path and
    // send only `{confirmed, reason}`; a required field here made that body
    // fail deserialisation, and `Option<Json<_>>` silently fell back to
    // `confirmed: false` — so a confirmed decision still answered 428.
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub documents: Option<Vec<String>>,
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Validates a requested transition as a decision.
///
/// `Err` is the HTTP answer the caller gets; `Ok` is the reason to persist.
fn validate_decision(
    case_id: Uuid,
    state: KycState,
    req: &UpdateVerification,
) -> Result<Option<String>, (StatusCode, String)> {
    if state.is_terminal() && !req.confirmed {
        return Err((
            StatusCode::PRECONDITION_REQUIRED,
            format!(
                "case {case_id} would become '{}' — resend with \"confirmed\": true",
                state.as_status()
            ),
        ));
    }
    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
        .map(str::to_string);
    if state == KycState::Rejected && reason.is_none() {
        return Err((
            StatusCode::BAD_REQUEST,
            "a rejection requires a reason".to_string(),
        ));
    }
    Ok(reason)
}

/// Stored status of one case of the tenant branch.
fn current_status(
    conn: &mut PgConnection,
    branch: Uuid,
    case_id: Uuid,
) -> Result<String, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT status FROM identity_kyc_workflows WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(case_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(conn)
    .map_err(db::map_diesel_err)?;
    rows.into_iter()
        .next()
        .map(|row| row.status)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Verification {case_id} not found"),
            )
        })
}

pub async fn list_verifications(
    headers: HeaderMap,
) -> Result<Json<Vec<Verification>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    let cases =
        verification::load_for_branch(&mut conn, branch, LIST_LIMIT).map_err(db::map_diesel_err)?;
    Ok(Json(cases))
}

pub async fn update_verification(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<UpdateVerification>,
) -> Result<Json<Verification>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    // The biometric KYC state machine owns the lifecycle (#1502): unknown
    // statuses are rejected here and terminal cases cannot be reopened.
    let state = lifecycle::resolve_requested(&req.status)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    let current = current_status(&mut conn, branch, parsed)?;
    if let Err(error) = lifecycle::check_transition(&current, state) {
        return Err((StatusCode::CONFLICT, format!("KYC case {id} is {error}")));
    }
    let reason = validate_decision(parsed, state, &req)?;
    // Snapshot the facts the reviewer is deciding on: the score stored in the
    // decision trail must be the one visible *before* the status changes.
    let seen = verification::load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Verification {id} not found"),
            )
        })?;
    // Server clock drives every timestamp in this handler (completion and audit).
    let now = Utc::now();
    let completed_at = if state.is_terminal() { Some(now) } else { None };
    let updated = diesel::sql_query(
        "UPDATE identity_kyc_workflows SET status = $1, \
         completed_at = COALESCE($2, completed_at) WHERE id = $3 AND branch_id = $4",
    )
    .bind::<diesel::sql_types::Text, _>(state.as_status())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(completed_at)
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Verification {id} not found"),
        ));
    }
    // The PUT body used to drop `documents` on the floor; persist them so the
    // documents the reviewer saw are the documents the next reader sees.
    if let Some(documents) = req.documents.as_ref() {
        let value = serde_json::to_value(documents).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Encode documents: {e}"),
            )
        })?;
        diesel::sql_query(
            "UPDATE identity_kyc_workflows SET steps_completed = $1 WHERE id = $2 AND branch_id = $3",
        )
        .bind::<diesel::sql_types::Jsonb, _>(value)
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
    }
    // Bind the audit actor to the authenticated principal, not to the PUT body.
    let actor = audit_actor_from_claim(botcore::shared::tenant::user_id_from_claims(&headers));
    // The timeline names the reviewer, so the subject is resolved inside the
    // branch; the verified e-mail claim is the fallback when the directory row
    // is not visible yet. A raw UUID is never written to the contact timeline.
    let reviewer = actor::display_name(&mut conn, branch, Some(&actor))
        .or_else(|| botcore::shared::tenant::email_from_claims(&headers))
        .map(|label| label.trim().to_string())
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| "system".to_string());
    decisions::insert(
        &mut conn,
        branch,
        parsed,
        &actor,
        &current,
        state.as_status(),
        reason.as_deref(),
        seen.risk_score,
    )
    .map_err(db::map_diesel_err)?;
    // A terminal decision also persists the facts it decided on: the covered
    // documents become verified and the risk is recomputed from the new facts
    // (#3080). Without this the panel kept showing the pre-decision document
    // state and score.
    if state.is_terminal() {
        let mut covered = seen.documents.clone();
        if let Some(documents) = req.documents.as_ref() {
            covered.extend(documents.iter().cloned());
        }
        approval::apply_decision(&mut conn, branch, seen.user_id, &covered, state.as_status())?;
    }
    if let Some(contact_id) = seen.contact_id {
        let subject = timeline::subject(state);
        let description =
            timeline::description(state, seen.risk_score, reason.as_deref(), &reviewer);
        timeline::record(&mut conn, branch, contact_id, subject, &description);
    }
    // Structured biometric audit trail for the state change. The actor is the
    // verified principal and the timestamp is the server clock — neither can be
    // forged by the request body (#2873).
    let event = build_state_change_audit(&actor, branch, parsed, &current, state.as_status(), now);
    log::info!(
        "biometric audit: action={:?} id={} tenant={} actor={} payload={}",
        event.action,
        event.id,
        event.tenant_id,
        event.actor_id,
        event.payload_json
    );
    let decided = verification::load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Verification {id} not found"),
            )
        })?;
    Ok(Json(decided))
}

/// `POST /api/kyc/verifications/:id/verify` — the row-level verb the KYC app
/// calls. It goes through the same state machine, gate and audit as the PUT, so
/// it cannot approve without an explicit `confirmed: true`.
pub async fn verify_user(
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Option<Json<UpdateVerification>>,
) -> Result<Json<Verification>, (StatusCode, String)> {
    let request = body.map(|Json(body)| body).unwrap_or(UpdateVerification {
        status: String::new(),
        documents: None,
        confirmed: false,
        reason: None,
    });
    update_verification(
        headers,
        Path(id),
        Json(UpdateVerification {
            status: "approved".to_string(),
            documents: request.documents,
            confirmed: request.confirmed,
            reason: request.reason,
        }),
    )
    .await
}

/// `POST /api/kyc/verifications/:id/reject` — same gate; a reason is required.
pub async fn reject_user(
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Option<Json<UpdateVerification>>,
) -> Result<Json<Verification>, (StatusCode, String)> {
    let request = body.map(|Json(body)| body).unwrap_or(UpdateVerification {
        status: String::new(),
        documents: None,
        confirmed: false,
        reason: None,
    });
    update_verification(
        headers,
        Path(id),
        Json(UpdateVerification {
            status: "rejected".to_string(),
            documents: request.documents,
            confirmed: request.confirmed,
            reason: request.reason,
        }),
    )
    .await
}

#[cfg(test)]
#[path = "handlers_tests.rs"]
mod handlers_tests;
