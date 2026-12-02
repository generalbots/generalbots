//! Compliance projection of the KYC facts (#3080).
//!
//! The Compliance Checks tab used to read only `compliance_checks`, a table the
//! KYC flow never wrote, so a reviewed customer produced `0 controls` and a
//! score of `0` while the KYC panel showed `40 / Medium`. There is one honest
//! source for that number — the risk assessment derived from the contact's
//! stored facts — so the projection exposes it as a **read-only** control:
//!
//! * `score = 100 - risk_score` (compliance is the complement of risk);
//! * the status follows the risk band and the case state;
//! * the reasons are the same codes the panel renders.
//!
//! Nothing is written back into `compliance_checks`: a derived control cannot
//! drift from the facts it is derived from, and re-running it is a no-op.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use crate::pack_store::{contact_name, load_contact};
use crate::verification;

/// Framework key the derived controls are reported under.
pub const FRAMEWORK_KEY: &str = "kyc";

/// Cases inspected when projecting the branch's controls.
pub const SCAN_LIMIT: i64 = 500;

/// One customer's KYC due-diligence control.
#[derive(Debug, Clone)]
pub struct KycComplianceControl {
    /// Stable id of the derived check (namespaced case id, never persisted).
    pub check_id: Uuid,
    pub case_id: Uuid,
    pub contact_id: Uuid,
    pub contact_name: String,
    pub case_status: String,
    pub risk_score: i32,
    pub risk_level: String,
    pub compliance_score: f64,
    pub status: &'static str,
    pub reasons: Vec<String>,
    pub assessed_at: DateTime<Utc>,
}

/// Stable, namespaced id of the derived check for one case.
///
/// Deterministic so the Checks tab can open the same control on every read and
/// a client cannot confuse it with a `compliance_checks` row.
pub fn check_id_for(case_id: Uuid) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("kyc-case:{case_id}").as_bytes(),
    )
}

/// Compliance score for a KYC risk score: the complement, bounded to 0..=100.
pub fn compliance_score(risk_score: i32) -> f64 {
    f64::from(100 - risk_score.clamp(0, 100))
}

/// Status of the derived control from the risk band and the case state.
pub fn control_status(case_status: &str, risk_level: &str) -> &'static str {
    if matches!(case_status, "rejected" | "expired") {
        return "non_compliant";
    }
    match risk_level {
        "high" => "non_compliant",
        "medium" => "partial_compliance",
        _ if case_status == "approved" => "compliant",
        _ => "in_progress",
    }
}

/// One derived control per contact with a KYC case, newest case first.
///
/// The risk assessment is the one `verification` already computes from the
/// contact's profile, documents and newest case — the exact numbers the pack
/// endpoint returns, so the two screens cannot disagree.
pub fn controls_for_branch(
    conn: &mut PgConnection,
    branch: Uuid,
    limit: i64,
) -> QueryResult<Vec<KycComplianceControl>> {
    let cases = verification::load_for_branch(conn, branch, SCAN_LIMIT)?;
    let cap = usize::try_from(limit.max(0)).unwrap_or(0);
    if cap == 0 {
        return Ok(Vec::new());
    }
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut controls = Vec::new();
    for case in cases {
        let Some(contact_id) = case.contact_id else {
            continue;
        };
        if !seen.insert(contact_id) {
            continue;
        }
        let Some(risk_score) = case.risk_score else {
            continue;
        };
        let contact = match load_contact(conn, branch, contact_id) {
            Ok(contact) => contact,
            Err(error) => {
                log::warn!("kyc: compliance projection skipped contact {contact_id}: {error:?}");
                continue;
            }
        };
        let risk_level = case.risk_level.clone().unwrap_or_else(|| risk_level(risk_score));
        controls.push(KycComplianceControl {
            check_id: check_id_for(case.id),
            case_id: case.id,
            contact_id,
            contact_name: contact_name(&contact),
            status: control_status(&case.status, &risk_level),
            compliance_score: compliance_score(risk_score),
            risk_score,
            risk_level,
            reasons: case.reasons,
            case_status: case.status,
            assessed_at: case.completed_at.unwrap_or(case.created_at),
        });
        if controls.len() >= cap {
            break;
        }
    }
    Ok(controls)
}

/// Band name for a score, matching `risk::level_for`.
fn risk_level(score: i32) -> String {
    crate::risk::level_for(score).to_string()
}

#[cfg(test)]
#[path = "compliance_tests.rs"]
mod compliance_tests;
