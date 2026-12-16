use super::support::{contains, order, read, suite};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone)]
struct Health {
    status: String,
    http_status: u16,
    error_kind: String,
}

enum RunsBody {
    Value(Value),
    RejectJson,
}

struct RunsVm {
    objectives: Vec<Value>,
    runs_by_objective: HashMap<String, Vec<Value>>,
    health: HashMap<String, Health>,
    html: String,
    calls: usize,
    objectives_fetch: Value,
    reject_json: bool,
}

impl RunsVm {
    fn new(objectives: Vec<Value>, objectives_fetch: Value, reject_json: bool) -> Self {
        Self {
            objectives,
            runs_by_objective: HashMap::new(),
            health: HashMap::new(),
            html: String::new(),
            calls: 0,
            objectives_fetch,
            reject_json,
        }
    }

    fn ingest_runs(&mut self, id: &str, runs: Vec<Value>) {
        self.runs_by_objective.insert(id.to_string(), runs);
    }

    fn next_body(&self, script: &dyn Fn(usize) -> RunsBody) -> RunsBody {
        if self.reject_json {
            return RunsBody::RejectJson;
        }
        script(self.calls)
    }

    fn load_goal_runs(&mut self, script: &dyn Fn(usize) -> RunsBody) {
        let objectives: Vec<Value> = if !self.objectives.is_empty() {
            self.objectives.clone()
        } else {
            let payload = self.objectives_fetch.clone();
            if let Some(list) = payload.as_array() {
                list.clone()
            } else if let Some(list) = payload.get("objectives").and_then(|v| v.as_array()) {
                list.clone()
            } else {
                self.html = "<p class=\"empty-message\" role=\"status\">Could not load goal runs. <button class=\"btn-runs\" type=\"button\" onclick=\"loadGoalRuns()\">Retry</button></p>".into();
                return;
            }
        };
        if objectives.is_empty() {
            self.html = "<p class=\"empty-message\" role=\"status\">No goal runs yet. Runs are created by the agent and the API.</p>".into();
            return;
        }
        for objective in &objectives {
            let id = objective["id"].as_str().unwrap_or("").to_string();
            self.calls += 1;
            let (ok, runs, kind) = match self.next_body(script) {
                RunsBody::RejectJson => (false, Vec::new(), "invalid".to_string()),
                RunsBody::Value(payload) => {
                    if let Some(list) = payload.as_array() {
                        (true, list.clone(), String::new())
                    } else if let Some(list) = payload.get("runs").and_then(|v| v.as_array()) {
                        (true, list.clone(), String::new())
                    } else {
                        (false, Vec::new(), "invalid".to_string())
                    }
                }
            };
            if ok {
                self.ingest_runs(&id, runs);
                self.health.insert(
                    id,
                    Health {
                        status: "ok".into(),
                        http_status: 200,
                        error_kind: String::new(),
                    },
                );
            } else {
                self.health.insert(
                    id,
                    Health {
                        status: "error".into(),
                        http_status: 200,
                        error_kind: kind,
                    },
                );
            }
        }
        let mut decorated = Vec::new();
        let mut failed = Vec::new();
        for objective in &objectives {
            let id = objective["id"].as_str().unwrap_or("");
            let title = objective["title"].as_str().unwrap_or("").to_string();
            let health = self.health.get(id).cloned();
            let is_failed = health
                .as_ref()
                .map(|entry| entry.status != "ok")
                .unwrap_or(false);
            if let Some(entry) = health {
                if entry.status != "ok" {
                    failed.push((id.to_string(), title.clone(), entry));
                }
            }
            if let Some(runs) = self.runs_by_objective.get(id) {
                for run in runs {
                    decorated.push((run.clone(), title.clone(), is_failed));
                }
            }
        }
        self.html = render_goal_runs(&decorated, &failed);
    }
}

fn health_text(entry: &Health) -> String {
    if entry.error_kind == "forbidden" {
        return "You do not have permission to read this objective's runs.".into();
    }
    if entry.error_kind == "network" {
        return "The request did not reach the server.".into();
    }
    if entry.error_kind == "invalid" {
        return "Run history is unavailable.".into();
    }
    if entry.http_status != 0 {
        return format!("The server answered HTTP {}.", entry.http_status);
    }
    "Run history is unavailable.".into()
}

