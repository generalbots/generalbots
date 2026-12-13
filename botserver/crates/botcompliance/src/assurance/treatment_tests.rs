//! Tests for treatment records: roles, residual risk, restricted references
//! and the missing-record list that feeds the evidence requests.

use chrono::NaiveDate;

use super::*;

const EXAMPLE: &str = include_str!("../../schemas/risk-treatment.example.json");

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
}

fn register() -> RiskTreatmentRegister {
    serde_json::from_str(EXAMPLE).expect("example treatment register parses")
}

#[test]
fn the_shipped_register_samples_the_three_required_domains() {
    let register = register();
    assert_eq!(register.organization, "Example Org");
    assert_eq!(register.risks.len(), 3);
    let mut domains: Vec<&str> = register
        .risks
        .iter()
        .filter_map(|risk| risk.domain.as_deref())
        .collect();
    domains.sort_unstable();
    assert_eq!(
        domains,
        ["data_handling", "operations", "software_delivery"]
    );
}

#[test]
fn the_shipped_register_is_complete_for_the_three_samples() {
    let register = register();
    let as_of = date(2026, 12, 13);
    assert_eq!(register.validate(as_of), Vec::new());
    assert_eq!(register.missing_records(), Vec::new());
}

#[test]
fn every_treatment_records_asset_consequence_action_residual_and_references() {
    for risk in register().risks {
        assert!(risk.asset_or_process.is_some());
        assert!(risk.business_consequence.is_some());
        assert!(risk.action.is_some());
        assert!(risk.residual_score().is_some());
        assert!(
            risk.evidence_reference
                .as_deref()
                .is_some_and(|reference| { reference.starts_with("evidence://restricted/") })
        );
        assert!(!risk.control_links.is_empty());
    }
}

#[test]
fn a_missing_field_becomes_an_evidence_request_not_a_pass() {
    let mut register = register();
    let risk = &mut register.risks[0];
    risk.action = None;
    risk.control_links[0].policy = None;
    risk.evidence_reference = None;

    let missing = register.missing_records();
    for field in [
        "action",
        "evidence_reference",
        "control_links.A.8.32.policy",
    ] {
        assert!(
            missing.iter().any(|record| record.field == field),
            "missing {field}: {missing:?}"
        );
    }
}

#[test]
fn an_accepted_risk_needs_an_authority_and_a_review_date() {
    let mut register = register();
    let risk = &mut register.risks[2];
    risk.accepting_authority = None;
    risk.next_review = None;

    let defects = risk.validate(date(2026, 12, 13));
    for field in ["accepting_authority", "next_review"] {
        assert!(
            defects.iter().any(|defect| defect.field == field),
            "missing {field}: {defects:?}"
        );
    }
    let missing = risk.missing_records();
    assert!(
        missing
            .iter()
            .any(|record| record.field == "accepting_authority")
    );
}

#[test]
fn a_low_authority_cannot_accept_a_high_band() {
    let mut register = register();
    let risk = &mut register.risks[0];
    risk.risk.treatment = TreatmentStrategy::Accept;
    risk.risk.lifecycle = RiskLifecycle::Accepted;
    risk.residual_likelihood_score = Some(3);
    risk.residual_impact_score = Some(5);
    risk.accepting_authority = Some("risk_owner".to_string());
    risk.next_review = Some(date(2027, 1, 31));

    let defects = risk.validate(date(2026, 12, 13));
    assert!(defects.iter().any(|defect| {
        defect.field == "accepting_authority" && defect.message.contains("CISO")
    }));
}

#[test]
fn residual_risk_cannot_exceed_the_inherent_risk() {
    let mut register = register();
    let risk = &mut register.risks[1];
    risk.residual_likelihood_score = Some(5);
    risk.residual_impact_score = Some(5);

    let defects = register.validate(date(2026, 12, 13));
    assert!(
        defects
            .iter()
            .any(|defect| defect.field == "residual_risk_score")
    );
}

#[test]
fn a_reference_that_points_at_a_file_or_customer_record_is_rejected() {
    let mut register = register();
    register.risks[0].evidence_reference = Some("../customers/acme-audit.pdf".to_string());
    register.risks[0].control_links[0].evidence_reference =
        Some("https://example.test/tenant/42".to_string());

    let defects = register.validate(date(2026, 12, 13));
    assert!(
        defects
            .iter()
            .filter(|defect| defect.field.ends_with("evidence_reference"))
            .count()
            >= 2
    );
}

#[test]
fn a_link_that_is_not_selected_is_a_defect() {
    let mut register = register();
    register.risks[0].control_links.push(ControlLink {
        control_id: "A.99.99".to_string(),
        policy: Some("SECURITY.md".to_string()),
        procedure: Some("INFRA.md".to_string()),
        evidence_reference: Some("evidence://restricted/unused/2026-01".to_string()),
        organization_specific: false,
    });

    let defects = register.validate(date(2026, 12, 13));
    assert!(defects.iter().any(|defect| {
        defect.field == "control_links.control_id" && defect.message.contains("A.99.99")
    }));
}

#[test]
fn an_invalid_authority_label_is_not_guessed() {
    let mut register = register();
    register.risks[2].accepting_authority = Some("Jane Doe".to_string());
    assert!(register.risks[2].authority().is_none());
    assert!(
        register
            .validate(date(2026, 12, 13))
            .iter()
            .any(|defect| defect.field == "accepting_authority")
    );
}
