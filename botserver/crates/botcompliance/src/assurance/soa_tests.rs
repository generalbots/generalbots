
use super::*;
use crate::assurance::risk_register::{RiskLifecycle, RiskRecord, TreatmentStrategy};
use chrono::{Duration, NaiveDate};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("test date is valid")
}

fn evidence(kind: &str, age_days: i64) -> EvidenceItem {
    let at = Utc::now() - Duration::days(age_days);
    EvidenceItem {
        evidence_type: kind.to_string(),
        status: "approved".to_string(),
        approved_at: Some(at),
        created_at: at,
    }
}

fn control(id: &str, mandatory: bool, status: &str) -> ControlRecord {
    ControlRecord {
        control_id: id.to_string(),
        title: format!("Control {id}"),
        description: None,
        category: Some("organisational".to_string()),
        mandatory,
        status: status.to_string(),
        evidence: Vec::new(),
    }
}

fn risk(id: &str, controls: &[&str], treatment: TreatmentStrategy) -> RiskRecord {
    RiskRecord {
        id: id.to_string(),
        title: format!("Risk {id}"),
        description: Some("Scenario".to_string()),
        category: "security".to_string(),
        likelihood_score: 3,
        impact_score: 4,
        risk_score: Some(12),
        treatment,
        lifecycle: RiskLifecycle::InProgress,
        owner: Some("CISO".to_string()),
        due_date: Some(date(2027, 1, 31)),
        current_controls: controls.iter().map(|id| id.to_string()).collect(),
    }
}

fn build(controls: &[ControlRecord], risks: &[RiskRecord]) -> StatementOfApplicability {
    statement_of_applicability(
        "ISO/IEC 27001:2022",
        "Example Org",
        controls,
        risks,
        Utc::now(),
        &AssurancePolicy::default(),
    )
}

#[test]
fn a_mandatory_control_is_applicable_without_a_risk() {
    let soa = build(&[control("A.5.1", true, "active")], &[]);
    let entry = &soa.entries[0];
    assert_eq!(entry.applicability, SoaApplicability::Applicable);
    assert!(entry.justification.contains("Mandatory"));
    assert!(
        entry
            .gaps
            .iter()
            .any(|gap| gap.contains("no risk register entry"))
    );
}

#[test]
fn a_risk_selected_control_is_applicable_and_links_the_risk() {
    let risks = [risk("R-001", &["A.5.15"], TreatmentStrategy::Mitigate)];
    let soa = build(&[control("A.5.15", false, "active")], &risks);
    let entry = &soa.entries[0];
    assert_eq!(entry.applicability, SoaApplicability::Applicable);
    assert_eq!(entry.linked_risks.len(), 1);
    assert_eq!(entry.linked_risks[0].id, "R-001");
    assert!(entry.justification.contains("R-001"));
    assert_eq!(soa.summary.risks_linked, 1);
}

#[test]
fn an_unselected_non_mandatory_control_is_undetermined_not_excluded() {
    let soa = build(&[control("A.8.99", false, "active")], &[]);
    let entry = &soa.entries[0];
    assert_eq!(entry.applicability, SoaApplicability::Undetermined);
    assert!(
        entry
            .gaps
            .iter()
            .any(|gap| gap == "applicability undecided")
    );
    assert_eq!(soa.summary.undetermined, 1);
}

#[test]
fn an_explicit_exclusion_uses_the_recorded_reason() {
    let mut excluded = control("A.7.1", false, "excluded");
    excluded.description = Some("No physical offices; remote-only workforce.".to_string());
    let soa = build(&[excluded], &[]);
    let entry = &soa.entries[0];
    assert_eq!(entry.applicability, SoaApplicability::NotApplicable);
    assert!(entry.justification.contains("remote-only workforce"));
    assert!(entry.gaps.is_empty());
}

#[test]
fn an_exclusion_without_a_reason_is_a_gap() {
    let soa = build(&[control("A.7.1", false, "excluded")], &[]);
    assert!(
        soa.entries[0]
            .gaps
            .iter()
            .any(|gap| gap.contains("lacks a recorded justification"))
    );
}

