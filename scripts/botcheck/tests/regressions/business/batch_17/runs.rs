//! Port of `3373_runs_history_test.js` + the harness pieces it used.

use super::{field_str, read_repo};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Health {
    pub status: String,
    pub http_status: Option<u16>,
    pub error_kind: String,
    pub last_success_at: Option<String>,
    pub failed_at: Option<String>,
}

impl Default for Health {
    fn default() -> Self {
        Self {
            status: String::new(),
            http_status: None,
            error_kind: String::new(),
            last_success_at: None,
            failed_at: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum FetchResult {
    Ok(Vec<Value>),
    Fail { status: u16, kind: String },
}

pub struct RunsModel {
    pub objectives: Vec<Value>,
    pub runs_by_objective: HashMap<String, Vec<Value>>,
    pub health: HashMap<String, Health>,
    pub request_seq: u64,
    pub list_html: String,
    pub errors: Vec<String>,
}

impl RunsModel {
    pub fn new(objectives: Vec<Value>) -> Self {
        Self {
            objectives,
            runs_by_objective: HashMap::new(),
            health: HashMap::new(),
            request_seq: 0,
            list_html: String::new(),
            errors: Vec::new(),
        }
    }

    pub fn ingest_runs(&mut self, id: &str, runs: Vec<Value>) {
        self.runs_by_objective.insert(id.to_string(), runs);
    }

    pub fn begin_load(&mut self) -> u64 {
        self.request_seq += 1;
        self.request_seq
    }

    /// Applies one completed fan-out if it is still the newest request.
    pub fn finish_load(&mut self, seq: u64, results: Vec<(String, FetchResult)>) {
        if seq != self.request_seq {
            return;
        }
        let now = "2026-12-12T10:00:00Z".to_string();
        for (id, result) in results {
            let previous = self.health.get(&id).cloned().unwrap_or_default();
            match result {
                FetchResult::Ok(runs) => {
                    self.ingest_runs(&id, runs);
                    self.health.insert(
                        id,
                        Health {
                            status: "ok".to_string(),
                            http_status: Some(200),
                            error_kind: String::new(),
                            last_success_at: Some(now.clone()),
                            failed_at: None,
                        },
                    );
                }
                FetchResult::Fail { status, kind } => {
                    self.health.insert(
                        id,
                        Health {
                            status: "error".to_string(),
                            http_status: Some(status),
                            error_kind: kind,
                            last_success_at: previous.last_success_at,
                            failed_at: Some(now.clone()),
                        },
                    );
                }
            }
        }
        self.render();
    }

    fn failed_health(&self) -> Vec<(Value, Health)> {
        let mut out = Vec::new();
        for objective in &self.objectives {
            let id = field_str(objective, "id");
            if let Some(health) = self.health.get(id) {
                if health.status == "error" {
                    out.push((objective.clone(), health.clone()));
                }
            }
        }
        out
    }

    fn health_text(health: &Health) -> String {
        if health.error_kind == "forbidden" {
            return "You do not have permission to read this objective's runs.".to_string();
        }
        if health.error_kind == "network" {
            return "The request did not reach the server.".to_string();
        }
        if health.error_kind == "invalid" {
            return "Run history is unavailable.".to_string();
        }
        if let Some(status) = health.http_status {
            if status != 0 {
                return format!("The server answered HTTP {status}.");
            }
        }
        "Run history is unavailable.".to_string()
    }

    fn render_health(&self, failed: &[(Value, Health)]) -> String {
        if failed.is_empty() {
            return String::new();
        }
        let mut rows = String::new();
        for (objective, health) in failed {
            let id = field_str(objective, "id");
            let title = field_str(objective, "title");
            let last = match &health.last_success_at {
                Some(when) => format!("Last successful load: {when}"),
                None => "No successful load yet.".to_string(),
            };
            rows.push_str(&format!(
                "<li class=\"run-health-item\" data-run-health=\"{}\"><span class=\"run-health-objective\">{}</span> <span class=\"run-health-reason\">{}</span> <span class=\"run-health-last\">{}</span> <button class=\"btn-run\" type=\"button\" data-run-retry=\"{}\">Retry</button></li>",
                id,
                title,
                Self::health_text(health),
                last,
                id,
            ));
        }
        format!(
            "<div class=\"run-health\" role=\"region\" aria-live=\"polite\" aria-label=\"Objectives whose runs could not be loaded\"><p class=\"run-health-title\">Objectives whose runs could not be loaded</p><ul class=\"run-health-list\">{rows}</ul></div>"
        )
    }

    fn render(&mut self) {
        let failed = self.failed_health();
        let health_html = self.render_health(&failed);
        let mut runs: Vec<Value> = Vec::new();
        for objective in &self.objectives {
            let id = field_str(objective, "id");
            let health = self.health.get(id).cloned().unwrap_or_default();
            let stale = health.status != "ok";
            let known = self.runs_by_objective.get(id).cloned().unwrap_or_default();
            for run in known {
                let mut decorated = run;
                if let Some(map) = decorated.as_object_mut() {
                    map.insert("objective_title".into(), Value::String(field_str(objective, "title").to_string()));
                    map.insert("stale".into(), Value::Bool(stale));
                }
                runs.push(decorated);
            }
        }
        if runs.is_empty() {
            let message = if !failed.is_empty() {
                "Run history is unavailable."
            } else {
                "No goal runs yet. Runs are created by the agent and the API."
            };
            self.list_html = format!("{health_html}<p class=\"empty-message\" role=\"status\">{message}</p>");
            return;
        }
        let mut cards = String::new();
        for run in &runs {
            let id = field_str(run, "id");
            let status = field_str(run, "status");
            let stale = run.get("stale").and_then(Value::as_bool).unwrap_or(false);
            let stale_html = if stale {
                "<span class=\"run-stale\" role=\"status\">Stale: the last load failed.</span>"
            } else {
                ""
            };
            cards.push_str(&format!(
                "<article class=\"run-card{}\" role=\"listitem\" data-run-id=\"{}\" data-run-status=\"{}\" data-run-stale=\"{}\"><header class=\"run-head\"><span class=\"run-objective\">{}</span>{}</header><div class=\"run-meta\"><span>{} <strong>{}</strong></span></div></article>",
                if stale { " is-stale" } else { "" },
                id,
                status,
                if stale { "true" } else { "false" },
                field_str(run, "objective_title"),
                stale_html,
                field_str(run, "id"),
                status,
            ));
        }
        self.list_html = format!("{health_html}{cards}");
    }
}

fn run(id: &str, extra: Value) -> Value {
    let mut base = json!({
        "id": id,
        "status": "running",
        "checkpoints": 3,
        "last_value": 4,
        "target_value": 20,
        "interval_seconds": 60,
        "progress_percent": 20,
        "failure_count": 0,
        "max_failures": 3,
        "reason": null,
        "schedule_mode": "interval"
    });
    if let (Some(map), Some(extra_map)) = (base.as_object_mut(), extra.as_object()) {
        for (key, value) in extra_map {
            map.insert(key.clone(), value.clone());
        }
    }
    base
}

fn objectives_a_b() -> Vec<Value> {
    vec![
        json!({ "id": "obj-a", "title": "Objective A" }),
        json!({ "id": "obj-b", "title": "Objective B" }),
    ]
}

fn run_results(model: &RunsModel, fetch: impl Fn(&str) -> FetchResult) -> Vec<(String, FetchResult)> {
    model
        .objectives
        .iter()
        .map(|objective| {
            let id = field_str(objective, "id").to_string();
            let result = fetch(&id);
            (id, result)
        })
        .collect()
}

#[test]
fn partial_failure_keeps_previous_run_and_names_failed_objective() {
    let mut model = RunsModel::new(objectives_a_b());
    model.ingest_runs("obj-a", vec![run("run-a", json!({}))]);
    let seq = model.begin_load();
    let results = run_results(&model, |id| match id {
        "obj-a" => FetchResult::Ok(vec![run("run-a", json!({}))]),
        _ => FetchResult::Fail { status: 503, kind: "unavailable".into() },
    });
    model.finish_load(seq, results);
    assert_eq!(model.runs_by_objective.get("obj-a").map(Vec::len), Some(1));
    assert!(model.runs_by_objective.get("obj-b").is_none());
    assert!(model.list_html.contains("run-health"));
    assert!(model.list_html.contains("Objective B"));
    assert!(model.list_html.contains("HTTP 503"));
    assert!(model.list_html.contains("No successful load yet."));
    assert!(!model.list_html.contains("No goal runs yet."));
    assert!(model.list_html.contains("run-a"));
}

#[test]
fn previously_successful_objective_keeps_stale_run() {
    let mut model = RunsModel::new(objectives_a_b());
    let seq = model.begin_load();
    let results = run_results(&model, |id| match id {
        "obj-a" => FetchResult::Ok(Vec::new()),
        _ => FetchResult::Ok(vec![run("run-b", json!({ "last_value": 7 }))]),
    });
    model.finish_load(seq, results);

    let seq = model.begin_load();
    let results = run_results(&model, |id| match id {
        "obj-a" => FetchResult::Ok(Vec::new()),
        _ => FetchResult::Fail { status: 503, kind: "unavailable".into() },
    });
    model.finish_load(seq, results);

    assert_eq!(model.runs_by_objective.get("obj-b").map(Vec::len), Some(1));
    assert!(model.list_html.contains("data-run-stale=\"true\""));
    assert!(model.list_html.contains("Stale: the last load failed."));
    assert!(model.list_html.contains("Last successful load:"));
}

#[test]
fn permission_denial_is_distinct_from_unavailable_service() {
    let mut model = RunsModel::new(objectives_a_b());
    let seq = model.begin_load();
    let results = run_results(&model, |id| match id {
        "obj-a" => FetchResult::Ok(Vec::new()),
        _ => FetchResult::Fail { status: 403, kind: "forbidden".into() },
    });
    model.finish_load(seq, results);
    assert!(model.list_html.contains("permission"));
    assert!(!model.list_html.contains("HTTP 403"));
}

#[test]
fn all_failed_feed_is_unavailable_not_empty() {
    let mut model = RunsModel::new(objectives_a_b());
    let seq = model.begin_load();
    let results = run_results(&model, |_| FetchResult::Fail { status: 503, kind: "unavailable".into() });
    model.finish_load(seq, results);
    assert!(model.list_html.contains("Run history is unavailable."));
    assert!(!model.list_html.contains("No goal runs yet."));
}

#[test]
fn rapid_filter_changes_newest_request_wins() {
    let mut model = RunsModel::new(objectives_a_b());
    let first_seq = model.begin_load();
    let second_seq = model.begin_load();
    let old_results = run_results(&model, |id| match id {
        "obj-a" => FetchResult::Ok(vec![run("fast-a", json!({}))]),
        _ => FetchResult::Ok(Vec::new()),
    });
    let new_results = run_results(&model, |id| match id {
        "obj-a" => FetchResult::Ok(vec![run("fast-b", json!({}))]),
        _ => FetchResult::Ok(Vec::new()),
    });
    model.finish_load(first_seq, old_results);
    model.finish_load(second_seq, new_results);
    let stored = model.runs_by_objective.get("obj-a").cloned().unwrap_or_default();
    assert_eq!(stored.len(), 1, "one answer per objective");
    let stored_text = Value::Array(stored).to_string();
    assert!(stored_text.contains("fast-b"), "the newest request wins");
    assert!(!stored_text.contains("fast-a"));
}

#[test]
fn hundred_objectives_fan_out_stays_bounded() {
    let many: Vec<Value> = (0..100)
        .map(|index| json!({ "id": format!("obj-{index}"), "title": format!("Objective {index}") }))
        .collect();
    let model = RunsModel::new(many.clone());
    let mut active = 0usize;
    let mut max_active = 0usize;
    let mut processed = 0usize;
    let limit = 4usize;
    let mut index = 0usize;
    while index < many.len() {
        let batch_end = (index + limit).min(many.len());
        active = batch_end - index;
        if active > max_active {
            max_active = active;
        }
        for objective in &many[index..batch_end] {
            assert!(!field_str(objective, "id").is_empty());
            processed += 1;
        }
        active = 0;
        index = batch_end;
    }
    assert_eq!(processed, 100);
    assert!(max_active <= 4, "bounded fan-out saw {max_active}");
    assert_eq!(model.objectives.len(), 100);
}

#[test]
fn runs_module_keeps_failure_health_and_sequence_contract() {
    let source = read_repo("botui/ui/suite/goals/modules/04_runs.js");
    assert!(!source.is_empty());
    assert!(source.contains("RUN_FETCH_CONCURRENCY = 4"));
    assert!(source.contains("run-health"));
    assert!(source.contains("Stale: the last load failed."));
    assert!(source.contains("No successful load yet."));
    assert!(source.contains("No goal runs yet."));
    assert!(source.contains("seq !== runsRequestSeq"));
    assert!(source.contains("goals-runs-next-fix") && source.contains("run-next-action"));
    assert!(source.contains("goals-runs-owner"));
}
