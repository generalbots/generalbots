use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use serde_json::{json, Value};

use super::*;

fn make_adapter(now: Rc<RefCell<f64>>, ttl_ms: Option<f64>) -> RecordingToolAdapter {
    let clock = Rc::clone(&now);
    let clock_fn: Rc<dyn Fn() -> f64> = Rc::new(move || *clock.borrow());
    RecordingToolAdapter::new(AdapterOptions {
        now: Some(clock_fn),
        ttl_ms,
    })
}

fn snapshot_keys(value: &Value) -> Vec<String> {
    let mut keys = BTreeSet::new();
    if let Some(map) = value.as_object() {
        for key in map.keys() {
            keys.insert(key.clone());
        }
    }
    keys.into_iter().collect()
}

#[test]
fn recording_adapter_propose_validation_and_defaults() {
    let now = Rc::new(RefCell::new(1000.0));
    let mut adapter = make_adapter(Rc::clone(&now), None);
    assert_eq!(adapter.propose(None), json!({"ok": false, "reason": "action_required"}));
    assert_eq!(
        adapter.propose(Some(&json!({"action": ""}))),
        json!({"ok": false, "reason": "action_required"})
    );
    assert_eq!(
        adapter.propose(Some(&json!({"action": "send"}))),
        json!({"ok": false, "reason": "target_required"})
    );
    assert_eq!(
        adapter.propose(Some(&json!({"action": "send", "target": null}))),
        json!({"ok": false, "reason": "target_required"})
    );
    assert_eq!(
        adapter.propose(Some(&json!({"action": "send", "target": {"id": 1}}))),
        json!({"ok": false, "reason": "correlation_required"})
    );
    assert_eq!(
        adapter.propose(Some(&json!({
            "action": "send", "target": {"id": 1}, "correlationId": ""
        }))),
        json!({"ok": false, "reason": "correlation_required"})
    );
    let proposed = adapter.propose(Some(&json!({
        "action": "send",
        "target": {"id": "doc-1", "kind": "file"},
        "correlationId": "corr-1",
        "ttlMs": 5000,
        "prompt": "secret prompt",
        "content": "document body",
        "actor": 7,
    })));
    assert_eq!(proposed["ok"], true);
    let proposal = &proposed["proposal"];
    assert_eq!(proposal["id"], "proposal-1");
    assert_eq!(proposal["status"], "proposed");
    assert_eq!(proposal["action"], "send");
    assert_eq!(proposal["target"], json!({"id": "doc-1", "kind": "file"}));
    assert_eq!(proposal["actor"], Value::Null);
    assert_eq!(proposal["approvedTarget"], Value::Null);
    assert_eq!(proposal["approvedActor"], Value::Null);
    assert_eq!(proposal["correlationId"], "corr-1");
    assert_eq!(proposal["expiresAt"], 6000.0);
    assert_eq!(proposal["reviewRequired"], false);
    assert_eq!(
        snapshot_keys(proposal),
        vec![
            "action",
            "actor",
            "approvedActor",
            "approvedTarget",
            "correlationId",
            "expiresAt",
            "id",
            "reviewRequired",
            "status",
            "target"
        ]
    );
    assert!(proposal.get("prompt").is_none());
    assert!(proposal.get("content").is_none());

    let second = adapter.propose(Some(&json!({
        "action": "summarize",
        "target": ["a", "b"],
        "correlationId": "corr-2",
        "actor": "alice",
    })));
    assert_eq!(second["proposal"]["id"], "proposal-2");
    assert_eq!(second["proposal"]["actor"], "alice");
    assert_eq!(second["proposal"]["expiresAt"], 61000.0);
    let audit = adapter.get_audit();
    assert_eq!(audit.len(), 2);
    assert_eq!(audit[0], json!({
        "id": "proposal-1", "status": "proposed", "actor": null, "correlationId": "corr-1"
    }));
    assert_eq!(audit[1], json!({
        "id": "proposal-2", "status": "proposed", "actor": "alice", "correlationId": "corr-2"
    }));
    assert_eq!(adapter.get("missing"), Value::Null);
    let snapshot = adapter.get("proposal-1");
    assert_eq!(snapshot["status"], "proposed");
}

