//! Offline contract tests for the Goals alert chat consumer (#3213).

use super::*;
use serde_json::{json, Value};
use uuid::Uuid;

fn alert(payload: Value) -> PendingAlert {
    PendingAlert {
        id: Uuid::from_u128(0x1),
        owner_id: Uuid::from_u128(0x2),
        bot_id: Uuid::from_u128(0x3),
        code: "goal_key_result_off_track".to_string(),
        rule_kind: "off_track".to_string(),
        objective_id: Some(Uuid::from_u128(0x4)),
        payload,
        objective_title: Some("Grow ARR".to_string()),
        key_result_title: Some("Reach 2M ARR".to_string()),
    }
}

#[test]
fn the_message_names_the_key_result_and_links_the_objective() {
    let (title, status, link) = alert_fields(&alert(json!({ "status": "off_track" })));
    assert_eq!(title, "Reach 2M ARR");
    assert_eq!(status, "off_track");
    assert!(link.starts_with("gb://goal/"), "{link}");
}

#[test]
fn the_objective_title_is_the_fallback_when_a_key_result_has_none() {
    let mut pending = alert(json!({}));
    pending.key_result_title = None;
    let (title, _, _) = alert_fields(&pending);
    assert_eq!(title, "Grow ARR");
}

#[test]
fn the_code_is_the_last_resort_title() {
    let mut pending = alert(json!({}));
    pending.key_result_title = None;
    pending.objective_title = None;
    let (title, _, _) = alert_fields(&pending);
    assert_eq!(title, "goal_key_result_off_track");
}

#[test]
fn pending_query_keeps_in_app_rows_and_is_retry_bounded() {
    assert!(PENDING_ALERTS_SQL.contains("a.state IN ('open', 'acked')"));
    assert!(PENDING_ALERTS_SQL.contains("a.owner_id IS NOT NULL"));
    assert!(PENDING_ALERTS_SQL.contains("chat_delivered_at"));
    assert!(PENDING_ALERTS_SQL.contains("chat_delivery_attempts"));
    assert!(PENDING_ALERTS_SQL.contains("LIMIT $2"));
    assert!(!PENDING_ALERTS_SQL.contains('{'));
    // Delivering to chat never resolves or acks the alert: the in_app row is
    // the one record and its lifecycle stays untouched.
    assert!(!PENDING_ALERTS_SQL.contains("UPDATE"));
    assert!(!MARK_DELIVERED_SQL.contains("state"));
    assert!(!MARK_FAILED_SQL.contains("state"));
}

#[test]
fn delivery_markers_are_additive_inside_the_payload() {
    for sql in [MARK_DELIVERED_SQL, MARK_FAILED_SQL] {
        assert!(sql.contains("jsonb_set"), "{sql}");
        assert!(sql.contains("payload"), "{sql}");
        assert!(sql.contains("WHERE id = $1"), "{sql}");
        assert!(!sql.contains("DELETE"), "never delete an alert: {sql}");
    }
    assert!(MARK_DELIVERED_SQL.contains("chat_delivered_at"));
    assert!(MARK_DELIVERED_SQL.contains("chat_session_id"));
}
