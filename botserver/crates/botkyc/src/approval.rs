//! Persisting a terminal KYC decision (#3080).
//!
//! Approving a case used to change only `identity_kyc_workflows.status`: the
//! documents the reviewer had just verified kept `pending`, so the pack kept
//! reporting `documents_pending_verification` and the score stayed at the
//! pre-decision value. A decision now also writes the facts it decided on:
//!
//! * an approval marks the covered documents `verified`;
//! * the profile's `kyc_status` follows the decision;
//! * the stored risk score is recomputed from the post-decision facts.
//!
//! Recomputing from facts (not from the stored floor) is what makes the panel
//! reflect the decision: `risk::assess` treats a stored score as a floor, so a
//! stale higher value would otherwise keep the old band alive.

use axum::http::StatusCode;
use diesel::prelude::*;
use uuid::Uuid;

use crate::db;
use crate::risk;

/// Longest document reference accepted for matching (matches the column).
const DOCUMENT_MAX: usize = 100;

/// Facts read back after the decision to recompute the score.
#[derive(diesel::QueryableByName)]
struct FactsRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    legal_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    tax_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    document_count: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pending_documents: i64,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    previously_rejected: bool,
}

fn positive(value: i64) -> usize {
    usize::try_from(value.max(0)).unwrap_or(0)
}

/// Marks the covered documents `verified`.
///
/// The case stores the documents it was opened for in `steps_completed`. When
/// that list is empty the case covered the profile itself, so every pending
/// document of the profile is the set the reviewer decided on. Matching is
/// exact on `document_number` (the reference the request recorded).
fn verify_documents(
    conn: &mut PgConnection,
    branch: Uuid,
    profile_id: Uuid,
    documents: &[String],
) -> Result<usize, (StatusCode, String)> {
    let covered: Vec<String> = documents
        .iter()
        .map(|document| document.trim())
        .filter(|document| !document.is_empty())
        .map(|document| document.chars().take(DOCUMENT_MAX).collect())
        .collect();
    if covered.is_empty() {
        return diesel::sql_query(
            "UPDATE identity_documents SET verification_status = 'verified' \
             WHERE branch_id = $1 AND profile_id = $2 AND verification_status = 'pending'",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(profile_id)
        .execute(conn)
        .map_err(db::map_diesel_err);
    }
    let mut verified = 0usize;
    for document in covered {
        let updated = diesel::sql_query(
            "UPDATE identity_documents SET verification_status = 'verified' \
             WHERE branch_id = $1 AND profile_id = $2 AND document_number = $3",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(profile_id)
        .bind::<diesel::sql_types::Text, _>(document)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
        verified += updated;
    }
    Ok(verified)
}

/// Re-reads the facts of one profile and stores the recomputed risk + status.
fn refresh_profile(
    conn: &mut PgConnection,
    branch: Uuid,
    profile_id: Uuid,
    status: &str,
) -> Result<i32, (StatusCode, String)> {
    let facts: FactsRow = diesel::sql_query(
        "SELECT p.legal_name, p.tax_id, \
         (SELECT count(*) FROM identity_documents d \
             WHERE d.profile_id = p.id AND d.branch_id = p.branch_id) AS document_count, \
         (SELECT count(*) FROM identity_documents d \
             WHERE d.profile_id = p.id AND d.branch_id = p.branch_id \
               AND d.verification_status = 'pending') AS pending_documents, \
         EXISTS (SELECT 1 FROM identity_kyc_workflows r \
             WHERE r.branch_id = p.branch_id AND r.profile_id = p.id \
               AND r.status = 'rejected') AS previously_rejected \
         FROM identity_profiles p WHERE p.id = $1 AND p.branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(profile_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;

    let assessment = risk::assess(&risk::RiskInput {
        legal_name: facts.legal_name.as_deref(),
        tax_id: facts.tax_id.as_deref(),
        // The decision supersedes a previous automated floor.
        stored_score: None,
        document_count: positive(facts.document_count),
        pending_documents: positive(facts.pending_documents),
        case_status: Some(status),
        previously_rejected: facts.previously_rejected,
    });

    diesel::sql_query(
        "UPDATE identity_profiles SET risk_score = $1, kyc_status = $2, updated_at = NOW() \
         WHERE id = $3 AND branch_id = $4",
    )
    .bind::<diesel::sql_types::Integer, _>(assessment.score)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(profile_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(db::map_diesel_err)?;

    Ok(assessment.score)
}

/// Applies the facts of a terminal decision and returns the new risk score.
pub fn apply_decision(
    conn: &mut PgConnection,
    branch: Uuid,
    profile_id: Uuid,
    documents: &[String],
    status: &str,
) -> Result<i32, (StatusCode, String)> {
    if status == "approved" {
        let verified = verify_documents(conn, branch, profile_id, documents)?;
        log::info!("kyc: approval verified {verified} document(s) of profile {profile_id}");
    }
    refresh_profile(conn, branch, profile_id, status)
}
