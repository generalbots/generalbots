//! Read model of a KYC case.
//!
//! The case card has to answer the reviewer's questions without extra round
//! trips: who the customer is, what the risk score is and why, which documents
//! exist, and who decided last. All of it comes from one branch-scoped query.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actor;
use crate::risk;

/// One document attached to the customer's profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationDocument {
    pub id: Uuid,
    pub document_type: String,
    pub document_number: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub expiry_date: Option<NaiveDate>,
    #[serde(default)]
    pub image_url: Option<String>,
}

/// Public shape of one verification case.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verification {
    pub id: Uuid,
    /// Identity profile the case belongs to.
    pub user_id: Uuid,
    pub kind: String,
    pub status: String,
    /// Documents completed in the workflow.
    pub documents: Vec<String>,
    /// Reviewer id when the actor is a UUID, otherwise `None`.
    pub reviewed_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    /// XRM contact this case was opened for, when it came from the XRM.
    #[serde(default)]
    pub contact_id: Option<Uuid>,
    /// Risk score computed from the stored facts.
    #[serde(default)]
    pub risk_score: Option<i32>,
    #[serde(default)]
    pub risk_level: Option<String>,
    /// Stable reason codes behind the score.
    #[serde(default)]
    pub reasons: Vec<String>,
    /// Reviewer as recorded by the decision trail (a JWT subject).
    #[serde(default)]
    pub reviewed_by_name: Option<String>,
    #[serde(default)]
    pub decided_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub decision_reason: Option<String>,
    /// Legal name of the profile, safe to show to the reviewer.
    #[serde(default)]
    pub legal_name: Option<String>,
    /// Latest face/liveness quality score of the profile (0..1).
    #[serde(default)]
    pub liveness_score: Option<f64>,
    /// True while the latest decision is an open flag for extra review.
    #[serde(default)]
    pub flagged: bool,
    #[serde(default)]
    pub flag_reason: Option<String>,
    /// Structured documents on file with their individual evidence state.
    #[serde(default)]
    pub documents_detail: Vec<VerificationDocument>,
}

/// Columns of the case read model. `w` is the workflow, `p` its profile.
pub const SELECT: &str = "\
    w.id, w.profile_id, w.workflow_name, w.status, w.steps_completed, \
    w.started_at, w.completed_at, w.contact_id, \
    p.risk_score, p.legal_name, p.tax_id, \
    (SELECT count(*) FROM identity_documents d \
        WHERE d.profile_id = w.profile_id AND d.branch_id = w.branch_id) AS document_count, \
    (SELECT count(*) FROM identity_documents d \
        WHERE d.profile_id = w.profile_id AND d.branch_id = w.branch_id \
          AND d.verification_status = 'pending') AS pending_documents, \
    EXISTS (SELECT 1 FROM identity_kyc_workflows r \
        WHERE r.branch_id = w.branch_id AND r.profile_id = w.profile_id \
          AND r.status = 'rejected' AND r.id <> w.id) AS previously_rejected, \
    (SELECT f.quality_score::float8 FROM identity_faces f \
        WHERE f.branch_id = w.branch_id AND f.profile_id = w.profile_id \
        ORDER BY f.is_primary DESC, f.created_at DESC LIMIT 1) AS liveness_score, \
    COALESCE((SELECT d.to_status = 'flagged' FROM identity_kyc_decisions d \
        WHERE d.branch_id = w.branch_id AND d.case_id = w.id \
        ORDER BY d.decided_at DESC LIMIT 1), false) AS flagged, \
    (SELECT d.reason FROM identity_kyc_decisions d \
        WHERE d.branch_id = w.branch_id AND d.case_id = w.id \
          AND d.to_status = 'flagged' \
        ORDER BY d.decided_at DESC LIMIT 1) AS flag_reason, \
    (SELECT d.actor FROM identity_kyc_decisions d \
        WHERE d.branch_id = w.branch_id AND d.case_id = w.id \
        ORDER BY d.decided_at DESC LIMIT 1) AS last_actor, \
    (SELECT d.decided_at FROM identity_kyc_decisions d \
        WHERE d.branch_id = w.branch_id AND d.case_id = w.id \
        ORDER BY d.decided_at DESC LIMIT 1) AS last_decided_at, \
    (SELECT d.reason FROM identity_kyc_decisions d \
        WHERE d.branch_id = w.branch_id AND d.case_id = w.id \
        ORDER BY d.decided_at DESC LIMIT 1) AS last_reason";

