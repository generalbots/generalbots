//! Port of `3375_autotask_outcome_test.js`.

use super::{field_str, read_repo};
use serde_json::{json, Value};

pub fn is_measured(checkpoint: &Value) -> bool {
    if !checkpoint.is_object() {
        return false;
    }
    if field_str(checkpoint, "outcome") != "succeeded" {
        return false;
    }
    match checkpoint.get("finished_at") {
        Some(Value::String(value)) if !value.is_empty() => {}
        Some(Value::Bool(true)) => {}
        _ => return false,
    }
    match checkpoint.get("value") {
        None | Some(Value::Null) => return false,
        Some(Value::Number(number)) => match number.as_f64() {
            Some(parsed) => parsed.is_finite(),
            None => false,
        },
        Some(Value::String(text)) => match text.parse::<f64>() {
            Ok(parsed) => parsed.is_finite(),
            Err(_) => false,
        },
        Some(Value::Bool(_)) => true,
        _ => false,
    }
}

pub fn outcome_marker(run_id: &str, slot: u64) -> String {
    format!("goal-run:{run_id}:{slot}")
}

pub fn outcome_applied(notes: &[Value], run_id: &str, slot: u64) -> bool {
    let wanted = outcome_marker(run_id, slot);
    notes.iter().any(|note| match note {
        Value::String(text) => text
            .trim()
            .split_whitespace()
            .next()
            .map(|first| first == wanted)
            .unwrap_or(false),
        _ => false,
    })
}

pub fn select_proposal(checkpoints: &[Value], run_id: &str, notes: &[Value]) -> Option<Value> {
    for checkpoint in checkpoints {
        if !is_measured(checkpoint) {
            continue;
        }
        let source = checkpoint.get("checkin_source");
        let not_applied_source = matches!(source, Some(value) if value.is_null());
        if !not_applied_source {
            continue;
        }
        let slot = match checkpoint.get("slot").and_then(Value::as_u64) {
            Some(value) => value,
            None => continue,
        };
        if !outcome_applied(notes, run_id, slot) {
            return Some(checkpoint.clone());
        }
    }
    None
}

fn measured_fixture() -> Value {
    json!({
        "slot": 3,
        "outcome": "succeeded",
        "finished_at": "2026-12-12T10:00:00Z",
        "value": 3,
        "checkin_source": null
    })
}

fn with(extra: Value) -> Value {
    let mut base = measured_fixture();
    if let (Some(map), Some(extra_map)) = (base.as_object_mut(), extra.as_object()) {
        for (key, value) in extra_map {
            map.insert(key.clone(), value.clone());
        }
    }
    base
}

#[test]
fn measured_checkpoint_rules_and_proposal_selection() {
    let measured = measured_fixture();
    assert!(is_measured(&measured), "finished success with value is measured");
    assert!(!is_measured(&with(json!({ "outcome": "failed" }))));
    assert!(!is_measured(&with(json!({ "finished_at": null }))));
    assert!(!is_measured(&with(json!({ "value": null }))));
    assert!(!is_measured(&with(json!({ "value": "NaN" }))));

    assert!(select_proposal(&[], "run-1", &[]).is_none());
    assert_eq!(select_proposal(&[measured.clone()], "run-1", &[]), Some(measured.clone()));
    let applied = vec![Value::String("goal-run:run-1:3 reviewed".to_string())];
    assert!(select_proposal(&[measured.clone()], "run-1", &applied).is_none());
    let auto = with(json!({ "checkin_source": "auto" }));
    assert!(select_proposal(&[auto], "run-1", &[]).is_none());
    let unmeasured = with(json!({ "value": null }));
    assert!(select_proposal(&[unmeasured], "run-1", &[]).is_none());
    assert_eq!(outcome_marker("run-1", 3), "goal-run:run-1:3");
}

#[test]
fn server_and_client_halves_of_outcome_contract() {
    let automation = read_repo("botserver/src/main_module/routes/goal_runs/automation.rs");
    assert!(automation.contains("body.auto_check_in.unwrap_or(false)"));
    let apply = read_repo("botserver/crates/botanalytics/src/goals/autotask_outcome/apply.rs");
    assert!(apply.contains("pg_advisory_xact_lock"));
    assert!(apply.contains("already_applied"));
    assert!(apply.contains("checkpoint_not_confirmed"));
    assert!(apply.contains("no_measured_value"));
    let reverse = read_repo("botserver/crates/botanalytics/src/goals/autotask_outcome/reverse.rs");
    assert!(reverse.contains("CHECKIN_SOURCE_REVERSAL"));
    let write = read_repo("botserver/crates/botanalytics/src/goals/run_store_write.rs");
    assert!(write.contains("goal-run:{}:{}"));

    let outcome = read_repo("botui/ui/suite/goals/modules/18_autotask_outcome.js");
    assert!(outcome.contains("/tasks?task_id=") && outcome.contains("data-task-id="));
    assert!(outcome.contains("goals-outcome-next-run"));
    assert!(outcome.contains("goals-review-owner"));
    assert!(outcome.contains("No measured change is waiting for review"));
    assert!(outcome.contains("Only the key result or objective owner can confirm this outcome."));
    let runs = read_repo("botui/ui/suite/goals/modules/04_runs.js");
    assert!(runs.contains("goals-runs-next-fix") && runs.contains("run-next-action"));
    assert!(runs.contains("goals-runs-owner"));
    let outcome_model = read_repo("botui/ui/suite/goals/modules/18a_outcome_model.js");
    assert!(outcome_model.contains("function isMeasured"));
    assert!(outcome_model.contains("function selectProposal"));
}
