use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
}

fn evidence(edition: &str, start: NaiveDate, end: NaiveDate) -> EvidenceSample {
    EvidenceSample {
        reference: format!("EVID-{edition}"),
        edition: edition.to_string(),
        period_start: start,
        period_end: end,
    }
}

fn valid_program() -> AuditProgram {
    AuditProgram {
        id: "PROG-2027".to_string(),
        organization: "Example Org".to_string(),
        edition_boundary: "cloud and desktop".to_string(),
        scope: "information security management system".to_string(),
        period_start: date(2027, 1, 1),
        period_end: date(2027, 12, 31),
        criteria: vec!["ISO/IEC 27001:2022".to_string()],
        risk_links: vec![AuditRiskLink {
            risk_id: "R-001".to_string(),
            rationale: "access control risk".to_string(),
        }],
        audits: vec![AuditPlan {
            id: "AUD-2027-01".to_string(),
            scope: "access control".to_string(),
            criteria: vec!["Annex A 5.15".to_string()],
            sample: AuditSample {
                population: "joiner and leaver records".to_string(),
                method: "risk-based sample".to_string(),
                sample_size: 25,
                evidence: vec![
                    evidence("cloud", date(2027, 1, 1), date(2027, 3, 31)),
                    evidence("desktop", date(2027, 4, 1), date(2027, 6, 30)),
                ],
            },
            planned_start: date(2027, 7, 1),
            planned_end: date(2027, 7, 31),
            lead_auditor_role: "internal audit lead".to_string(),
            independence: ReviewerIndependence {
                auditor_roles: vec!["internal audit".to_string()],
                audited_roles: vec!["identity operations".to_string()],
                independence_confirmed: true,
                conflict_declaration_ref: None,
            },
            status: AuditStatus::Planned,
        }],
        minimum_editions: 2,
        minimum_periods: 2,
    }
}

#[test]
fn a_complete_program_is_valid() {
    assert!(valid_program().is_valid());
}

#[test]
fn scope_criteria_and_risk_basis_are_required() {
    let mut program = valid_program();
    program.scope = "   ".to_string();
    program.criteria.clear();
    program.risk_links.clear();
    let defects = program.validate();
    assert!(defects.iter().any(|defect| defect.field == "scope"));
    assert!(defects.iter().any(|defect| defect.field == "criteria"));
    assert!(defects.iter().any(|defect| defect.field == "risk_links"));
}

#[test]
fn sample_must_cover_different_editions_and_periods() {
    let mut program = valid_program();
    let audit = &mut program.audits[0];
    audit.sample.evidence = vec![evidence("cloud", date(2027, 1, 1), date(2027, 3, 31))];
    let defects = program.validate();
    assert!(defects
        .iter()
        .any(|defect| defect.field == "sample.editions"));
    assert!(defects
        .iter()
        .any(|defect| defect.field == "sample.periods"));
}

#[test]
fn auditor_roles_must_not_overlap_the_audited_area() {
    let mut program = valid_program();
    let independence = &mut program.audits[0].independence;
    independence.audited_roles = vec!["Internal Audit".to_string()];
    let defects = program.validate();
    assert!(defects.iter().any(|defect| defect.field == "independence"));
}

#[test]
fn audit_dates_must_fit_inside_the_program_period() {
    let mut program = valid_program();
    program.audits[0].planned_end = date(2028, 1, 15);
    let defects = program.validate();
    assert!(defects
        .iter()
        .any(|defect| defect.message.contains("inside the program period")));
}

#[test]
fn a_reviewer_must_confirm_independence_before_the_audit() {
    let mut program = valid_program();
    program.audits[0].independence.independence_confirmed = false;
    let defects = program.validate();
    assert!(defects
        .iter()
        .any(|defect| defect.field == "independence_confirmed"));
}
