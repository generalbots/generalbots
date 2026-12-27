//! KYC case endpoints: list the tenant's cases and record a decision on one.
//!
//! A terminal status (approved / rejected / expired) is a compliance decision,
//! so it needs an explicit confirmation and is appended to the decision trail
//! (`identity_kyc_decisions`) and to the linked contact's XRM timeline (#3080).

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use botbiometry::kyc::KycState;

use crate::actor;
use crate::approval;
use crate::commit::{
    commit_decision, CommittedDecision, DecisionRequest, DecisionTx, KycUpdateError,
};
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
/// #2066 — this used to fall back to `Uuid::nil()` for anonymous callers, so a
/// request without claims wrote into the global branch instead of being refused.
/// A KYC write must never be globalized by accident. A verified token with no
/// workspace branch (the global SaaS admin) maps to the explicit global tenant;
/// unverified/anonymous callers are still refused.
pub(crate) fn resolve_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    const DENIED: &str = "missing tenant claims: sign in again";
    let verified = botcore::shared::tenant::user_id_from_claims(headers).is_some();
    if verified {
        return branch_for_verified_claims(true, botcore::shared::tenant::branch_from_claims(headers));
    }
    // Browser suite sessions use an opaque HttpOnly cookie, not a signed JWT.
    // Resolve the cached session's organization/branch before denying; an
    // unknown/expired session has neither and still gets 401.
    let org = botcore::shared::tenant::org_from_request(headers);
    let email = botcore::shared::tenant::email_from_request(headers);
    if org.is_none() && email.is_none() {
        return branch_for_verified_claims(false, None);
    }
    let pool = crate::db::pool()
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, DENIED.to_string()))?;
    let mut conn = pool
        .get()
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, DENIED.to_string()))?;
    if org.is_some() {
        if let Some(branch) =
            botcore::shared::tenant::branch_from_request(headers, &mut conn)
        {
            return Ok(branch);
        }
    }
    if let Some(email) = email {
        if let Some(branch) =
            botcore::shared::tenant::branch_from_user_binding(&mut conn, &email)
        {
            return Ok(branch);
        }
    }
    Ok(Uuid::nil())
}

fn branch_for_verified_claims(
    verified: bool,
    claim: Option<Uuid>,
) -> Result<Uuid, (StatusCode, String)> {
    if !verified {
        return Err((
            StatusCode::UNAUTHORIZED,
            "missing tenant claims: sign in again".to_string(),
        ));
    }
    Ok(claim.unwrap_or_else(Uuid::nil))
}

#[cfg(test)]
mod branch_scope_tests {
    use super::branch_for_verified_claims;
    use axum::http::StatusCode;
    use uuid::Uuid;

    #[test]
    fn verified_claim_is_used_and_verified_global_admin_gets_nil_scope() {
        let branch = Uuid::new_v4();
        assert_eq!(branch_for_verified_claims(true, Some(branch)), Ok(branch));
        assert_eq!(branch_for_verified_claims(true, None), Ok(Uuid::nil()));
    }

    #[test]
    fn unverified_caller_is_still_denied() {
        assert_eq!(
            branch_for_verified_claims(false, Some(Uuid::new_v4()))
                .map_err(|(status, _)| status),
            Err(StatusCode::UNAUTHORIZED)
        );
    }
}

/// Maps the authenticated principal to the KYC audit actor (#2873).
///
/// The request body is deliberately NOT an input: a caller must not be able to
/// attribute a compliance decision to a reviewer who never acted. Verified JWT
/// claims keep precedence; opaque suite sessions resolve from the session
/// cache. An absent or blank identity degrades to `system`, never to a
/// client-supplied value.
fn audit_actor_from_claim(claim: Option<String>) -> String {
    claim
        .map(|subject| subject.trim().to_string())
        .filter(|subject| !subject.is_empty())
        .unwrap_or_else(|| "system".to_string())
}

