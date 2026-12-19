//! Rust port of botui/ui/suite/goals/tests/3227_autopilot_test.js
//! (state machine, binding, marks, sparse/empty catalogue and lifecycle).

use regex::Regex;
use serde_json::{json, Value};

use super::autopilot_render::{
    render_autopilot_legend, render_kr_autopilot, render_objective_summary, render_run_autopilot,
};
use super::autopilot_runtime::{AutopilotRuntime, RuntimeOptions};
use super::autopilot_state::{autopilot_state, bind_runs};

const OBJ: &str = "11111111-1111-4111-8111-111111111111";

fn run_fixture(id: &str, status: &str, target: i64, extra: Value) -> Value {
    let mut map = match json!({
        "id": id,
        "status": status,
        "target_value": target,
        "failure_count": 0,
        "max_failures": 3,
        "program_ref": "tool:check_sales",
        "reason": null,
        "last_output": null,
        "last_run_at": "2026-12-05T09:00:00Z"
    }) {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    if let Value::Object(extra_map) = extra {
        for (key, value) in extra_map {
            map.insert(key, value);
        }
    }
    Value::Object(map)
}

fn kr(id: &str, title: &str, target: i64) -> Value {
    json!({ "id": id, "title": title, "target_value": target })
}

fn key_results() -> Vec<Value> {
    vec![
        kr("kr-manual", "Manual KR", 100),
        kr("kr-running", "Running KR", 40),
        kr("kr-paused", "Paused KR", 55),
        kr("kr-failed", "Failed KR", 70),
        kr("kr-done", "Done KR", 90),
    ]
}

fn runs() -> Vec<Value> {
    vec![
        run_fixture("run-manual", "stopped", 100, json!({ "reason": "stopped" })),
        run_fixture("run-running", "running", 40, json!({})),
        run_fixture(
            "run-paused",
            "paused",
            55,
            json!({ "reason": "failure_limit", "failure_count": 3 }),
        ),
        run_fixture(
            "run-failed",
            "failed",
            70,
            json!({
                "reason": "program_failed",
                "failure_count": 1,
                "last_output": "tool exited 1"
            }),
        ),
        run_fixture("run-done", "completed", 90, json!({})),
    ]
}

fn prepare_full(runtime: &mut AutopilotRuntime) {
    runtime.app.selected_objective = Some(json!({
        "id": OBJ,
        "key_results": key_results()
    }));
    runtime
        .app
        .runs_by_objective
        .insert(OBJ.to_string(), runs());
    runtime.app.bind_for_objective(None);
}

fn bind_sparse_run(empty_i18n: bool) -> (AutopilotRuntime, Value) {
    let mut runtime = AutopilotRuntime::scenario(RuntimeOptions {
        elements: std::collections::BTreeMap::new(),
        empty_i18n,
    });
    runtime.app.selected_objective = Some(json!({
        "id": OBJ,
        "key_results": [{ "id": "kr-sparse", "title": "Sparse", "target_value": 40 }]
    }));
    runtime.app.runs_by_objective.insert(
        OBJ.to_string(),
        vec![json!({ "id": "run-sparse", "status": "running", "target_value": 40 })],
    );
    runtime.app.bind_for_objective(None);
    (runtime, json!({ "id": "kr-sparse", "target_value": 40 }))
}

fn aria_label(html: &str) -> String {
    let re = match Regex::new(r##"aria-label="([^"]*)""##) {
        Ok(re) => re,
        Err(_) => return String::new(),
    };
    re.captures(html)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_string())
        .unwrap_or_default()
}

#[test]
fn every_api_status_maps_to_one_state() {
    let expected = [
        ("running", "running"),
        ("paused", "paused"),
        ("failed", "failed"),
        ("completed", "done"),
        ("stopped", "manual"),
    ];
    for (api, state) in expected {
        let info = autopilot_state(Some(&json!({ "status": api })));
        assert_eq!(info.state, state, "{api} maps to {state}");
        assert_eq!(info.warning, "", "{api} is a known status");
        assert_eq!(info.raw_status, api);
    }
}

