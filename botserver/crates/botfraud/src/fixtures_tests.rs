//! Offline contract checks for the deterministic Fraud sample fixture.

use std::collections::HashSet;

use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::rules::evaluate_rule;
use crate::types::{FraudAssessmentRequest, FraudRule};

fn rule_from(spec: (&str, &str, Value, &str, &str)) -> FraudRule {
    FraudRule {
        id: Uuid::new_v4(),
        branch_id: crate::schema::SAMPLE_BRANCH_ID,
        name: spec.0.to_string(),
        description: None,
        rule_type: spec.1.to_string(),
        condition_json: spec.2,
        action: spec.3.to_string(),
        severity: spec.4.to_string(),
        is_active: true,
        created_at: Utc::now(),
    }
}

fn request(details: Value) -> FraudAssessmentRequest {
    FraudAssessmentRequest {
        event_type: "transaction".to_string(),
        entity_type: "transaction".to_string(),
        entity_id: Uuid::new_v4(),
        details,
        branch_id: None,
    }
}

#[test]
fn fixture_ids_are_deterministic_unique_and_non_nil() {
    let mut ids = vec![
        RULE_HIGH_AMOUNT_ID,
        RULE_COUNTRY_ID,
        RULE_EMAIL_ID,
        BLOCK_EMAIL_ID,
        BLOCK_IP_ID,
        TX_LOW_ID,
        TX_MEDIUM_ID,
        TX_HIGH_ID,
        TX_FALSE_POSITIVE_ID,
        EVENT_MEDIUM_ID,
        EVENT_HIGH_ID,
        EVENT_FALSE_POSITIVE_ID,
    ];
    let total = ids.len();
    let unique: HashSet<Uuid> = ids.drain(..).collect();
    assert_eq!(unique.len(), total);
    assert!(unique.iter().all(|id| !id.is_nil()));
    assert!(!crate::schema::SAMPLE_BRANCH_ID.is_nil());
    assert!(!SAMPLE_USER_ID.is_nil());
}

#[test]
fn fixture_covers_rules_blocklist_risk_levels_queue_and_false_positive() {
    assert_eq!(RULES.len(), 3);
    assert_eq!(BLOCKLIST.len(), 2);
    assert_eq!(TRANSACTIONS.len(), 4);
    assert_eq!(EVENTS.len(), 3);

    let levels: HashSet<&str> = TRANSACTIONS.iter().map(|tx| tx.risk_level).collect();
    assert!(levels.contains("low"));
    assert!(levels.contains("medium"));
    assert!(levels.contains("high") || levels.contains("critical"));
    assert!(TRANSACTIONS.iter().any(|tx| tx.false_positive));
    assert!(TRANSACTIONS.iter().all(|tx| ["approved", "review", "blocked"].contains(&tx.status)));

    let pending = EVENTS
        .iter()
        .filter(|event| event.review_decision.is_none())
        .count();
    assert_eq!(pending, 2, "queue must have pending signals");
    let dismissed = EVENTS
        .iter()
        .find(|event| event.review_decision == Some("dismiss"))
        .expect("false-positive decision fixture");
    assert!(dismissed.false_positive);
    assert_eq!(dismissed.review_revision, 1);
    assert!(dismissed.review_reason.is_some_and(|reason| !reason.trim().is_empty()));
    assert!(EVENTS.iter().any(|event| event.action_taken == "block"));
}

#[test]
fn fixture_values_use_reserved_domains_and_documentation_addresses() {
    let mut text = String::new();
    for spec in BLOCKLIST {
        text.push_str(spec.block_value);
        text.push(' ');
    }
    for spec in RULES {
        text.push_str(spec.condition);
        text.push(' ');
    }
    for spec in EVENTS {
        text.push_str(spec.details);
        text.push(' ');
    }
    assert!(text.contains("@fraud.invalid"));
    assert!(text.contains("198.51.100.23"));
    assert!(!text.contains("@gmail."));
    assert!(!text.contains("@hotmail."));
}

#[test]
fn fixture_rules_score_low_medium_and_high_details() {
    let rules: Vec<FraudRule> = fixture_rules_for_tests().into_iter().map(rule_from).collect();
    let details = fixture_details_for_tests();
    let low = details.iter().find(|(name, _)| *name == "low").expect("low").1.clone();
    let medium = details.iter().find(|(name, _)| *name == "medium").expect("medium").1.clone();
    let high = details.iter().find(|(name, _)| *name == "high").expect("high").1.clone();

    assert!(!rules.iter().any(|rule| evaluate_rule(rule, &request(low.clone()))));
    let medium_hits: Vec<&FraudRule> = rules
        .iter()
        .filter(|rule| evaluate_rule(rule, &request(medium.clone())))
        .collect();
    assert_eq!(medium_hits.len(), 1);
    assert_eq!(medium_hits[0].name, "Suspicious country");

    let high_hits: Vec<&FraudRule> = rules
        .iter()
        .filter(|rule| evaluate_rule(rule, &request(high)))
        .collect();
    assert_eq!(high_hits.len(), 3);
    assert!(high_hits.iter().any(|rule| rule.action == "block"));
}

#[test]
fn fixture_event_details_and_triggered_rules_match_scoring_specs() {
    let medium = EVENTS.iter().find(|event| event.id == EVENT_MEDIUM_ID).expect("medium event");
    let details = parse_json(medium.details).expect("valid json");
    assert_eq!(details["country"], json!("XX"));
    assert_eq!(medium.action_taken, "flag");
    assert_eq!(medium.triggered.len(), 1);
}
