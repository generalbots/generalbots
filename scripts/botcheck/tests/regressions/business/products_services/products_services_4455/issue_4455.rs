use rquickjs::{Context, Runtime};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_JOBS: usize = 20_000;

fn repo_root() -> Result<PathBuf, String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    if root.join("botui/ui/suite/vibe/run/01_state.js").is_file() {
        return Ok(root);
    }
    Err(format!(
        "cannot resolve repository root from {}",
        manifest.display()
    ))
}

fn read_source<'a>(root: &Path, relative: &'a str) -> Result<(&'a str, String), String> {
    let source = fs::read_to_string(root.join(relative))
        .map_err(|error| format!("cannot read {relative}: {error}"))?;
    Ok((relative, source))
}

#[test]
fn vibe_run_logger_reconciles_events_and_marks_failures() {
    let root = match repo_root() {
        Ok(root) => root,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let mut sources = Vec::new();
    for relative in [
        "botui/ui/suite/vibe/run/01_state.js",
        "botui/ui/suite/vibe/run/02_render.js",
        "botui/ui/suite/vibe/run/03_polling.js",
        "botui/ui/suite/vibe/run/04_transport.js",
    ] {
        match read_source(&root, relative) {
            Ok(source) => sources.push(source),
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        }
    }
    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            assert!(false, "quickjs runtime: {error}");
            return;
        }
    };
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = match Context::full(&runtime) {
        Ok(context) => context,
        Err(error) => {
            assert!(false, "quickjs context: {error}");
            return;
        }
    };
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(crate::business::products_services::dom_harness::DOM_HARNESS)
            .map_err(|error| format!("load DOM harness: {error}"))?;
        for (name, source) in &sources {
            ctx.eval::<(), _>(source.as_str())
                .map_err(|error| format!("load {name}: {error}"))?;
        }
        ctx.eval::<(), _>(crate::business::products_services::scenarios_sync::SCENARIOS_SYNC)
            .map_err(|error| format!("load sync scenarios: {error}"))?;
        ctx.eval::<(), _>(crate::business::products_services::scenarios_polling::SCENARIOS_POLLING)
            .map_err(|error| format!("load polling scenarios: {error}"))?;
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
        failed == 0 && passed >= 20,
        "passed={passed} failed={failed} failures={failures:?}"
    );
}
