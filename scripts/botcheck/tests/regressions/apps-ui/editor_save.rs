//! Offline regression for issue #4508.
//!
//! Executes the shipped Editor save/changes modules inside QuickJS with a
//! minimal DOM and a fake persisted workspace. Covers the save response matrix,
//! revert reconciliation, edits during save, tab close, timeout/conflict and a
//! successful retry (with persisted bytes checked independently of the toast).

use rquickjs::{Context, Runtime};

#[path = "editor_save/harness.rs"]
#[path = "editor_save/harness.rs"]
mod harness;
#[path = "editor_save/scenarios.rs"]
#[path = "editor_save/scenarios.rs"]
mod scenarios;

const DIFF_JS: &str =
    include_str!("../../../../../botui/ui/suite/editor/modules/03b_editor_diff.js");
const CHANGES_JS: &str =
    include_str!("../../../../../botui/ui/suite/editor/modules/04_editor_changes.js");
const SAVE_JS: &str =
    include_str!("../../../../../botui/ui/suite/editor/modules/05_editor_save.js");
const WORKSPACE_SERVE_RS: &str =
    include_str!("../../../../../botserver/crates/botvibe/src/projects_api/workspace_serve.rs");
const WORKSPACE_FILES_RS: &str =
    include_str!("../../../../../botserver/crates/botvibe/src/projects_api/workspace_files.rs");
const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

#[test]
fn editor_save_regressions_cover_matrix_revert_close_and_retry() {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(128 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(harness::HARNESS_JS)
            .map_err(|error| format!("harness: {error}"))?;
        ctx.eval::<(), _>(DIFF_JS)
            .map_err(|error| format!("diff module: {error}"))?;
        ctx.eval::<(), _>(CHANGES_JS)
            .map_err(|error| format!("changes module: {error}"))?;
        ctx.eval::<(), _>(SAVE_JS)
            .map_err(|error| format!("save module: {error}"))?;
        ctx.eval::<(), _>(r#"globalThis.__RESULT_4508__ = "";"#)
            .map_err(|error| format!("result slot: {error}"))?;
        ctx.eval::<(), _>(scenarios::SCENARIO_JS)
            .map_err(|error| format!("scenario entry: {error}"))?;
        Ok(())
    });
    loaded.expect("load editor modules");
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        assert!(jobs < 100_000, "scenario exceeded promise job budget");
        runtime.execute_pending_job().expect("promise job");
        jobs += 1;
    }
    let raw = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT_4508__ || ''"))
        .expect("scenario result");
    let parsed: serde_json::Value =
        serde_json::from_str(&raw).expect("scenario result is JSON");
    assert_eq!(
        parsed.get("ok").and_then(serde_json::Value::as_bool),
        Some(true),
        "editor scenarios failed: {raw}"
    );
}

#[test]
fn workspace_save_contract_is_unambiguous_and_independent_of_runtime() {
    assert!(WORKSPACE_FILES_RS.contains("pub(crate) fn ws_error("));
    assert!(WORKSPACE_FILES_RS.contains("StatusCode::BAD_REQUEST"));
    assert!(WORKSPACE_FILES_RS.contains("StatusCode::INTERNAL_SERVER_ERROR"));
    assert!(WORKSPACE_FILES_RS.contains("request_id={request_id:?} code={code}: {msg}"));
    assert!(WORKSPACE_FILES_RS.contains("sanitize_message(&msg)"));
    assert!(!WORKSPACE_FILES_RS.contains("StatusCode::OK,\n        Json(WorkspaceFilesResponse"));

    let start = WORKSPACE_SERVE_RS
        .find("pub(crate) async fn write_project_file")
        .expect("write handler");
    let end = WORKSPACE_SERVE_RS
        .find("pub(crate) async fn project_run_history")
        .expect("history handler");
    let handler = &WORKSPACE_SERVE_RS[start..end];
    assert!(handler.contains("harness::write_rel_file"));
    assert!(handler.contains("Extension(request_id): Extension<RequestId>"));
    assert!(handler.contains("classify_workspace_error"));
    assert!(handler.contains("StatusCode::OK"));
    assert!(!handler.contains("VmLifecycle"));
    assert!(!handler.contains("lifecycle"));
    assert!(!handler.contains("run_prepared"));

    let workspace = include_str!("../../../../../botserver/crates/botvibe/src/projects_api/workspace.rs"
    );
    assert!(workspace.contains("pub code: Option<String>"));
    assert!(workspace.contains("pub request_id: Option<String>"));
}

#[test]
fn editor_save_preserves_existing_contract_and_localizes_new_keys() {
    let save = SAVE_JS;
    assert!(save.contains("submittedValue"));
    assert!(save.contains("submittedPath"));
    assert!(save.contains("submittedProject"));
    assert!(save.contains("validateAcknowledgement"));
    assert!(save.contains("editor-save-invalid-response"));
    assert!(save.contains("editor-save-timeout"));
    assert!(save.contains("editor-save-ahead"));
    assert!(save.contains("editor-file-saved"));
    assert!(save.contains("editor-save-failed-inline"));

    let changes = CHANGES_JS;
    assert!(changes.contains("clearSaveFailureNotice"));
    assert!(changes.contains("clearDraft(buffer)"));
    assert!(changes.contains("closeBuffer: closeBuffer"));

    for locale in LOCALES {
        let catalog = std::fs::read_to_string(format!(
            "{}/../../botlib/locales/{locale}/suite-system.ftl",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("locale catalog");
        for key in ["editor-save-timeout", "editor-save-invalid-response"] {
            let prefix = format!("{key} = ");
            assert!(
                catalog.lines().any(|line| line.starts_with(&prefix) && line.len() > prefix.len()),
                "{locale} is missing {key}"
            );
        }
    }
}