#[derive(diesel::QueryableByName)]
pub struct VerificationRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub profile_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub workflow_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub status: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pub steps_completed: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub started_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub completed_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub contact_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    pub risk_score: Option<i32>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub legal_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub tax_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub document_count: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub pending_documents: i64,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub previously_rejected: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
    pub liveness_score: Option<f64>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub flagged: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub flag_reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub last_actor: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub last_decided_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub last_reason: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct DocumentRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    profile_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    document_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    document_number: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    verification_status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
    expiry_date: Option<NaiveDate>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    front_image_url: Option<String>,
}

fn positive(value: i64) -> usize {
    usize::try_from(value.max(0)).unwrap_or(0)
}

/// Converts one row, deriving the risk assessment from the stored facts.
pub fn from_row(row: VerificationRow) -> Verification {
    let assessment = risk::assess(&risk::RiskInput {
        legal_name: row.legal_name.as_deref(),
        tax_id: row.tax_id.as_deref(),
        stored_score: row.risk_score,
        document_count: positive(row.document_count),
        pending_documents: positive(row.pending_documents),
        case_status: Some(row.status.as_str()),
        previously_rejected: row.previously_rejected,
    });
    let reviewed_by = row
        .last_actor
        .as_deref()
        .and_then(|actor| Uuid::parse_str(actor.trim()).ok());
    Verification {
        id: row.id,
        user_id: row.profile_id,
        kind: row.workflow_name,
        status: row.status,
        documents: crate::lifecycle::documents_from_steps(&row.steps_completed),
        reviewed_by,
        created_at: row.started_at,
        completed_at: row.completed_at,
        contact_id: row.contact_id,
        risk_score: Some(assessment.score),
        risk_level: Some(assessment.level.to_string()),
        reasons: assessment.reasons,
        reviewed_by_name: row.last_actor,
        decided_at: row.last_decided_at,
        decision_reason: row.last_reason,
        legal_name: row.legal_name,
        liveness_score: row.liveness_score,
        flagged: row.flagged,
        flag_reason: row.flag_reason,
        documents_detail: Vec::new(),
    }
}

/// Replaces every stored reviewer subject with the branch-scoped display label
/// (#3080). Names are cached so a page of cases decided by the same person is
/// one lookup. An unresolvable subject becomes `None`, never the raw UUID.
fn resolve_reviewers(conn: &mut PgConnection, branch: Uuid, cases: &mut [Verification]) {
    let mut cache: HashMap<String, Option<String>> = HashMap::new();
    for case in cases.iter_mut() {
        let Some(raw) = case.reviewed_by_name.clone() else {
            continue;
        };
        let label = if let Some(cached) = cache.get(&raw).cloned() {
            cached
        } else {
            let resolved = actor::display_name(conn, branch, Some(&raw));
            cache.insert(raw, resolved.clone());
            resolved
        };
        case.reviewed_by_name = label;
    }
}

