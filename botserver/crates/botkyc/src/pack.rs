//! Customer KYC pack for the CRM contact drawer.
//!
//! The reviewer opens a contact, requests an identity/risk check, reads the
//! extracted facts and the reasons behind the risk score, and only then decides.
//! The pack is always built from the caller's branch, so a contact of another
//! tenant is a 404 and never leaks a name, a document or a decision.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;
use crate::decisions::{self, KycDecision};
use crate::pack_store::{
    contact_name, ensure_profile, internal, load_contact, load_documents, load_profile, mask_tax_id,
    register_document,
};
pub use crate::pack_store::DocumentView;
use crate::handlers::resolve_branch;
use crate::risk;
use crate::storage::ensure_schema_sync;
use crate::timeline;
use crate::verification::{self, Verification};

/// Cases and documents shown per contact.
const CONTACT_CASE_LIMIT: i64 = 50;

/// Everything the reviewer needs for one contact.
#[derive(Debug, Clone, Serialize)]
pub struct ContactKycPack {
    pub contact_id: Uuid,
    pub contact_name: String,
    pub risk_score: i32,
    pub risk_level: String,
    pub reasons: Vec<String>,
    pub legal_name: Option<String>,
    /// Tax id masked to its last four characters.
    pub tax_id_masked: Option<String>,
    pub documents: Vec<DocumentView>,
    pub cases: Vec<Verification>,
    pub decisions: Vec<KycDecision>,
    /// A decision is always explicit: the UI must show a confirmation step.
    pub requires_confirmation: bool,
}

#[derive(Debug, Deserialize)]
pub struct RequestCheck {
    #[serde(default)]
    pub workflow_name: Option<String>,
    /// Document handed over with the request (name or reference).
    #[serde(default)]
    pub document: Option<String>,
    /// Drive key of the uploaded image, when the panel attached one (#3080).
    #[serde(default)]
    pub document_path: Option<String>,
}

/// Builds the pack from the facts already stored for the contact.
fn build_pack(
    conn: &mut PgConnection,
    branch: Uuid,
    contact_id: Uuid,
) -> Result<ContactKycPack, (StatusCode, String)> {
    let contact = load_contact(conn, branch, contact_id)?;
    let profile = load_profile(conn, branch, contact_id)?;
    let documents = load_documents(conn, branch, contact_id)?;
    let cases = verification::load_for_contact(conn, branch, contact_id, CONTACT_CASE_LIMIT)
        .map_err(db::map_diesel_err)?;
    let mut decisions: Vec<KycDecision> = Vec::new();
    for case in &cases {
        decisions.extend(decisions::list(conn, branch, case.id).map_err(db::map_diesel_err)?);
    }
    decisions.sort_by(|a, b| b.decided_at.cmp(&a.decided_at));

    let assessment = risk::assess(&risk::RiskInput {
        legal_name: profile.as_ref().and_then(|p| p.legal_name.as_deref()),
        tax_id: profile.as_ref().and_then(|p| p.tax_id.as_deref()),
        stored_score: profile.as_ref().and_then(|p| p.risk_score),
        document_count: documents.len(),
        pending_documents: documents
            .iter()
            .filter(|document| document.status == "pending")
            .count(),
        case_status: cases.first().map(|case| case.status.as_str()),
        previously_rejected: cases.iter().any(|case| case.status == "rejected"),
    });

    Ok(ContactKycPack {
        contact_id,
        contact_name: contact_name(&contact),
        risk_score: assessment.score,
        risk_level: assessment.level.to_string(),
        reasons: assessment.reasons,
        legal_name: profile.as_ref().and_then(|p| p.legal_name.clone()),
        tax_id_masked: mask_tax_id(profile.as_ref().and_then(|p| p.tax_id.as_deref())),
        documents,
        cases,
        decisions,
        requires_confirmation: true,
    })
}

/// `GET /api/kyc/contacts/:contact_id` — the reviewable pack.
pub async fn handle_contact_pack(
    headers: HeaderMap,
    Path(contact_id): Path<Uuid>,
) -> Result<Json<ContactKycPack>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    Ok(Json(build_pack(&mut conn, branch, contact_id)?))
}

/// `POST /api/kyc/contacts/:contact_id/request` — opens the case and records
/// the request on the contact timeline. It never approves anything.
pub async fn handle_request_check(
    headers: HeaderMap,
    Path(contact_id): Path<Uuid>,
    body: Option<Json<RequestCheck>>,
) -> Result<Json<ContactKycPack>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let request = body.map(|Json(body)| body).unwrap_or(RequestCheck {
        workflow_name: None,
        document: None,
        document_path: None,
    });
    let contact = load_contact(&mut conn, branch, contact_id)?;
    let name = contact_name(&contact);
    let profile = ensure_profile(&mut conn, branch, contact_id, &name)?;
    if let Some(document) = request.document.as_deref() {
        register_document(
            &mut conn,
            branch,
            profile.id,
            document,
            request.document_path.as_deref(),
        )?;
    }

    // Reuse an open case instead of stacking duplicates on repeated clicks.
    let open = verification::load_for_contact(&mut conn, branch, contact_id, CONTACT_CASE_LIMIT)
        .map_err(db::map_diesel_err)?
        .into_iter()
        .find(|case| !matches!(case.status.as_str(), "approved" | "rejected" | "expired"));
    let created = open.is_none();
    if created {
        let workflow = request
            .workflow_name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Identity and risk check");
        let steps = match request.document.as_deref().map(str::trim) {
            Some(document) if !document.is_empty() => serde_json::json!([document]),
            _ => serde_json::json!([]),
        };
        diesel::sql_query(
            "INSERT INTO identity_kyc_workflows \
             (id, bot_id, profile_id, branch_id, contact_id, workflow_name, current_step, \
              steps_completed, total_steps, status, started_at) \
             SELECT $1, b.id, $2, $3, $4, $5, 'document_review', $6, 3, 'pending', NOW() \
             FROM bots b WHERE b.branch_id = $3 AND b.is_active = true \
             ORDER BY b.is_default_for_branch DESC, b.created_at ASC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(profile.id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(contact_id)
        .bind::<diesel::sql_types::Text, _>(workflow)
        .bind::<diesel::sql_types::Jsonb, _>(steps)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
    }
    if created {
        timeline::record(
            &mut conn,
            branch,
            contact_id,
            "KYC check requested",
            "Identity and risk check requested from the CRM contact record.",
        );
    }
    Ok(Json(build_pack(&mut conn, branch, contact_id)?))
}

/// `GET /api/kyc/verifications/:id/decisions` — append-only decision history.
pub async fn handle_decisions(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Vec<KycDecision>>, (StatusCode, String)> {
    let case_id = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    verification::load_one(&mut conn, branch, case_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Verification {id} not found")))?;
    Ok(Json(
        decisions::list(&mut conn, branch, case_id).map_err(db::map_diesel_err)?,
    ))
}
