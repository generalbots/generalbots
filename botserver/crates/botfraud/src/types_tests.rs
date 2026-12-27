//! Wire types of the fraud surface.

use chrono::{TimeZone, Utc};
use serde_json::json;
use uuid::Uuid;

use super::{
    BlocklistRequest, CreateRuleRequest, FraudAssessmentRequest, FraudAssessmentResult,
    FraudEvent, FraudRule, FraudStats, ReviewDecisionRequest, VelocityCheck, VelocityResult,
};

#[test]
fn an_assessment_request_defaults_the_branch() {
    let request: FraudAssessmentRequest = serde_json::from_value(json!({
        "event_type": "payment",
        "entity_type": "order",
        "entity_id": Uuid::nil(),
        "details": { "amount": 500 },
    }))
    .expect("parses");
    assert_eq!(request.branch_id, None);
    assert_eq!(request.details["amount"], 500);

    let explicit: FraudAssessmentRequest = serde_json::from_value(json!({
        "event_type": "payment",
        "entity_type": "order",
        "entity_id": Uuid::nil(),
        "details": {},
        "branch_id": "00000000-0000-0000-0000-000000000001",
    }))
    .expect("parses");
    assert_eq!(
        explicit.branch_id,
        Some(Uuid::from_u128(1))
    );
}

#[test]
fn an_assessment_result_round_trips() {
    let result = FraudAssessmentResult {
        risk_score: 85,
        risk_level: "critical".to_string(),
        action_taken: "block".to_string(),
        triggered_rules: vec!["blocklist_match".to_string()],
        ml_score: None,
    };
    let value = serde_json::to_value(&result).expect("serializes");
    assert_eq!(value["risk_score"], 85);
    assert_eq!(value["ml_score"], serde_json::Value::Null);
    let back: FraudAssessmentResult = serde_json::from_value(value).expect("deserializes");
    assert_eq!(back.triggered_rules, vec!["blocklist_match".to_string()]);
    assert_eq!(back.action_taken, "block");
}

#[test]
fn a_rule_round_trips_with_its_condition() {
    let rule = FraudRule {
        id: Uuid::from_u128(2),
        branch_id: Uuid::nil(),
        name: "large amount".to_string(),
        description: Some("amount above the threshold".to_string()),
        rule_type: "threshold".to_string(),
        condition_json: json!({ "field": "amount", "op": ">", "value": 1000 }),
        action: "review".to_string(),
        severity: "high".to_string(),
        is_active: true,
        created_at: Utc.with_ymd_and_hms(2026, 2, 3, 4, 5, 6).single().expect("time"),
    };
    let value = serde_json::to_value(&rule).expect("serializes");
    let back: FraudRule = serde_json::from_value(value).expect("deserializes");
    assert_eq!(back.condition_json["op"], ">");
    assert_eq!(back.severity, "high");
    assert!(back.is_active);
    assert_eq!(back.created_at, rule.created_at);
}

#[test]
fn stats_default_to_zero() {
    let stats = FraudStats::default();
    assert_eq!(stats.total_events, 0);
    assert_eq!(stats.blocked_count, 0);
    assert_eq!(stats.flagged_count, 0);
    assert_eq!(stats.reviewed_count, 0);
    assert_eq!(stats.high_risk_count, 0);
    assert_eq!(stats.rules_active, 0);
    let value = serde_json::to_value(&stats).expect("serializes");
    assert_eq!(value["total_events"], 0);
}

#[test]
fn a_velocity_result_reports_the_comparison() {
    let result = VelocityResult {
        current_count: 12,
        threshold: 10,
        exceeded: true,
    };
    let value = serde_json::to_value(&result).expect("serializes");
    assert_eq!(value["current_count"], 12);
    assert_eq!(value["exceeded"], true);
}

#[test]
fn a_velocity_check_carries_its_window() {
    let check = VelocityCheck {
        identifier: "device-abc123".to_string(),
        identifier_type: "ip".to_string(),
        event_type: "login".to_string(),
        threshold: 10,
        window_minutes: 60,
    };
    let back: VelocityCheck =
        serde_json::from_value(serde_json::to_value(&check).expect("serializes")).expect("parses");
    assert_eq!(back.window_minutes, 60);
    assert_eq!(back.identifier_type, "ip");
}

#[test]
fn rule_request_accepts_the_builder_payload_and_legacy_aliases() {
    let request: CreateRuleRequest = serde_json::from_value(json!({
        "name": "High amount",
        "condition": { "field": "amount", "op": ">", "value": 5000 },
        "action": "review",
        "priority": "high",
        "enabled": true,
        "rule_type": "threshold"
    }))
    .expect("builder payload parses");
    assert_eq!(request.severity, "high");
    assert_eq!(request.rule_type, "threshold");
    assert_eq!(request.condition["op"], ">");

    let legacy: CreateRuleRequest = serde_json::from_value(json!({
        "name": "Legacy",
        "condition": "amount > 10",
        "action": "flag"
    }))
    .expect("legacy defaults parse");
    assert_eq!(legacy.severity, "medium");
    assert_eq!(legacy.rule_type, "custom");
}

#[test]
fn blocklist_request_accepts_canonical_and_legacy_wire_names() {
    let canonical: BlocklistRequest = serde_json::from_value(json!({
        "block_type": "email",
        "block_value": "blocked@fraud.invalid",
        "reason": "sample"
    }))
    .expect("canonical parses");
    assert_eq!(canonical.block_type, "email");
    assert_eq!(canonical.block_value, "blocked@fraud.invalid");

    let legacy: BlocklistRequest = serde_json::from_value(json!({
        "type": "ip",
        "value": "198.51.100.23"
    }))
    .expect("legacy parses");
    assert_eq!(legacy.block_type, "ip");
    assert_eq!(legacy.block_value, "198.51.100.23");
    assert!(legacy.expires_in_hours.is_none());
}

#[test]
fn review_request_and_event_review_fields_serialize() {
    let review: ReviewDecisionRequest = serde_json::from_value(json!({
        "decision": "dismiss",
        "reason": "Verified with the customer",
        "base_revision": 0
    }))
    .expect("review parses");
    assert_eq!(review.decision, "dismiss");
    assert_eq!(review.base_revision, Some(0));

    let event: FraudEvent = serde_json::from_value(json!({
        "id": Uuid::nil(),
        "branch_id": Uuid::nil(),
        "event_type": "transaction",
        "entity_type": "transaction",
        "entity_id": Uuid::nil(),
        "risk_score": 90,
        "risk_level": "critical",
        "triggered_rules": ["High-value transaction"],
        "ml_score": null,
        "action_taken": "block",
        "details": {},
        "created_at": "2026-12-26T10:00:00Z"
    }))
    .expect("event defaults parse");
    assert_eq!(event.review_decision, None);
    assert_eq!(event.review_revision, 0);
    assert!(!event.false_positive);

    let stats = serde_json::from_value::<FraudStats>(json!({
        "total_events": 3,
        "blocked_count": 1,
        "flagged_count": 1,
        "reviewed_count": 1,
        "high_risk_count": 1,
        "rules_active": 3,
        "false_positive_count": 1,
        "pending_review_count": 2
    }))
    .expect("stats parse");
    assert_eq!(stats.false_positive_count, 1);
    assert_eq!(stats.pending_review_count, 2);
}
