mod dom_harness;
mod scenarios;

use rquickjs::{Context, Runtime};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_JOBS: usize = 40_000;
const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn repo_root() -> Result<PathBuf, String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    if root.join("botui/ui/suite/plan/plan.html").is_file() {
        return Ok(root);
    }
    Err(format!(
        "cannot resolve repository root from {}",
        manifest.display()
    ))
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    fs::read_to_string(root.join(relative))
        .map_err(|error| format!("cannot read {relative}: {error}"))
}

fn plan_module_paths(html: &str) -> Result<Vec<String>, String> {
    let pattern = r#"<script src="/suite/plan/modules/([^"]+)"></script>"#;
    let regex = regex::Regex::new(pattern).map_err(|error| format!("bad module regex: {error}"))?;
    let mut paths = Vec::new();
    for captures in regex.captures_iter(html) {
        let name = match captures.get(1) {
            Some(value) => value.as_str(),
            None => continue,
        };
        paths.push(format!("botui/ui/suite/plan/modules/{name}"));
    }
    if paths.is_empty() {
        return Err("plan.html lists no plan modules".to_string());
    }
    Ok(paths)
}

fn read_module(root: &Path, relative: &str) -> String {
    match read(root, relative) {
        Ok(source) => source,
        Err(error) => {
            assert!(false, "{error}");
            String::new()
        }
    }
}

fn require_text(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing {needle:?}");
}

fn require_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected {needle:?}");
}

#[test]
fn issue_4485_mounted_plan_desktop_windows_and_states() {
    let root = match repo_root() {
        Ok(root) => root,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let html = match read(&root, "botui/ui/suite/plan/plan.html") {
        Ok(source) => source,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let module_paths = match plan_module_paths(&html) {
        Ok(paths) => paths,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let mut modules = Vec::new();
    for path in &module_paths {
        match read(&root, path) {
            Ok(source) => modules.push(source),
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        }
    }

    require_text(&html, "id=\"plan-server-state\" role=\"status\" aria-live=\"polite\"", "server status host");
    let order = |needle: &str| html.find(needle);
    match (
        order("plan/modules/03_editor_actions.js"),
        order("plan/modules/03c_server_state.js"),
        order("plan/modules/04_boot.js"),
        order("plan/modules/05a_new_task_draft.js"),
        order("plan/modules/07_empty_state.js"),
    ) {
        (Some(editor), Some(server), Some(boot), Some(draft), Some(empty)) => {
            assert!(editor < server && server < boot && boot < draft && draft < empty,
                "plan modules load in bootstrap order");
        }
        _ => assert!(false, "plan module script order is incomplete"),
    }
    let boot = read_module(&root, "botui/ui/suite/plan/modules/04_boot.js");
    let draft = read_module(&root, "botui/ui/suite/plan/modules/05a_new_task_draft.js");
    let empty = read_module(&root, "botui/ui/suite/plan/modules/07_empty_state.js");
    let helpers = read_module(&root, "botui/ui/suite/plan/modules/01_state_helpers.js");
    require_text(&boot, "function scheduleBoot()", "late mount scheduler");
    require_text(&boot, "document.currentScript", "late mount detection");
    require_text(&boot, "document.readyState === \"loading\"", "direct open lifecycle");
    require_absent(&boot, "dispatchEvent", "no synthetic DOMContentLoaded dispatch");
    require_absent(&draft, "DOMContentLoaded", "draft toolbar wiring runs from bootstrap");
    require_text(&draft, "wireNewTaskDraftToolbar", "draft toolbar export");
    require_absent(&empty, "DOMContentLoaded", "empty state renders from bootstrap");
    require_text(&empty, "app.scheduleBoot()", "empty module finishes bootstrap");
    require_text(&empty, "plan-server-unavailable", "server unavailable copy key");
    require_text(&empty, "plan-empty-saved-body", "saved empty copy key");
    require_text(&helpers, "__gbPlanRuntime", "per-window instance runtime");
    require_text(&helpers, "app._modules", "module initialization guards");

    for locale in LOCALES {
        let path = format!("botlib/locales/{locale}/apps.ftl");
        let catalog = match read(&root, &path) {
            Ok(source) => source,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        for key in [
            "plan-empty-title",
            "plan-empty-body",
            "plan-empty-saved-body",
            "plan-empty-unreadable-title",
            "plan-empty-unreadable-body",
            "plan-empty-retry",
            "plan-empty-reset",
            "plan-empty-reset-confirm",
            "plan-server-unavailable",
            "plan-server-retry",
        ] {
            let prefix = format!("{key} = ");
            assert!(
                catalog.lines().any(|line| line.starts_with(&prefix) && line.len() > prefix.len()),
                "{locale} is missing {key}"
            );
        }
    }

    let mini_dom = match read(&root, "botui/tests/lib/mini_dom.js") {
        Ok(source) => source,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            assert!(false, "quickjs runtime: {error}");
            return;
        }
    };
    runtime.set_memory_limit(128 * 1024 * 1024);
    let context = match Context::full(&runtime) {
        Ok(context) => context,
        Err(error) => {
            assert!(false, "quickjs context: {error}");
            return;
        }
    };
    let html_json = match serde_json::to_string(&html) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "serialize plan html: {error}");
            return;
        }
    };
    let modules_json = match serde_json::to_string(&modules) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "serialize plan modules: {error}");
            return;
        }
    };
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>("var module = { exports: {} }; var exports = module.exports;")
            .map_err(|error| format!("init module shim: {error}"))?;
        ctx.eval::<(), _>(mini_dom.as_str())
            .map_err(|error| format!("load mini_dom.js: {error}"))?;
        ctx.eval::<(), _>("var createDocument = module.exports.createDocument;")
            .map_err(|error| format!("read createDocument: {error}"))?;
        ctx.eval::<(), _>(dom_harness::HARNESS)
            .map_err(|error| format!("load DOM harness: {error}"))?;
        let data = format!(
            "globalThis.__PLAN_HTML__ = {html_json}; globalThis.__PLAN_MODULES__ = {modules_json};"
        );
        ctx.eval::<(), _>(data.as_str())
            .map_err(|error| format!("load plan sources: {error}"))?;
        ctx.eval::<(), _>(scenarios::SCENARIOS)
            .map_err(|error| format!("load scenarios: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        assert!(false, "{error}");
        return;
    }
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        if jobs >= MAX_JOBS {
            assert!(false, "scenario exceeded its Promise job budget");
            return;
        }
        if runtime.execute_pending_job().is_err() {
            assert!(false, "scenario raised an exception in a Promise job");
            return;
        }
        jobs += 1;
    }
    let raw = context.with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"));
    let raw = match raw {
        Ok(raw) => raw,
        Err(error) => {
            assert!(false, "read scenario result: {error}");
            return;
        }
    };
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "scenario did not report a JSON result: {error} ({raw})");
            return;
        }
    };
    let passed = parsed.get("pass").and_then(Value::as_u64).unwrap_or(0);
    let failed = parsed.get("fail").and_then(Value::as_u64).unwrap_or(0);
    let failures: Vec<String> = parsed
        .get("failed")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    assert!(
        failed == 0 && passed >= 4,
        "passed={passed} failed={failed} failures={failures:?}"
    );
}
