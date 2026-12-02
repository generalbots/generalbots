use super::*;
use crate::risk::{self, RiskInput};

/// The facts the UAT pack saw for Maria Silva before the decision: legal name
/// present, tax id blank, one document awaiting verification, case pending.
fn pending_case() -> RiskInput<'static> {
    RiskInput {
        legal_name: Some("Maria Silva"),
        tax_id: Some(""),
        stored_score: None,
        document_count: 1,
        pending_documents: 1,
        case_status: Some("pending"),
        previously_rejected: false,
    }
}

/// The same contact after the approval verified the document.
fn approved_case() -> RiskInput<'static> {
    RiskInput {
        pending_documents: 0,
        case_status: Some("approved"),
        ..pending_case()
    }
}

#[test]
fn the_compliance_score_is_the_complement_of_the_kyc_risk() {
    let pending = risk::assess(&pending_case());
    assert_eq!(pending.score, 40, "the KYC panel shows 40/Medium");
    assert_eq!(pending.level, "medium");
    assert_eq!(compliance_score(pending.score), 60.0);
    assert_eq!(
        control_status("pending", pending.level),
        "partial_compliance"
    );

    // Approving the case verifies the document: the risk falls with the same
    // facts the panel recomputes, so the compliance score rises with it.
    let approved = risk::assess(&approved_case());
    assert_eq!(approved.score, 30);
    assert_eq!(approved.level, "low");
    assert_eq!(compliance_score(approved.score), 70.0);
    assert_eq!(
        control_status("approved", approved.level),
        "compliant",
        "an approved low-risk case is compliant"
    );
}

#[test]
fn both_scores_are_derived_from_one_assessment() {
    for input in [pending_case(), approved_case()] {
        let assessment = risk::assess(&input);
        let control = KycComplianceControl {
            check_id: check_id_for(Uuid::nil()),
            case_id: Uuid::nil(),
            contact_id: Uuid::nil(),
            contact_name: "Maria Silva".to_string(),
            case_status: input.case_status.unwrap_or("").to_string(),
            risk_score: assessment.score,
            risk_level: assessment.level.to_string(),
            compliance_score: compliance_score(assessment.score),
            status: control_status(input.case_status.unwrap_or(""), assessment.level),
            reasons: assessment.reasons.clone(),
            assessed_at: Utc::now(),
        };
        assert_eq!(control.risk_score + control.compliance_score as i32, 100);
        assert_eq!(control.reasons, assessment.reasons);
    }
}

#[test]
fn a_rejected_or_high_risk_case_is_non_compliant() {
    assert_eq!(control_status("approved", "high"), "non_compliant");
    assert_eq!(control_status("rejected", "low"), "non_compliant");
    assert_eq!(control_status("expired", "low"), "non_compliant");
    assert_eq!(control_status("under_review", "medium"), "partial_compliance");
    assert_eq!(control_status("under_review", "low"), "in_progress");
}

#[test]
fn the_derived_check_id_is_stable_and_not_the_case_id() {
    let case_id = Uuid::new_v4();
    assert_eq!(check_id_for(case_id), check_id_for(case_id));
    assert_ne!(check_id_for(case_id), case_id);
}