#[test]
fn recording_adapter_approve_flow_target_and_actor_checks() {
    let now = Rc::new(RefCell::new(2000.0));
    let mut adapter = make_adapter(Rc::clone(&now), Some(9000.0));
    let proposed = adapter.propose(Some(&json!({
        "action": "send",
        "target": {"b": [1, 2], "a": "x"},
        "correlationId": "corr-approve",
    })));
    let id = proposed["proposal"]["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(adapter.approve("missing", None), json!({"ok": false, "reason": "unknown"}));
    assert_eq!(
        adapter.approve(&id, Some(&json!({"actor": ""}))),
        json!({"ok": false, "reason": "actor_required"})
    );
    assert_eq!(
        adapter.approve(&id, Some(&json!({"actor": 4}))),
        json!({"ok": false, "reason": "actor_required"})
    );
    assert_eq!(adapter.get(&id)["status"], "proposed");
    let changed = adapter.approve(&id, Some(&json!({
        "actor": "alice",
        "target": {"b": [1, 2], "a": "different"}
    })));
    assert_eq!(changed["ok"], false);
    assert_eq!(changed["reason"], "target_changed");
    assert_eq!(changed["requiresReview"], true);
    assert_eq!(changed["proposal"]["reviewRequired"], true);
    assert_eq!(changed["proposal"]["status"], "proposed");
    let approved = adapter.approve(&id, Some(&json!({
        "actor": "alice",
        "target": {"a": "x", "b": [1, 2]}
    })));
    assert_eq!(approved["ok"], true);
    assert_eq!(approved["proposal"]["status"], "approved");
    assert_eq!(approved["proposal"]["reviewRequired"], false);
    assert_eq!(approved["proposal"]["approvedActor"], "alice");
    assert_eq!(approved["proposal"]["approvedTarget"], json!({"a": "x", "b": [1, 2]}));
    assert_eq!(
        adapter.approve(&id, Some(&json!({"actor": "bob"}))),
        json!({"ok": false, "reason": "already_approved"})
    );
    let audit = adapter.get_audit();
    assert_eq!(audit.last().map(|entry| entry["status"].clone()), Some(json!("approved")));
    assert_eq!(audit.last().map(|entry| entry["actor"].clone()), Some(json!("alice")));

    let second = adapter.propose(Some(&json!({
        "action": "delete", "target": {"id": "o"}, "correlationId": "corr-2"
    })));
    let second_id = second["proposal"]["id"].as_str().unwrap_or_default().to_string();
    let approved_without_target = adapter.approve(&second_id, Some(&json!({"actor": "bob"})));
    assert_eq!(approved_without_target["ok"], true);
    assert_eq!(approved_without_target["proposal"]["approvedTarget"], json!({"id": "o"}));
    assert_eq!(approved_without_target["proposal"]["approvedActor"], "bob");
}

#[test]
fn recording_adapter_decline_expire_and_clock_refresh() {
    let now = Rc::new(RefCell::new(3000.0));
    let mut adapter = make_adapter(Rc::clone(&now), Some(1000.0));
    assert_eq!(adapter.decline("missing", None), json!({"ok": false, "reason": "unknown"}));
    assert_eq!(adapter.expire("missing"), json!({"ok": false, "reason": "unknown"}));
    let first = adapter.propose(Some(&json!({
        "action": "send", "target": {"id": 1}, "correlationId": "c1"
    })));
    let first_id = first["proposal"]["id"].as_str().unwrap_or_default().to_string();
    let declined = adapter.decline(&first_id, Some("bob"));
    assert_eq!(declined["ok"], true);
    assert_eq!(declined["proposal"]["status"], "declined");
    assert_eq!(declined["proposal"]["reviewRequired"], false);
    assert_eq!(adapter.decline(&first_id, Some("bob")), declined);
    assert_eq!(
        adapter.approve(&first_id, Some(&json!({"actor": "bob"}))),
        json!({"ok": false, "reason": "declined"})
    );
    assert_eq!(
        adapter.execute(&first_id, None),
        json!({"ok": false, "reason": "declined"})
    );
    assert_eq!(
        adapter.expire(&first_id)["proposal"]["status"],
        "declined"
    );
    let audit = adapter.get_audit();
    assert_eq!(audit.last().map(|entry| entry["status"].clone()), Some(json!("declined")));
    assert_eq!(audit.last().map(|entry| entry["actor"].clone()), Some(json!("bob")));

    let second = adapter.propose(Some(&json!({
        "action": "send", "target": {"id": 2}, "correlationId": "c2", "ttlMs": 100.0
    })));
    let second_id = second["proposal"]["id"].as_str().unwrap_or_default().to_string();
    *now.borrow_mut() = 3099.0;
    assert_eq!(adapter.get(&second_id)["status"], "proposed");
    *now.borrow_mut() = 3100.0;
    let refreshed = adapter.get(&second_id);
    assert_eq!(refreshed["status"], "expired");
    assert_eq!(refreshed["reviewRequired"], false);
    let audit = adapter.get_audit();
    assert_eq!(audit.last().map(|entry| entry["status"].clone()), Some(json!("expired")));
    assert_eq!(audit.last().map(|entry| entry["actor"].clone()), Some(json!(null)));
    assert_eq!(
        adapter.approve(&second_id, Some(&json!({"actor": "alice"}))),
        json!({"ok": false, "reason": "expired"})
    );
    assert_eq!(
        adapter.decline(&second_id, None),
        json!({"ok": false, "reason": "expired"})
    );
    assert_eq!(
        adapter.execute(&second_id, None),
        json!({"ok": false, "reason": "expired"})
    );

    let third = adapter.propose(Some(&json!({
        "action": "send", "target": {"id": 3}, "correlationId": "c3"
    })));
    let third_id = third["proposal"]["id"].as_str().unwrap_or_default().to_string();
    let expired = adapter.expire(&third_id);
    assert_eq!(expired["ok"], true);
    assert_eq!(expired["proposal"]["status"], "expired");
    let audit_len = adapter.get_audit().len();
    let expired_again = adapter.expire(&third_id);
    assert_eq!(expired_again["proposal"]["status"], "expired");
    assert_eq!(adapter.get_audit().len(), audit_len);
}

#[test]
fn recording_adapter_execute_once_and_mismatch() {
    let now = Rc::new(RefCell::new(4000.0));
    let mut adapter = make_adapter(Rc::clone(&now), Some(5000.0));
    assert_eq!(
        adapter.execute("missing", None),
        json!({"ok": false, "reason": "unknown"})
    );
    let proposed = adapter.propose(Some(&json!({
        "action": "upload",
        "target": {"bucket": "b", "path": "p"},
        "correlationId": "corr-exec",
        "actor": "requester",
    })));
    let id = proposed["proposal"]["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(
        adapter.execute(&id, None),
        json!({"ok": false, "reason": "not_approved"})
    );
    let _ = adapter.approve(&id, Some(&json!({"actor": "approver"})));
    let wrong_target = adapter.execute(&id, Some(&json!({"target": {"bucket": "b", "path": "q"}})));
    assert_eq!(wrong_target["reason"], "target_changed");
    assert_eq!(wrong_target["requiresReview"], true);
    assert_eq!(wrong_target["proposal"]["reviewRequired"], true);
    assert_eq!(wrong_target["proposal"]["status"], "approved");
    assert_eq!(
        adapter.execute(&id, Some(&json!({"actor": "other"}))),
        json!({"ok": false, "reason": "actor_mismatch"})
    );
    *now.borrow_mut() = 4321.0;
    let executed = adapter.execute(&id, Some(&json!({
        "actor": "approver",
        "target": {"path": "p", "bucket": "b"}
    })));
    assert_eq!(executed["ok"], true);
    assert_eq!(executed["status"], "completed");
    assert_eq!(executed["execution"]["id"], id);
    assert_eq!(executed["execution"]["action"], "upload");
    assert_eq!(executed["execution"]["actor"], "approver");
    assert_eq!(executed["execution"]["target"], json!({"bucket": "b", "path": "p"}));
    assert_eq!(executed["execution"]["correlationId"], "corr-exec");
    assert_eq!(executed["execution"]["executedAt"], 4321.0);
    assert_eq!(adapter.get(&id)["status"], "completed");
    assert_eq!(
        adapter.execute(&id, None),
        json!({"ok": false, "reason": "already_completed"})
    );
    assert_eq!(
        adapter.approve(&id, Some(&json!({"actor": "approver"}))),
        json!({"ok": false, "reason": "already_completed"})
    );
    assert_eq!(
        adapter.decline(&id, Some("approver")),
        json!({"ok": false, "reason": "already_completed"})
    );
    assert_eq!(adapter.get_executions(), vec![executed["execution"].clone()]);
    assert_eq!(
        adapter.get_audit().last().map(|entry| entry["status"].clone()),
        Some(json!("completed"))
    );
    let executions = adapter.get_executions();
    assert_eq!(executions.len(), 1);
    let snapshot = adapter.get(&id);
    assert_eq!(snapshot["approvedActor"], "approver");
    assert_eq!(snapshot["approvedTarget"], json!({"bucket": "b", "path": "p"}));
    assert_eq!(snapshot["reviewRequired"], false);
}
