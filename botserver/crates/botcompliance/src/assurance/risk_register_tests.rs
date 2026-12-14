use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("test date is valid")
}

fn valid_risk() -> RiskRecord {
    RiskRecord {
        id: "R-001".to_string(),
        title: "Unauthorised access".to_string(),
        description: Some("Credential stuffing".to_string()),
        category: "security".to_string(),
        likelihood_score: 4,
        impact_score: 5,
        risk_score: Some(20),
        treatment: TreatmentStrategy::Mitigate,
        lifecycle: RiskLifecycle::InProgress,
        owner: Some("CISO".to_string()),
        due_date: Some(date(2027, 3, 31)),
        current_controls: vec!["A.5.15".to_string()],
    }
}

fn register(risks: Vec<RiskRecord>) -> RiskRegister {
    RiskRegister {
        organization: "Example Org".to_string(),
        framework: "ISO/IEC 27001:2022".to_string(),
        risks,
    }
}

#[test]
fn a_complete_risk_is_valid() {
    assert!(valid_risk().validate().is_empty());
}

#[test]
fn scores_are_bounded_and_the_derived_score_must_agree() {
    let mut risk = valid_risk();
    risk.likelihood_score = 6;
    risk.impact_score = 0;
    risk.risk_score = Some(3);
    let defects = risk.validate();
    assert!(defects.iter().any(|d| d.field == "likelihood_score"));
    assert!(defects.iter().any(|d| d.field == "impact_score"));
    assert!(defects.iter().any(|d| d.field == "risk_score"));
}

#[test]
fn an_open_risk_needs_an_owner_and_a_due_date() {
    let mut risk = valid_risk();
    risk.owner = Some("   ".to_string());
    risk.due_date = None;
    let defects = risk.validate();
    assert!(defects.iter().any(|d| d.field == "owner"));
    assert!(defects.iter().any(|d| d.field == "due_date"));
}

#[test]
fn an_accepted_risk_needs_a_rationale() {
    let mut risk = valid_risk();
    risk.lifecycle = RiskLifecycle::Accepted;
    risk.description = Some(String::new());
    let defects = risk.validate();
    assert!(defects
        .iter()
        .any(|d| d.field == "description" && d.message.contains("rationale")));
}

#[test]
fn a_closed_risk_does_not_need_a_live_due_date_or_owner() {
    let mut risk = valid_risk();
    risk.lifecycle = RiskLifecycle::Closed;
    risk.owner = None;
    risk.due_date = None;
    assert!(risk.validate().is_empty());
}

#[test]
fn duplicate_ids_are_rejected_at_register_level() {
    let register = register(vec![valid_risk(), valid_risk()]);
    let defects = register.validate();
    assert!(defects
        .iter()
        .any(|d| d.field == "id" && d.message.contains("unique")));
}

#[test]
fn risk_level_is_derived_from_the_score() {
    let mut risk = valid_risk();
    risk.likelihood_score = 2;
    risk.impact_score = 2;
    risk.risk_score = None;
    assert_eq!(risk.inherent_level(), "low");

    risk.likelihood_score = 5;
    risk.impact_score = 5;
    assert_eq!(risk.inherent_level(), "critical");
}

#[test]
fn the_shipped_example_register_is_valid() {
    let raw = include_str!("../../schemas/risk-register.example.json");
    let parsed: RiskRegister = serde_json::from_str(raw).expect("example register parses");
    assert!(parsed.is_valid(), "{:?}", parsed.validate());
    assert_eq!(parsed.risks.len(), 3);
}

#[test]
fn optional_fields_are_omitted_from_the_export() {
    let mut risk = valid_risk();
    risk.lifecycle = RiskLifecycle::Closed;
    risk.description = None;
    risk.risk_score = None;
    risk.owner = None;
    risk.due_date = None;
    let value = serde_json::to_value(&risk).expect("risk serializes");
    for optional in ["description", "risk_score", "owner", "due_date"] {
        assert!(
            value.get(optional).is_none(),
            "{optional} must be absent, not null, in the export"
        );
    }
}
