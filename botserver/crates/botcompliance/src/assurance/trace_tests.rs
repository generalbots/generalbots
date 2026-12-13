//! Tests for the bidirectional trace between the treatment register and the
//! Statement of Applicability. The three samples must complete in both
//! directions; a missing record must become an evidence request.

use chrono::{Duration, Utc};

use crate::assurance::evidence::EvidenceItem;
use crate::assurance::soa::{ControlRecord, statement_of_applicability};
use crate::assurance::{
    AssurancePolicy, RiskBand, RiskRecord, RiskTreatmentRegister, SoaApplicability, TraceStatus,
    trace_register,
};

const EXAMPLE: &str = include_str!("../../schemas/risk-treatment.example.json");

fn register() -> RiskTreatmentRegister {
    serde_json::from_str(EXAMPLE).expect("example treatment register parses")
}

fn evidence(kind: &str) -> EvidenceItem {
    let at = Utc::now() - Duration::days(5);
    EvidenceItem {
        evidence_type: kind.to_string(),
        status: "approved".to_string(),
        approved_at: Some(at),
        created_at: at,
    }
}

fn statement(register: &RiskTreatmentRegister) -> crate::assurance::StatementOfApplicability {
    let mut ids: Vec<String> = Vec::new();
    for treatment in &register.risks {
        for control in &treatment.risk.current_controls {
            let key = control.trim().to_ascii_uppercase();
            if !ids.iter().any(|seen| seen.eq_ignore_ascii_case(&key)) {
                ids.push(control.clone());
            }
        }
    }
    let controls: Vec<ControlRecord> = ids
        .into_iter()
        .map(|id| ControlRecord {
            control_id: id.clone(),
            title: format!("Control {id}"),
            description: None,
            category: Some("organisational".to_string()),
            mandatory: true,
            status: "active".to_string(),
            evidence: vec![
                evidence("security_policy"),
                evidence("control_test_report"),
                evidence("audit_log"),
            ],
        })
        .collect();
    let risks: Vec<RiskRecord> = register
        .risks
        .iter()
        .map(|treatment| treatment.risk.clone())
        .collect();
    statement_of_applicability(
        "ISO/IEC 27001:2022",
        &register.organization,
        &controls,
        &risks,
        Utc::now(),
        &AssurancePolicy::default(),
    )
}

#[test]
fn all_three_samples_trace_forward_and_back() {
    let register = register();
    let statement = statement(&register);
    let trace = trace_register(&register, &statement, Utc::now());

    assert_eq!(trace.summary.risks_sampled, 3);
    assert_eq!(trace.summary.risks_traced, 3);
    assert_eq!(trace.summary.controls_traced, trace.summary.controls_total);
    assert_eq!(trace.summary.organization_specific_controls, 1);
    assert_eq!(
        trace.summary.evidence_requests, 0,
        "{:?}",
        trace.evidence_requests
    );
    assert!(trace.is_consistent());

    let software = trace
        .risks
        .iter()
        .find(|risk| risk.risk_id == "R-SD-01")
        .expect("software delivery sample");
    assert_eq!(software.domain, "software_delivery");
    assert_eq!(software.band, RiskBand::Critical);
    assert_eq!(software.residual_band, Some(RiskBand::Medium));
    let change = software
        .controls
        .iter()
        .find(|control| control.control_id == "A.8.32")
        .expect("change management control");
    assert_eq!(change.applicability, "applicable");
    assert_eq!(change.assurance_stage, "operating");
    assert_eq!(change.policy.as_deref(), Some("SECURITY.md"));
    assert_eq!(
        change.procedure.as_deref(),
        Some(".github/workflows/release.yml")
    );
    assert!(
        change
            .evidence_reference
            .as_deref()
            .is_some_and(|reference| reference.starts_with("evidence://restricted/"))
    );

    let reverse = trace
        .controls
        .iter()
        .find(|control| control.control_id == "A.8.32")
        .expect("change management control in reverse trace");
    assert_eq!(reverse.status, TraceStatus::Traced);
    assert_eq!(reverse.policy.as_deref(), Some("SECURITY.md"));
    assert_eq!(reverse.linked_risks.len(), 1);
    assert_eq!(reverse.linked_risks[0].risk_id, "R-SD-01");
}