fn documents_by_profile(
    conn: &mut PgConnection,
    branch: Uuid,
    profile_id: Option<Uuid>,
) -> QueryResult<HashMap<Uuid, Vec<VerificationDocument>>> {
    let rows: Vec<DocumentRow> = match profile_id {
        Some(profile_id) => diesel::sql_query(
            "SELECT d.profile_id, d.id, d.document_type, d.document_number, \
                    d.verification_status, d.created_at, d.expiry_date, d.front_image_url \
             FROM identity_documents d \
             WHERE d.branch_id = $1 AND d.profile_id = $2 \
             ORDER BY d.created_at ASC",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(profile_id)
        .load(conn)?,
        None => diesel::sql_query(
            "SELECT d.profile_id, d.id, d.document_type, d.document_number, \
                    d.verification_status, d.created_at, d.expiry_date, d.front_image_url \
             FROM identity_documents d \
             WHERE d.branch_id = $1 ORDER BY d.created_at ASC",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load(conn)?,
    };
    let mut grouped: HashMap<Uuid, Vec<VerificationDocument>> = HashMap::new();
    for row in rows {
        grouped
            .entry(row.profile_id)
            .or_default()
            .push(VerificationDocument {
                id: row.id,
                document_type: row.document_type,
                document_number: row.document_number,
                status: row.verification_status,
                created_at: row.created_at,
                expiry_date: row.expiry_date,
                image_url: row.front_image_url,
            });
    }
    Ok(grouped)
}

fn attach_documents(conn: &mut PgConnection, branch: Uuid, cases: &mut [Verification]) {
    let Ok(mut grouped) = documents_by_profile(conn, branch, None) else {
        return;
    };
    for case in cases.iter_mut() {
        case.documents_detail = grouped.remove(&case.user_id).unwrap_or_default();
    }
}

/// Every case of the tenant branch, newest first.
pub fn load_for_branch(
    conn: &mut PgConnection,
    branch: Uuid,
    limit: i64,
) -> QueryResult<Vec<Verification>> {
    let rows: Vec<VerificationRow> = diesel::sql_query(format!(
        "SELECT {SELECT} FROM identity_kyc_workflows w \
         LEFT JOIN identity_profiles p ON p.id = w.profile_id AND p.branch_id = w.branch_id \
         WHERE w.branch_id = $1 ORDER BY w.started_at DESC LIMIT $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::BigInt, _>(limit)
    .load(conn)?;
    let mut cases: Vec<Verification> = rows.into_iter().map(from_row).collect();
    attach_documents(conn, branch, &mut cases);
    resolve_reviewers(conn, branch, &mut cases);
    Ok(cases)
}

/// One case of the tenant branch.
pub fn load_one(
    conn: &mut PgConnection,
    branch: Uuid,
    case_id: Uuid,
) -> QueryResult<Option<Verification>> {
    let row: Option<VerificationRow> = diesel::sql_query(format!(
        "SELECT {SELECT} FROM identity_kyc_workflows w \
         LEFT JOIN identity_profiles p ON p.id = w.profile_id AND p.branch_id = w.branch_id \
         WHERE w.branch_id = $1 AND w.id = $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(case_id)
    .get_result(conn)
    .optional()?;
    let mut resolved = row.map(from_row);
    if let Some(case) = resolved.as_mut() {
        let label = actor::display_name(conn, branch, case.reviewed_by_name.as_deref());
        case.reviewed_by_name = label;
        let mut grouped = documents_by_profile(conn, branch, Some(case.user_id))
            .unwrap_or_default();
        case.documents_detail = grouped.remove(&case.user_id).unwrap_or_default();
    }
    Ok(resolved)
}

/// Cases opened for one XRM contact, newest first.
pub fn load_for_contact(
    conn: &mut PgConnection,
    branch: Uuid,
    contact_id: Uuid,
    limit: i64,
) -> QueryResult<Vec<Verification>> {
    let rows: Vec<VerificationRow> = diesel::sql_query(format!(
        "SELECT {SELECT} FROM identity_kyc_workflows w \
         LEFT JOIN identity_profiles p ON p.id = w.profile_id AND p.branch_id = w.branch_id \
         WHERE w.branch_id = $1 AND w.contact_id = $2 ORDER BY w.started_at DESC LIMIT $3"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::BigInt, _>(limit)
    .load(conn)?;
    let mut cases: Vec<Verification> = rows.into_iter().map(from_row).collect();
    attach_documents(conn, branch, &mut cases);
    resolve_reviewers(conn, branch, &mut cases);
    Ok(cases)
}