#[test]
fn evidence_stage_is_carried_into_the_soa_entry() {
    let mut controlled = control("A.8.15", true, "active");
    controlled.evidence = vec![
        evidence("logging_policy", 200),
        evidence("log_review_test", 30),
        evidence("audit_log", 5),
    ];
    let soa = build(&[controlled], &[]);
    let entry = &soa.entries[0];
    assert!(entry.assurance.documented);
    assert!(entry.assurance.tested);
    assert!(entry.assurance.operating);
    assert!(entry.assurance.complete);
    assert_eq!(soa.summary.operating, 1);
    assert_eq!(soa.summary.operating_coverage_percent, 100.0);
}

#[test]
fn a_documented_control_is_not_counted_as_operating() {
    let mut controlled = control("A.5.1", true, "active");
    controlled.evidence = vec![evidence("security_policy", 10)];
    let soa = build(&[controlled], &[]);
    assert_eq!(soa.summary.documented, 1);
    assert_eq!(soa.summary.operating, 0);
    assert_eq!(soa.summary.operating_coverage_percent, 0.0);
    assert!(soa.entries[0].gaps.iter().any(|gap| gap.contains("test")));
}

#[test]
fn an_accepted_risk_with_a_non_operating_control_is_a_gap() {
    let mut accepted = risk("R-009", &["A.5.19"], TreatmentStrategy::Accept);
    accepted.lifecycle = RiskLifecycle::Accepted;
    let soa = build(&[control("A.5.19", false, "active")], &[accepted]);
    assert!(
        soa.entries[0]
            .gaps
            .iter()
            .any(|gap| gap.contains("accepted but the control is not operating"))
    );
}

#[test]
fn a_risk_referencing_a_missing_control_is_reported() {
    let risks = [risk("R-004", &["A.9.99"], TreatmentStrategy::Mitigate)];
    let soa = build(&[control("A.5.1", true, "active")], &risks);
    assert_eq!(soa.missing_controls.len(), 1);
    assert_eq!(soa.missing_controls[0].control_id, "A.9.99");
}

#[test]
fn an_open_risk_without_controls_is_counted_as_uncovered() {
    let risks = [risk("R-005", &[], TreatmentStrategy::Mitigate)];
    let soa = build(&[control("A.5.1", true, "active")], &risks);
    assert_eq!(soa.summary.risks_uncovered, 1);
}

#[test]
fn the_summary_counts_every_applicability_bucket() {
    let risks = [risk("R-001", &["A.5.15"], TreatmentStrategy::Mitigate)];
    let soa = build(
        &[
            control("A.5.1", true, "active"),
            control("A.5.15", false, "active"),
            control("A.7.1", false, "excluded"),
            control("A.8.99", false, "active"),
        ],
        &risks,
    );
    assert_eq!(soa.summary.total_controls, 4);
    assert_eq!(soa.summary.applicable, 2);
    assert_eq!(soa.summary.not_applicable, 1);
    assert_eq!(soa.summary.undetermined, 1);
    assert_eq!(soa.summary.unevidenced, 2);
    assert_eq!(soa.summary.controls_with_gaps, 4);
}

#[test]
fn a_generated_statement_serializes_to_the_shipped_contract() {
    let mut controlled = control("A.5.1", true, "active");
    controlled.evidence = vec![
        evidence("security_policy", 30),
        evidence("control_test", 10),
        evidence("monitoring_log", 2),
    ];
    let soa = build(&[controlled], &[]);
    let value = serde_json::to_value(&soa).expect("statement serializes");

    for key in [
        "framework",
        "organization",
        "generated_at",
        "assurance_policy",
        "entries",
        "summary",
        "missing_controls",
    ] {
        assert!(value.get(key).is_some(), "statement is missing {key}");
    }
    let entry = &value["entries"][0];
    for key in [
        "control_id",
        "title",
        "mandatory",
        "applicability",
        "justification",
        "implementation_status",
        "assurance",
        "linked_risks",
        "gaps",
    ] {
        assert!(entry.get(key).is_some(), "entry is missing {key}");
    }
    assert_eq!(entry["applicability"], "applicable");
    assert_eq!(entry["assurance"]["stage"], "operating");
    assert_eq!(entry["assurance"]["documented"], true);
    assert_eq!(entry["assurance"]["tested"], true);
    assert_eq!(entry["assurance"]["operating"], true);
}
