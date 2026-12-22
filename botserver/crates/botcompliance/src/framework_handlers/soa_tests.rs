use super::*;
use chrono::Utc;

fn db_risk() -> DbRisk {
    DbRisk {
        id: Uuid::new_v4(),
        assessment_id: Uuid::new_v4(),
        title: "Unauthorised access".to_string(),
        description: Some("Credential stuffing".to_string()),
        category: "security".to_string(),
        likelihood_score: 4,
        impact_score: 5,
        risk_score: 20,
        risk_level: "high".to_string(),
        current_controls: serde_json::json!(["A.5.15", " A.8.2 ", 7, ""]),
        treatment_strategy: "mitigate".to_string(),
        status: "in_progress".to_string(),
        owner_id: Some(Uuid::new_v4()),
        due_date: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[test]
fn control_ids_are_read_from_an_array_and_trimmed() {
    let ids = control_ids_from_json(&serde_json::json!(["A.5.15", " A.8.2 ", "", 7]));
    assert_eq!(ids, vec!["A.5.15".to_string(), "A.8.2".to_string()]);
}

#[test]
fn control_ids_are_read_from_objects_when_the_ui_saved_them() {
    let ids = control_ids_from_json(&serde_json::json!([
        { "control_id": "A.5.15" },
        { "id": " A.8.2 " },
        { "label": "ignored" }
    ]));
    assert_eq!(ids, vec!["A.5.15".to_string(), "A.8.2".to_string()]);
}

#[test]
fn a_single_control_id_string_is_accepted() {
    let ids = control_ids_from_json(&serde_json::json!("A.8.15"));
    assert_eq!(ids, vec!["A.8.15".to_string()]);
}

#[test]
fn a_non_text_control_payload_is_ignored() {
    assert!(control_ids_from_json(&serde_json::json!({ "control": "A.5.1" })).is_empty());
    assert!(control_ids_from_json(&serde_json::json!(null)).is_empty());
}

#[test]
fn a_db_risk_is_normalized_into_the_register_shape() {
    let row = db_risk();
    let id = row.id;
    let risk = risk_from_db(row);
    assert_eq!(risk.id, id.to_string());
    assert_eq!(risk.treatment, TreatmentStrategy::Mitigate);
    assert_eq!(risk.lifecycle, RiskLifecycle::InProgress);
    assert_eq!(risk.inherent_score(), 20);
    assert_eq!(risk.inherent_level(), "critical");
    assert_eq!(risk.current_controls.len(), 2);
    assert!(risk
        .validate()
        .iter()
        .all(|defect| defect.field != "likelihood_score"));
}

#[test]
fn out_of_range_scores_are_clamped_before_validation() {
    let mut row = db_risk();
    row.likelihood_score = 9;
    row.impact_score = -2;
    let risk = risk_from_db(row);
    assert_eq!(risk.likelihood_score, 5);
    assert_eq!(risk.impact_score, 1);
}

#[test]
fn unknown_enum_values_fall_back_to_safe_defaults() {
    let mut row = db_risk();
    row.treatment_strategy = "ignore".to_string();
    row.status = "unknown_state".to_string();
    let risk = risk_from_db(row);
    assert_eq!(risk.treatment, TreatmentStrategy::Mitigate);
    assert_eq!(risk.lifecycle, RiskLifecycle::Open);
}

#[test]
fn csv_values_with_separators_are_quoted_and_escaped() {
    assert_eq!(csv_escape("plain"), "plain");
    assert_eq!(csv_escape("=1"), "'=1");
    assert_eq!(csv_escape("a,b"), "\"a,b\"");
    assert_eq!(csv_escape("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_escape("line\nbreak"), "\"line\nbreak\"");
}