/// Resolves the reviewer identity from the request credentials only: verified
/// JWT claims first, then the opaque suite session cache.
pub(crate) fn audit_actor_from_request(headers: &HeaderMap) -> String {
    let identity = botcore::shared::tenant::user_id_from_request(headers)
        .or_else(|| botcore::shared::tenant::email_from_request(headers));
    audit_actor_from_claim(identity)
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
/// `reviewed_by` was removed on purpose: the audit actor is the authenticated
/// principal (verified JWT subject or opaque suite session), never a
/// caller-supplied field echoed back in the response.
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

/// An identical repeat of a terminal decision is a read of the already
/// recorded case, never a second transition or history entry.
pub(crate) fn is_replay_terminal(state: KycState, current: &str) -> bool {
    state.is_terminal() && current == state.as_status()
}

/// Locks and returns the stored status of one case of the tenant branch.
fn lock_current_status(
    conn: &mut PgConnection,
    branch: Uuid,
    case_id: Uuid,
) -> Result<Option<String>, diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let row: Option<Row> = diesel::sql_query(
        "SELECT status FROM identity_kyc_workflows \
         WHERE id = $1 AND branch_id = $2 FOR UPDATE",
    )
    .bind::<diesel::sql_types::Uuid, _>(case_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(conn)
    .optional()?;
    Ok(row.map(|row| row.status))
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
    let reason = validate_decision(parsed, state, &req)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let actor = audit_actor_from_request(&headers);
    let fallback_reviewer = botcore::shared::tenant::email_from_request(&headers)
        .map(|label| label.trim().to_string())
        .filter(|label| !label.is_empty());
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    type Decision = CommittedDecision;
    let decided = conn
        .transaction::<Decision, KycUpdateError, _>(|tx| {
            let mut store = PgDecisionTx { conn: tx };
            commit_decision(
                &mut store,
                branch,
                parsed,
                DecisionRequest {
                    state,
                    documents: req.documents.as_deref(),
                    reason: reason.as_deref(),
                    actor: &actor,
                    fallback_reviewer: fallback_reviewer.as_deref(),
                },
            )
        })
        .map_err(KycUpdateError::into_http)?;
    // The structured biometric audit event is logged only after the decision
    // transaction commits, so a rolled-back write is never audited.
    if let Some((current, now)) = decided.audit.clone() {
        let event = build_state_change_audit(&actor, branch, parsed, &current, state.as_status(), now);
        log::info!(
            "biometric audit: action={:?} id={} tenant={} actor={} payload={}",
            event.action,
            event.id,
            event.tenant_id,
            event.actor_id,
            event.payload_json
        );
    }
    Ok(Json(decided.case))
}

/// Diesel adapter binding the decision-transaction seam to the locked
/// connection. Every write stays on `self.conn`, never on a separate pool
/// connection, so one failed statement rolls all of them back.
struct PgDecisionTx<'a> {
    conn: &'a mut PgConnection,
}

impl DecisionTx for PgDecisionTx<'_> {
    fn lock_status(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
    ) -> Result<Option<String>, KycUpdateError> {
        lock_current_status(&mut *self.conn, branch, case_id).map_err(KycUpdateError::from)
    }

    fn load_case(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
    ) -> Result<Option<Verification>, KycUpdateError> {
        verification::load_one(&mut *self.conn, branch, case_id).map_err(KycUpdateError::from)
    }

    fn update_status(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        status: &str,
        completed_at: Option<chrono::DateTime<Utc>>,
    ) -> Result<usize, KycUpdateError> {
        let updated = diesel::sql_query(
            "UPDATE identity_kyc_workflows SET status = $1, \
             completed_at = COALESCE($2, completed_at) \
             WHERE id = $3 AND branch_id = $4",
        )
        .bind::<diesel::sql_types::Text, _>(status)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(completed_at)
        .bind::<diesel::sql_types::Uuid, _>(case_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut *self.conn)?;
        Ok(updated)
    }

    fn store_documents(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        documents: &[String],
    ) -> Result<usize, KycUpdateError> {
        let value = serde_json::to_value(documents).map_err(|e| {
            KycUpdateError::Http(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Encode documents: {e}"),
            )
        })?;
        let stored = diesel::sql_query(
            "UPDATE identity_kyc_workflows SET steps_completed = $1 \
             WHERE id = $2 AND branch_id = $3",
        )
        .bind::<diesel::sql_types::Jsonb, _>(value)
        .bind::<diesel::sql_types::Uuid, _>(case_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut *self.conn)?;
        Ok(stored)
    }

    fn reviewer(&mut self, branch: Uuid, actor: &str, fallback: Option<&str>) -> String {
        actor::display_name(&mut *self.conn, branch, Some(actor))
            .or_else(|| fallback.map(str::to_string))
            .map(|label| label.trim().to_string())
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| "system".to_string())
    }

    fn insert_decision(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        actor: &str,
        from_status: &str,
        to_status: &str,
        reason: Option<&str>,
        risk_score: Option<i32>,
    ) -> Result<(), KycUpdateError> {
        decisions::insert(
            &mut *self.conn,
            branch,
            case_id,
            actor,
            from_status,
            to_status,
            reason,
            risk_score,
        )?;
        Ok(())
    }

    fn apply_decision(
        &mut self,
        branch: Uuid,
        profile_id: Uuid,
        documents: &[String],
        status: &str,
    ) -> Result<i32, KycUpdateError> {
        approval::apply_decision(&mut *self.conn, branch, profile_id, documents, status)
            .map_err(KycUpdateError::from)
    }

    fn record_timeline(
        &mut self,
        branch: Uuid,
        contact_id: Uuid,
        subject: &str,
        description: &str,
    ) -> Result<(), KycUpdateError> {
        timeline::record_checked(&mut *self.conn, branch, contact_id, subject, description)?;
        Ok(())
    }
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