fn render_goal_runs(runs: &[(Value, String, bool)], failed: &[(String, String, Health)]) -> String {
    let mut html = String::new();
    if !failed.is_empty() {
        html.push_str("<div class=\"run-health\" role=\"region\" aria-live=\"polite\"><p class=\"run-health-title\">Objectives whose runs could not be loaded</p><ul class=\"run-health-list\">");
        for (id, title, health) in failed {
            html.push_str(&format!(
                "<li class=\"run-health-item\" data-run-health=\"{id}\"><span class=\"run-health-objective\">{title}</span><span class=\"run-health-reason\">{}</span><button class=\"btn-run\" type=\"button\" data-run-retry=\"{id}\">Retry</button></li>",
                health_text(health)
            ));
        }
        html.push_str("</ul></div>");
    }
    if runs.is_empty() {
        let message = if failed.is_empty() {
            "No goal runs yet. Runs are created by the agent and the API."
        } else {
            "Run history is unavailable."
        };
        html.push_str(&format!(
            "<p class=\"empty-message\" role=\"status\">{message}</p>"
        ));
        return html;
    }
    for (run, objective_title, stale) in runs {
        let id = run["id"].as_str().unwrap_or("");
        let status = run["status"].as_str().unwrap_or("");
        let stale_attr = if *stale { "true" } else { "false" };
        let class = if *stale { "run-card is-stale" } else { "run-card" };
        html.push_str(&format!(
            "<article class=\"{class}\" role=\"listitem\" data-run-id=\"{id}\" data-run-status=\"{status}\" data-run-stale=\"{stale_attr}\">"
        ));
        html.push_str(&format!(
            "<header class=\"run-head\"><span class=\"run-objective\">{objective_title}</span>"
        ));
        if *stale {
            html.push_str("<span class=\"run-stale\" role=\"status\">Stale: the last load failed.</span>");
        }
        html.push_str("</header>");
        let checkpoints = run["checkpoints"].as_u64().unwrap_or(0);
        let interval = run["interval_seconds"].as_u64().unwrap_or(0);
        html.push_str(&format!(
            "<div class=\"run-meta\"><span>Checkpoints <strong>{checkpoints}</strong></span><span>Every <strong>{interval}s</strong></span><span class=\"run-id\">{}</span></div></article>",
            id.chars().take(8).collect::<String>()
        ));
    }
    html
}

fn run(id: &str) -> Value {
    json!({
        "id": id,
        "status": "running",
        "checkpoints": 2,
        "last_value": 3,
        "target_value": 10,
        "progress_percent": 30,
        "interval_seconds": 60,
        "schedule_mode": "interval"
    })
}