#[test]
fn missing_and_unknown_status_degrade_to_manual_with_warning() {
    let mut runtime = AutopilotRuntime::scenario(RuntimeOptions::default());
    assert_eq!(autopilot_state(None).state, "manual");
    assert_eq!(autopilot_state(Some(&json!({}))).state, "manual");
    assert_eq!(autopilot_state(Some(&json!({ "status": "" }))).state, "manual");
    let unknown = autopilot_state(Some(&json!({ "id": "run-x", "status": "warming_up" })));
    assert_eq!(unknown.state, "manual");
    assert_eq!(unknown.raw_status, "warming_up");
    assert!(unknown.warning.starts_with("unknown_status"));

    runtime.app.selected_objective = Some(json!({
        "id": OBJ,
        "key_results": [{ "id": "kr-x", "target_value": 10 }]
    }));
    runtime
        .app
        .runs_by_objective
        .insert(OBJ.to_string(), vec![run_fixture("run-x", "warming_up", 10, json!({}))]);
    runtime.app.bind_for_objective(None);
    let html = render_kr_autopilot(&mut runtime.app, &json!({ "id": "kr-x", "target_value": 10 }));
    assert!(html.contains("Unknown run status: warming_up"));
    assert!(runtime
        .app
        .console_warnings
        .iter()
        .any(|line| line.contains("unknown_status")));
}

#[test]
fn derived_failure_limit_state_wins_over_engine_status() {
    let failed = autopilot_state(Some(&json!({
        "id": "run-fl",
        "status": "paused",
        "autopilot_state": "failed",
        "reason": "failure_limit"
    })));
    assert_eq!(failed.state, "failed");
    assert_eq!(failed.raw_status, "paused");
    assert_eq!(failed.warning, "");
    let unknown_derived = autopilot_state(Some(&json!({
        "status": "paused",
        "autopilot_state": "warming_up"
    })));
    assert_eq!(unknown_derived.state, "paused");
}

#[test]
fn binding_is_provable_and_explicit_ids_win() {
    let bound = bind_runs(&key_results(), &runs());
    let running = bound.get("kr-running").map(|b| b.run.get("id").and_then(Value::as_str));
    assert_eq!(running, Some(Some("run-running")));
    assert_eq!(
        bound.get("kr-manual").and_then(|b| b.run.get("id")).and_then(Value::as_str),
        Some("run-manual")
    );
    assert_eq!(
        bound.get("kr-done").and_then(|b| b.run.get("id")).and_then(Value::as_str),
        Some("run-done")
    );
    assert_eq!(
        bound.get("kr-paused").and_then(|b| b.run.get("id")).and_then(Value::as_str),
        Some("run-paused")
    );
    assert_eq!(
        bound.get("kr-failed").and_then(|b| b.run.get("id")).and_then(Value::as_str),
        Some("run-failed")
    );

    let twins = vec![
        json!({ "id": "a", "target_value": 100 }),
        json!({ "id": "b", "target_value": 100 }),
    ];
    let ambiguous = bind_runs(&twins, &[run_fixture("r", "running", 100, json!({}))]);
    assert!(ambiguous.is_empty(), "an ambiguous target never claims a state");

    let explicit = bind_runs(
        &[kr("kr-manual", "Manual KR", 100), kr("kr-running", "Running KR", 40)],
        &[run_fixture(
            "explicit",
            "running",
            999,
            json!({ "key_result_id": "kr-manual" }),
        )],
    );
    assert_eq!(
        explicit.get("kr-manual").and_then(|b| b.run.get("id")).and_then(Value::as_str),
        Some("explicit")
    );
    assert_eq!(
        explicit.get("kr-manual").map(|b| b.strategy.as_str()),
        Some("id")
    );
    let runtime = AutopilotRuntime::scenario(RuntimeOptions::default());
    let explicit_run = explicit
        .get("kr-manual")
        .map(|b| b.run.clone())
        .unwrap_or(Value::Null);
    assert!(runtime.app.run_matches_key_result(&explicit_run, "kr-manual"));
}

