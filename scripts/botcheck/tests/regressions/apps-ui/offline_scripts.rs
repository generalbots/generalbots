//! Offline Rust botcheck regression for issue #4459 (first half).
//!
//! Executes the shipped Vibe project API helper, database cell edit guard,
//! deployment completion modules and standalone Canvas sanitizer sources in
//! QuickJS/source contracts. No Node, Python, browser, server or external test
//! file is executed.

#[path = "../apps-ui/shared_support/issue_4459_api_db.rs"]
mod api_db;

#[path = "../apps-ui/shared_support/issue_4459_deploy.rs"]
mod deploy;

#[path = "../apps-ui/shared_support/issue_4459_regressions.rs"]
mod regressions;

use rquickjs::{Context, Runtime};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

const API_HELPERS_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/agents/01_api_helpers.js");
const DB_CONTEXT_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/dialog-db/01_context.js");
const DB_GRID_EDIT_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/dialog-db/04_grid_edit.js");
const DEPLOY_COMPLETION_JS: &str =
    include_str!("../../../../../botui/ui/suite/vibe/dialog-deploy/04_completion.js");
const DEPLOY_ACTIONS_JS: &str =
    include_str!("../../../../../botui/ui/suite/vibe/dialog-deploy/03_actions.js");
const CANVAS_LOAD_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/canvas/04_load_save_init.js");
const CANVAS_CHAT_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/canvas/05_chat_llm.js");
const RUN_STATE_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/run/01_state.js");
const RUN_RENDER_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/run/02_render.js");
const RUN_POLLING_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/run/03_polling.js");
const RUN_TRANSPORT_JS: &str = include_str!("../../../../../botui/ui/suite/vibe/run/04_transport.js");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn run_quickjs(harness: &str, sources: &[(&str, &str)], scenario: &str) -> Value {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(harness)
            .map_err(|error| format!("load harness: {error}"))?;
        for (name, source) in sources {
            ctx.eval::<(), _>(*source)
                .map_err(|error| format!("load {name}: {error}"))?;
        }
        ctx.eval::<(), _>(scenario)
            .map_err(|error| format!("run scenario: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        panic!("{error}");
    }
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        assert!(jobs < 20_000, "scenario exceeded its Promise job budget");
        if let Err(error) = runtime.execute_pending_job() {
            panic!("scenario raised an exception in a Promise job: {error}");
        }
        jobs += 1;
    }
    let raw = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .expect("read scenario result");
    assert!(!raw.is_empty(), "scenario did not set __RESULT__");
    serde_json::from_str(&raw).expect("scenario result is JSON")
}

