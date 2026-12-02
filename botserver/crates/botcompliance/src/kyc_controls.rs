//! Reads the KYC-derived compliance controls (#3080).
//!
//! The projection itself lives in `botkyc::compliance`, next to the risk
//! assessment it is derived from. This module only maps it onto the compliance
//! API shape, so the Checks tab, the report and the KYC panel all read the same
//! facts.

use diesel::prelude::*;
use uuid::Uuid;

use crate::types::{ComplianceCheckResult, ComplianceFramework, ComplianceStatus};
use crate::ComplianceError;

use botkyc::compliance::{self, KycComplianceControl};

/// Whether a `check_type` filter still includes the derived KYC controls.
pub fn includes_kyc(check_type: Option<&str>) -> bool {
    match check_type {
        None => true,
        Some(value) => value.eq_ignore_ascii_case(compliance::FRAMEWORK_KEY),
    }
}

fn status_of(control: &KycComplianceControl) -> ComplianceStatus {
    match control.status.parse::<ComplianceStatus>() {
        Ok(status) => status,
        Err(error) => {
            log::warn!("compliance: unexpected KYC control status: {error}");
            ComplianceStatus::InProgress
        }
    }
}

/// API shape of one derived control.
pub fn to_result(control: &KycComplianceControl) -> ComplianceCheckResult {
    let reasons = if control.reasons.is_empty() {
        "no risk signals".to_string()
    } else {
        control.reasons.join(", ")
    };
    ComplianceCheckResult {
        id: control.check_id,
        framework: ComplianceFramework::Kyc,
        control_id: format!("kyc:{case}", case = control.case_id),
        control_name: format!(
            "KYC due diligence — {name} (risk {score}/100, {level})",
            name = control.contact_name,
            score = control.risk_score,
            level = control.risk_level
        ),
        status: status_of(control),
        score: control.compliance_score,
        checked_at: control.assessed_at,
        checked_by: None,
        issues: Vec::new(),
        evidence: vec![format!("kyc_case:{case}", case = control.case_id)],
        notes: Some(format!(
            "KYC risk {score}/100 ({level}); {reasons}",
            score = control.risk_score,
            level = control.risk_level
        )),
    }
}

/// The branch's derived controls, newest assessment first.
pub fn list(
    conn: &mut PgConnection,
    branch: Uuid,
    limit: i64,
    status_filter: Option<&str>,
) -> Result<Vec<ComplianceCheckResult>, ComplianceError> {
    let controls = compliance::controls_for_branch(conn, branch, limit)
        .map_err(|error| ComplianceError::Database(error.to_string()))?;
    Ok(controls
        .iter()
        .map(to_result)
        .filter(|result| match status_filter {
            None => true,
            Some(status) => result.status.to_string().eq_ignore_ascii_case(status),
        })
        .collect())
}

/// One derived control by its stable id (`/checks/:id` and `/checks/:id/run`).
pub fn find(
    conn: &mut PgConnection,
    branch: Uuid,
    check_id: Uuid,
) -> Result<Option<ComplianceCheckResult>, ComplianceError> {
    let controls = compliance::controls_for_branch(conn, branch, compliance::SCAN_LIMIT)
        .map_err(|error| ComplianceError::Database(error.to_string()))?;
    Ok(controls
        .iter()
        .map(to_result)
        .find(|result| result.id == check_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn control() -> KycComplianceControl {
        KycComplianceControl {
            check_id: Uuid::new_v4(),
            case_id: Uuid::new_v4(),
            contact_id: Uuid::new_v4(),
            contact_name: "Maria Silva".to_string(),
            case_status: "pending".to_string(),
            risk_score: 40,
            risk_level: "medium".to_string(),
            compliance_score: 60.0,
            status: "partial_compliance",
            reasons: vec!["missing_tax_id".to_string(), "documents_pending_verification".to_string()],
            assessed_at: Utc::now(),
        }
    }

    #[test]
    fn a_kyc_control_reports_the_complement_of_the_panel_risk() {
        let result = to_result(&control());
        assert_eq!(result.framework, ComplianceFramework::Kyc);
        assert_eq!(result.score, 60.0);
        assert_eq!(result.status, ComplianceStatus::PartialCompliance);
        let notes = result.notes.unwrap_or_default();
        assert!(notes.contains("40"), "{notes}");
        assert!(notes.contains("missing_tax_id"), "{notes}");
        assert!(result.control_name.contains("Maria Silva"));
    }

    #[test]
    fn the_kyc_controls_are_part_of_the_default_checks_view_only() {
        assert!(includes_kyc(None));
        assert!(includes_kyc(Some("kyc")));
        assert!(includes_kyc(Some("KYC")));
        assert!(!includes_kyc(Some("gdpr")));
    }
}