#[test]
fn the_organization_specific_control_is_visible_in_both_directions() {
    let register = register();
    let statement = statement(&register);
    let trace = trace_register(&register, &statement, Utc::now());

    let data = trace
        .risks
        .iter()
        .find(|risk| risk.risk_id == "R-DH-01")
        .expect("data handling sample");
    assert!(
        data.controls
            .iter()
            .any(|control| control.control_id == "ORG-AI-01" && control.organization_specific)
    );

    let reverse = trace
        .controls
        .iter()
        .find(|control| control.control_id == "ORG-AI-01")
        .expect("organization control in reverse trace");
    assert!(reverse.organization_specific);
    assert_eq!(reverse.linked_risks[0].risk_id, "R-DH-01");
    assert_eq!(reverse.applicability, "applicable");
}

#[test]
fn a_missing_evidence_reference_is_requested_in_both_directions() {
    let mut register = register();
    register.risks[0].control_links[0].evidence_reference = None;
    let statement = statement(&register);
    let trace = trace_register(&register, &statement, Utc::now());

    let software = trace
        .risks
        .iter()
        .find(|risk| risk.risk_id == "R-SD-01")
        .expect("software delivery sample");
    assert_eq!(software.status, TraceStatus::EvidenceRequested);
    assert!(software.evidence_requests.iter().any(|request| {
        request.risk_id.as_deref() == Some("R-SD-01")
            && request.control_id.as_deref() == Some("A.8.32")
            && request.field.ends_with("evidence_reference")
    }));

    let reverse = trace
        .controls
        .iter()
        .find(|control| control.control_id == "A.8.32")
        .expect("change management control in reverse trace");
    assert_eq!(reverse.status, TraceStatus::EvidenceRequested);
    assert!(reverse.evidence_reference.is_none());
    assert!(trace.summary.evidence_requests > 0);
    assert_eq!(trace.summary.risks_traced, 2);
}

#[test]
fn a_control_the_soa_excludes_cannot_be_selected_by_a_treatment() {
    let register = register();
    let mut statement = statement(&register);
    let entry = statement
        .entries
        .iter_mut()
        .find(|entry| entry.control_id == "A.5.19")
        .expect("supplier control");
    entry.applicability = SoaApplicability::NotApplicable;
    entry.justification = "No dependency beyond the contracted recovery objective.".to_string();

    let trace = trace_register(&register, &statement, Utc::now());
    let operations = trace
        .risks
        .iter()
        .find(|risk| risk.risk_id == "R-OPS-01")
        .expect("operations sample");
    assert_eq!(operations.status, TraceStatus::EvidenceRequested);
    assert!(operations.evidence_requests.iter().any(|request| {
        request.field.contains("A.5.19") && request.reason.contains("not applicable")
    }));

    let reverse = trace
        .controls
        .iter()
        .find(|control| control.control_id == "A.5.19")
        .expect("supplier control in reverse trace");
    assert_eq!(reverse.status, TraceStatus::NotApplicable);
}

#[test]
fn a_selected_control_missing_from_the_catalog_is_requested_not_invented() {
    let register = register();
    let mut statement = statement(&register);
    statement
        .entries
        .retain(|entry| entry.control_id != "A.8.32");

    let trace = trace_register(&register, &statement, Utc::now());
    let software = trace
        .risks
        .iter()
        .find(|risk| risk.risk_id == "R-SD-01")
        .expect("software delivery sample");
    assert!(software.evidence_requests.iter().any(|request| {
        request.control_id.as_deref() == Some("A.8.32") && request.field.ends_with(".catalog")
    }));
    assert!(
        !software
            .controls
            .iter()
            .any(|control| control.control_id == "A.8.32")
    );
    assert!(trace.is_consistent());
}

#[test]
fn an_undetermined_control_stays_an_open_decision() {
    let register = register();
    let mut statement = statement(&register);
    let entry = statement
        .entries
        .iter_mut()
        .find(|entry| entry.control_id == "A.5.33")
        .expect("records control");
    entry.applicability = SoaApplicability::Undetermined;
    entry.justification = "Applicability requires a decision.".to_string();

    let trace = trace_register(&register, &statement, Utc::now());
    let reverse = trace
        .controls
        .iter()
        .find(|control| control.control_id == "A.5.33")
        .expect("records control in reverse trace");
    assert_eq!(reverse.status, TraceStatus::EvidenceRequested);
    assert!(
        reverse
            .evidence_requests
            .iter()
            .any(|request| request.field.ends_with("applicability"))
    );
}