#[test]
fn goal_runs_parse_contracts_and_stale_state() {
    let src = suite("goals/modules/04_runs.js");
    let harness = read("botui/ui/suite/goals/tests/3373_3374_harness.js");
    contains(&src, "if (Array.isArray(payload)) return { ok: true, runs: payload };", "legacy array accepted");
    contains(&src, "if (!payload || !Array.isArray(payload.runs))", "documented runs shape required");
    contains(&src, "kind: \"invalid\"", "malformed body is invalid");
    contains(&src, "if (Array.isArray(payload)) return payload;", "objectives legacy array accepted");
    contains(&src, "if (!payload || !Array.isArray(payload.objectives))", "objectives shape required");
    contains(&src, "throw new Error(\"Unexpected objectives payload\");", "malformed objectives fail");
    contains(&src, "renderRunsLoadFailed();", "objective load failure rendered");
    contains(&src, "Could not load goal runs.", "objective load failure copy");
    contains(&src, "Run history is unavailable.", "unavailable copy");
    contains(&src, "No goal runs yet. Runs are created by the agent and the API.", "empty copy");
    contains(&src, "Stale: the last load failed.", "stale copy");
    contains(&src, "data-run-stale=\"${run.stale ? \"true\" : \"false\"}\"", "stale attribute");
    contains(&src, "class=\"run-health\"", "health region");
    contains(&src, "class=\"run-health-item\" data-run-health=", "health item per objective");
    contains(&src, "data-run-retry=", "health retry button");
    contains(&src, "if (entry.errorKind === \"invalid\")", "invalid branch exists");
    order(
        &src,
        "if (entry.errorKind === \"invalid\")",
        "if (entry.httpStatus)",
        "invalid body is not reported as HTTP 200",
    );
    contains(&src, "retryGoalRunsFor", "per-objective retry exported");
    order(&src, "async function loadObjectives()", "async function loadGoalRuns()", "objective loader precedes run loader");
    contains(&harness, "const selected = /<option value=\"([^\"]*)\" selected/.exec(node._html);", "harness mirrors select selected option");

    // 2xx error object -> unavailable health region, never empty state.
    let mut test = RunsVm::new(
        vec![json!({"id":"obj-a","title":"Objective A"})],
        json!([]),
        false,
    );
    test.load_goal_runs(&|_| RunsBody::Value(json!({"error": "backend down"})));
    assert!(test.html.contains("run-health"), "error body has health region");
    assert!(test.html.contains("Objective A"), "failed objective named");
    assert!(test.html.contains("Run history is unavailable."));
    assert!(!test.html.contains("No goal runs yet."), "error body is not empty");
    assert!(!test.html.contains("HTTP 200"), "2xx status is not failure reason");

    // Non-array runs -> failed load.
    let mut test = RunsVm::new(
        vec![json!({"id":"obj-a","title":"Objective A"})],
        json!([]),
        false,
    );
    test.load_goal_runs(&|_| RunsBody::Value(json!({"runs": "not-an-array"})));
    assert!(test.html.contains("run-health"));
    assert!(!test.html.contains("No goal runs yet."));

    // Invalid JSON -> failed load.
    let mut test = RunsVm::new(
        vec![json!({"id":"obj-a","title":"Objective A"})],
        json!([]),
        false,
    );
    test.load_goal_runs(&|_| RunsBody::Value(Value::Null));
    assert!(test.html.contains("Run history is unavailable."));
    assert!(!test.html.contains("No goal runs yet."));

    // Documented empty shape.
    let mut test = RunsVm::new(
        vec![json!({"id":"obj-a","title":"Objective A"})],
        json!([]),
        false,
    );
    test.load_goal_runs(&|_| RunsBody::Value(json!({"runs": []})));
    assert!(test.html.contains("No goal runs yet."));
    assert!(!test.html.contains("run-health"));

    // Legacy top-level array.
    let mut test = RunsVm::new(
        vec![json!({"id":"obj-a","title":"Objective A"})],
        json!([]),
        false,
    );
    test.load_goal_runs(&|_| RunsBody::Value(json!([run("legacy-run")])));
    assert!(test.html.contains("legacy-run"));
    assert!(!test.html.contains("No goal runs yet."));

    // Failure after successful load keeps last known run and marks stale.
    let mut test = RunsVm::new(
        vec![json!({"id":"obj-a","title":"Objective A"})],
        json!([]),
        false,
    );
    test.load_goal_runs(&|call| {
        if call == 1 {
            RunsBody::Value(json!({"runs": [run("kept-run")]}))
        } else {
            RunsBody::Value(json!({"error": "down"}))
        }
    });
    assert_eq!(
        test.runs_by_objective.get("obj-a").map(Vec::len),
        Some(1),
        "first successful load caches the run"
    );
    test.load_goal_runs(&|call| {
        if call == 1 {
            RunsBody::Value(json!({"runs": [run("kept-run")]}))
        } else {
            RunsBody::Value(json!({"error": "down"}))
        }
    });
    assert_eq!(test.runs_by_objective.get("obj-a").map(Vec::len), Some(1));
    assert!(test.html.contains("data-run-stale=\"true\""), "kept run marked stale");
    assert!(test.html.contains("Stale: the last load failed."));
    assert!(test.html.contains("kept-run"));
    assert!(!test.html.contains("No goal runs yet."));

    // Malformed objectives answer fails list load instead of rendering empty.
    let mut test = RunsVm::new(Vec::new(), json!({"error": "objectives down"}), false);
    test.load_goal_runs(&|_| RunsBody::Value(json!({"runs": []})));
    assert!(test.html.contains("Could not load goal runs."));
    assert!(!test.html.contains("No goal runs yet."));

    // The JSON response rejection path is the same invalid-shape failure.
    let mut reject = RunsVm::new(
        vec![json!({"id":"obj-a","title":"Objective A"})],
        json!([]),
        true,
    );
    reject.load_goal_runs(&|_| RunsBody::RejectJson);
    assert!(reject.html.contains("Run history is unavailable."));
    assert!(!reject.html.contains("No goal runs yet."));
}