fn failures(result: &Value) -> Vec<String> {
    result
        .get("failures")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn run_quickjs_owned(harness: &str, sources: &[(String, String)], scenario: &str) -> Value {
    let pairs: Vec<(&str, &str)> = sources
        .iter()
        .map(|(name, source)| (name.as_str(), source.as_str()))
        .collect();
    run_quickjs(harness, &pairs, scenario)
}

#[test]
fn source_contracts_preserve_the_four_offline_repairs() {
    let api = read("botui/ui/suite/vibe/agents/01_api_helpers.js");
    for needle in [
        "function vibeApi(path, options)",
        "typeof vibeAuthFetch === \"function\"",
        "typeof fetch === \"function\"",
        "Vibe session transport is unavailable.",
        "malformed: true",
        "network_error: true",
    ] {
        assert!(api.contains(needle), "01_api_helpers.js missing {needle:?}");
    }

    let edit = read("botui/ui/suite/vibe/dialog-db/04_grid_edit.js");
    for needle in [
        "function saveCell(input)",
        "var rawPage = input.dataset.page;",
        "String(rawPage).trim() === \"\"",
        "!isFinite(ctx.page)",
        "Math.floor(ctx.page) !== ctx.page",
        "activeTable(tableName, ctx)",
    ] {
        assert!(edit.contains(needle), "04_grid_edit.js missing {needle:?}");
    }

    let completion = read("botui/ui/suite/vibe/dialog-deploy/04_completion.js");
    for needle in [
        "function waitDeployFinished(runId, attempt, destination)",
        "function resumeDeployment()",
        "function promoteBotProd(destination, runId)",
        "function openAppTab(envName, destination, runId)",
        "M.state.completedRuns",
        "has no stored destination",
    ] {
        assert!(
            completion.contains(needle),
            "04_completion.js missing {needle:?}"
        );
    }
    assert!(
        !completion.contains("M.state.projectId || \"\""),
        "deploy completion must not gate or retarget on the viewed project"
    );

    for (label, source) in [
        ("04_load_save_init.js", CANVAS_LOAD_JS),
        ("05_chat_llm.js", CANVAS_CHAT_JS),
    ] {
        assert!(source.contains("escSvg(item)"), "{label} escapes SVG items");
        assert!(
            source.contains("escSvg(title"),
            "{label} escapes the SVG title"
        );
    }
    assert!(CANVAS_LOAD_JS.contains("normalizeGenerated(parsed)"));
    assert!(CANVAS_LOAD_JS.contains("generated.svg = svgFromZones("));
    assert!(CANVAS_CHAT_JS.contains("zones: parsed.zones || []"));
}

#[test]
fn api_helpers_use_the_real_transport_contract_with_fetch_fallback() {
    let result = run_quickjs(
        api_db::API_HARNESS,
        &[("01_api_helpers.js", API_HELPERS_JS)],
        api_db::API_SCENARIO,
    );
    let bad = failures(&result);
    assert!(bad.is_empty(), "API helper failures: {bad:?}");
}

#[test]
fn db_edit_guard_accepts_rendered_defaults_and_rejects_stale_context() {
    let result = run_quickjs(
        api_db::DB_HARNESS,
        &[
            ("01_context.js", DB_CONTEXT_JS),
            ("04_grid_edit.js", DB_GRID_EDIT_JS),
        ],
        api_db::DB_SCENARIO,
    );
    let bad = failures(&result);
    assert!(bad.is_empty(), "db edit guard failures: {bad:?}");
}

#[test]
fn deploy_completion_is_bound_to_the_run_destination_across_switches() {
    let result = run_quickjs(
        deploy::DEPLOY_HARNESS,
        &[
            ("04_completion.js", DEPLOY_COMPLETION_JS),
            ("03_actions.js", DEPLOY_ACTIONS_JS),
        ],
        deploy::DEPLOY_SCENARIO,
    );
    let bad = failures(&result);
    assert!(bad.is_empty(), "deploy completion failures: {bad:?}");
}

#[test]
fn source_contract_runner_selects_issue_before_reading_fixtures() {
    let contracts = read("scripts/botcheck/src/bin/integration_tools/contracts.rs");
    for needle in [
        "pub fn evaluate_selected(",
        "pub fn evaluate_check(",
        "unreadable fixture",
        "RAN #{current}: {} check(s):",
        "no contract issues selected",
        "missing fixture in a selected check is reported as a failure",
    ] {
        assert!(
            contracts.contains(needle),
            "contract runner missing {needle:?}"
        );
    }
}

#[test]
fn pre_fix_failed_command_is_displayed_as_done_before_the_fix() {
    let fixed: Vec<(String, String)> = [
        ("01_state.js", RUN_STATE_JS),
        ("02_render.js", RUN_RENDER_JS),
        ("03_polling.js", RUN_POLLING_JS),
        ("04_transport.js", RUN_TRANSPORT_JS),
    ]
    .iter()
    .map(|(name, source)| ((*name).to_string(), (*source).to_string()))
    .collect();
    let green = run_quickjs_owned(
        regressions::RUN_DOM_HARNESS,
        &fixed,
        regressions::FAILED_COMMAND_SCENARIO_JS,
    );
    let green_bad = failures(&green);
    assert!(
        green_bad.is_empty(),
        "current failed command status failures: {green_bad:?}"
    );
    let prefix: Vec<(String, String)> = ["01_state.js", "02_render.js", "03_polling.js", "04_transport.js"]
        .iter()
        .map(|name| {
            let path = format!(
                "scripts/botcheck/tests/fixtures/issue_4459/pre_fix_failed_command/{name}"
            );
            ((*name).to_string(), read(&path))
        })
        .collect();
    let red = run_quickjs_owned(
        regressions::RUN_DOM_HARNESS,
        &prefix,
        regressions::FAILED_COMMAND_SCENARIO_JS,
    );
    let bad = failures(&red);
    assert!(
        bad.iter()
            .any(|label| label == "failed task is failed, never done"),
        "pre-fix failed command must render as done: {bad:?}"
    );
}