#[test]
fn key_result_without_run_is_manual_and_labelled() {
    let mut runtime = AutopilotRuntime::scenario(RuntimeOptions::default());
    prepare_full(&mut runtime);
    let manual_kr = kr("kr-manual", "Manual KR", 100);
    let manual = render_kr_autopilot(&mut runtime.app, &manual_kr);
    assert_eq!(
        runtime
            .app
            .autopilot_for_kr("kr-manual")
            .and_then(|b| b.run.get("status"))
            .and_then(Value::as_str),
        Some("stopped")
    );
    assert!(manual.contains(r#"data-autopilot-state="manual""#));
    assert!(manual.contains(">Manual<"));

    let running_kr = kr("kr-running", "Running KR", 40);
    let running = render_kr_autopilot(&mut runtime.app, &running_kr);
    assert!(running.contains(r#"data-autopilot-state="running""#));
    assert!(running.contains(">Running<"));
    assert!(running.contains(r#"aria-label="Autopilot: Running"#));
    assert!(running.contains("Open in the Runs tab"));

    let failed_kr = kr("kr-failed", "Failed KR", 70);
    let failed = render_kr_autopilot(&mut runtime.app, &failed_kr);
    assert!(failed.contains(r#"data-autopilot-state="failed""#));
    assert!(failed.contains("Last output: tool exited 1"));
    assert!(failed.contains("Failures: 1 of 3"));

    let empty = render_kr_autopilot(
        &mut runtime.app,
        &json!({ "id": "kr-never-run", "target_value": 1234 }),
    );
    assert!(empty.contains(r#"data-autopilot-state="manual""#));
    assert!(!empty.contains(">Running<"));
}

#[test]
fn run_badge_and_objective_summary_spell_every_state() {
    let mut runtime = AutopilotRuntime::scenario(RuntimeOptions::default());
    prepare_full(&mut runtime);
    let all_runs = runs();
    let failed = render_run_autopilot(&runtime.app, &all_runs[3]);
    assert!(failed.contains(r#"data-autopilot-state="failed""#));
    assert!(failed.contains(">Failed<"));
    assert!(failed.contains("API status: failed"));
    assert!(failed.contains("Last output: tool exited 1"));
    let paused = render_run_autopilot(&runtime.app, &all_runs[2]);
    assert!(paused.contains("Paused after repeated failures"));
    let summary = render_objective_summary(&runtime.app, OBJ);
    assert!(summary.contains(r#"data-autopilot-summary="11111111-1111-4111-8111-111111111111""#));
    assert!(summary.contains("Autopilot"));
    assert!(summary.contains("Autopilot: Manual 1, Running 1, Paused 1, Failed 1, Done 1"));
}

#[test]
fn sparse_run_still_has_an_accessible_name() {
    let (mut runtime, sparse_kr) = bind_sparse_run(false);
    let html = render_kr_autopilot(&mut runtime.app, &sparse_kr);
    let name = aria_label(&html);
    assert!(!name.trim().is_empty(), "aria-label is never empty for a sparse run");
    assert!(name.contains("Autopilot: Running"));
    assert!(name.contains("Open in the Runs tab"));
    assert!(html.contains(">Running<"));
    assert!(html.contains(r#"data-autopilot-state="running""#));
}

#[test]
fn empty_catalogue_still_names_the_badge_and_legend() {
    let (mut runtime, sparse_kr) = bind_sparse_run(true);
    let html = render_kr_autopilot(&mut runtime.app, &sparse_kr);
    let name = aria_label(&html);
    assert!(!name.trim().is_empty(), "an empty catalogue never empties the name");
    assert!(name.contains("Autopilot: Running"));
    assert!(name.contains("Open in the Runs tab"));
    assert!(html.contains(">Running<"));
    let legend = render_autopilot_legend(&runtime.app);
    assert!(legend.contains(">Running<"));
}

#[test]
fn dispose_clears_the_polling_timer_once() {
    let mut runtime = AutopilotRuntime::scenario(RuntimeOptions::default());
    assert_eq!(runtime.timers.intervals.len(), 1, "the module polls once on load");
    let id = runtime.timers.intervals[0].id;
    assert_eq!(runtime.timers.intervals[0].ms, 8000);
    assert!(runtime.is_polling());
    runtime.dispose();
    assert_eq!(runtime.timers.cleared, vec![id]);
    assert!(!runtime.is_polling());
    runtime.dispose();
    assert_eq!(runtime.timers.cleared, vec![id], "a second dispose is a no-op");
}

#[test]
fn window_close_stops_polling_only_for_this_window() {
    let mut runtime = AutopilotRuntime::scenario(RuntimeOptions::default());
    let id = runtime.timers.intervals[0].id;
    runtime.dispatch_window_close("some-other-app");
    assert!(runtime.is_polling(), "another app closing does not stop the Goals poll");
    runtime.dispatch_window_close("");
    assert!(!runtime.is_polling(), "closing the Goals window stops the poll");
    assert_eq!(runtime.timers.cleared, vec![id]);
}
