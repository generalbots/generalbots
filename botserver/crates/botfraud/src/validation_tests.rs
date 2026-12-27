//! Rejection-path tests for fraud request validation.

use serde_json::json;

use super::*;

#[test]
fn rule_fields_are_trimmed_and_allow_listed() {
    assert!(validate_rule_fields(" High amount ", "threshold", "review", "high").is_ok());
    assert_eq!(
        validate_rule_fields("  ", "threshold", "review", "high"),
        Err("invalid_rule_name")
    );
    assert_eq!(
        validate_rule_fields("x".repeat(201).as_str(), "threshold", "review", "high"),
        Err("invalid_rule_name")
    );
    assert_eq!(
        validate_rule_fields("Rule", "unknown", "review", "high"),
        Err("invalid_rule_type")
    );
    assert_eq!(
        validate_rule_fields("Rule", "threshold", "allow", "high"),
        Err("invalid_rule_action")
    );
    assert_eq!(
        validate_rule_fields("Rule", "threshold", "review", "urgent"),
        Err("invalid_rule_severity")
    );
}

#[test]
fn structured_conditions_normalize_operands() {
    assert_eq!(
        normalize_condition(&json!({ "field": " amount ", "op": ">", "value": "1000" })),
        Ok(json!({ "field": "amount", "op": ">", "value": 1000.0 }))
    );
    assert_eq!(
        normalize_condition(&json!({ "field": "country", "op": "in", "value": ["BR", "AR"] })),
        Ok(json!({ "field": "country", "op": "in", "value": ["BR", "AR"] }))
    );
    assert_eq!(
        normalize_condition(&json!({ "field": "email", "op": "contains", "value": "@fraud.invalid" })),
        Ok(json!({ "field": "email", "op": "contains", "value": "@fraud.invalid" }))
    );
    assert_eq!(
        normalize_condition(&json!({ "field": "country", "op": "==", "value": "BR" })),
        Ok(json!({ "field": "country", "op": "==", "value": "BR" }))
    );
}

#[test]
fn malformed_conditions_are_refused_with_named_errors() {
    let cases = [
        (json!(null), "invalid_condition"),
        (json!(""), "invalid_condition"),
        (json!({}), "invalid_condition_field"),
        (json!({ "field": " ", "op": ">", "value": 1 }), "invalid_condition_field"),
        (json!({ "field": "amount", "op": ">=", "value": 1 }), "invalid_condition_operator"),
        (json!({ "field": "amount", "op": ">", "value": "ten" }), "invalid_condition_value"),
        (json!({ "field": "amount", "op": ">", "value": true }), "invalid_condition_value"),
        (json!({ "field": "country", "op": "in", "value": [] }), "invalid_condition_value"),
        (json!({ "field": "email", "op": "contains", "value": " " }), "invalid_condition_value"),
        (json!({ "field": "country", "op": "==", "value": {} }), "invalid_condition_value"),
    ];
    for (value, expected) in cases {
        assert_eq!(normalize_condition(&value), Err(expected), "input: {value}");
    }
}

#[test]
fn legacy_condition_text_parses_a_single_expression() {
    assert_eq!(
        normalize_condition(&json!("amount > 10000")),
        Ok(json!({ "field": "amount", "op": ">", "value": 10000.0 }))
    );
    assert_eq!(
        normalize_condition(&json!("country in BR, AR")),
        Ok(json!({ "field": "country", "op": "in", "value": ["BR", "AR"] }))
    );
    assert_eq!(
        normalize_condition(&json!("email contains @fraud.invalid")),
        Ok(json!({ "field": "email", "op": "contains", "value": "@fraud.invalid" }))
    );
    assert_eq!(
        normalize_condition(&json!("amount > 10000 AND country != 'BR'")),
        Err("invalid_condition_value")
    );
}

#[test]
fn blocklist_values_and_expiry_are_validated() {
    assert!(validate_blocklist("email", " blocked@example.invalid ", None).is_ok());
    assert!(validate_blocklist("ip", "198.51.100.23", Some(24)).is_ok());
    assert_eq!(
        validate_blocklist("fax", "123", None),
        Err("invalid_block_type")
    );
    assert_eq!(
        validate_blocklist("email", "   ", None),
        Err("invalid_block_value")
    );
    assert_eq!(
        validate_blocklist("email", &"x".repeat(256), None),
        Err("invalid_block_value")
    );
    assert_eq!(
        validate_blocklist("email", "a@b.invalid", Some(0)),
        Err("invalid_expiry")
    );
    assert_eq!(
        validate_blocklist("email", "a@b.invalid", Some(24 * 400)),
        Err("invalid_expiry")
    );
}

#[test]
fn review_decisions_require_a_supported_choice_and_reason() {
    assert!(validate_review("approve", "verified with customer").is_ok());
    assert!(validate_review("block", "confirmed fraud").is_ok());
    assert!(validate_review("dismiss", "false positive").is_ok());
    assert_eq!(validate_review("delete", "reason"), Err("invalid_decision"));
    assert_eq!(validate_review("approve", "   "), Err("reason_required"));
    assert_eq!(
        validate_review("approve", &"x".repeat(2001)),
        Err("reason_too_long")
    );
}

#[test]
fn actions_map_to_transaction_statuses_and_review_outcomes() {
    assert_eq!(transaction_status_for_action("allow"), "approved");
    assert_eq!(transaction_status_for_action("flag"), "review");
    assert_eq!(transaction_status_for_action("review"), "review");
    assert_eq!(transaction_status_for_action("block"), "blocked");
    assert_eq!(review_outcome("approve"), ("approved", false, "allow"));
    assert_eq!(review_outcome("block"), ("blocked", false, "block"));
    assert_eq!(review_outcome("dismiss"), ("approved", true, "allow"));
}

#[test]
fn assessment_payload_validation_rejects_empty_or_non_object_details() {
    assert!(validate_assessment("payment", "transaction", &json!({})).is_ok());
    assert_eq!(
        validate_assessment(" ", "transaction", &json!({})),
        Err("invalid_event_type")
    );
    assert_eq!(
        validate_assessment("payment", "", &json!({})),
        Err("invalid_entity_type")
    );
    assert_eq!(
        validate_assessment("payment", "transaction", &json!([])),
        Err("invalid_details")
    );
}
