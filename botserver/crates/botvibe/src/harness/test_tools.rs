//! #747 — Test tooling: run the project test suite inside the workspace.

use crate::harness::cmd::run;
use crate::harness::ensure_workspace;
use crate::tool_executor::ToolHandler;
use crate::types::{VibeState, VibeToolResult};
use serde_json::json;
use std::sync::Arc;

#[cfg(test)]
static TEST_RUN_LAUNCHES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn ok(data: serde_json::Value) -> VibeToolResult {
    VibeToolResult {
        success: true,
        data,
        error: None,
        latency_ms: 0,
    }
}

fn err(msg: String) -> VibeToolResult {
    VibeToolResult {
        success: false,
        data: serde_json::Value::Null,
        error: Some(msg),
        latency_ms: 0,
    }
}

/// `test/run` — run the project tests. `command` and `args` are required
/// (e.g. `cargo test`, `npm test`); runs in the project workspace with a
/// generous timeout.
pub fn test_run() -> ToolHandler {
    Arc::new(move |args: serde_json::Value, _state: &dyn VibeState| {
        let args = args.clone();
        Box::pin(async move {
            let project = args
                .get("project")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let command = args
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let argv: Vec<String> = args
                .get("args")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_else(Vec::new);
            let timeout = args
                .get("timeout_secs")
                .and_then(|v| v.as_u64())
                .unwrap_or(300);
            if command.trim().is_empty() && !argv.is_empty() {
                return err("Test arguments require an explicit test command".to_string());
            }
            let cwd = match ensure_workspace(&project) {
                Ok(p) => p,
                Err(e) => return err(e),
            };
            // Auto-detect the test command when none is provided (the deploy
            // pipeline's BuildTest stage injects only project context). If the
            // project has no tests, return a skipped outcome so optional
            // tests do not block publishing or count as passing.
            let (command, argv) = if command.is_empty() {
                if cwd.join("package.json").exists() {
                    let pkg = match std::fs::read_to_string(cwd.join("package.json")) {
                        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                            Ok(pkg) => pkg,
                            Err(error) => return err(format!("Invalid package.json: {error}")),
                        },
                        Err(error) => return err(format!("Unable to read package.json: {error}")),
                    };
                    let has_test = pkg.pointer("/scripts/test").and_then(|t| t.as_str())
                        .is_some_and(|script| !script.trim().is_empty());
                    if !has_test {
                        return ok(json!({
                            "passed": false,
                            "skipped": true,
                            "reason": "no_test_script",
                            "message": "No test script in package.json — nothing to run",
                        }));
                    }
                    ("npm".to_string(), vec!["test".to_string()])
                } else if cwd.join("Cargo.toml").exists() {
                    ("cargo".to_string(), vec!["test".to_string()])
                } else if cwd.join("pyproject.toml").exists() {
                    (
                        "python".to_string(),
                        vec!["-m".to_string(), "pytest".to_string()],
                    )
                } else {
                    return ok(json!({
                        "passed": false,
                        "skipped": true,
                        "reason": "no_test_framework",
                        "message": "No test framework detected — nothing to run",
                    }));
                }
            } else {
                (command.clone(), argv.clone())
            };
            // Tolerant parsing: models often send `command: "npm test"` as a
            // single string instead of `command: "npm", args: ["test"]`.
            // Split the program from its arguments so the allowlist guard
            // sees `npm` (allowed) instead of rejecting "npm test" outright.
            let (program, extra): (String, Vec<String>) =
                if argv.is_empty() && command.split_whitespace().count() > 1 {
                    let mut parts = command.split_whitespace();
                    (
                        parts.next().unwrap_or("").to_string(),
                        parts.map(str::to_string).collect(),
                    )
                } else {
                    (command.clone(), argv.clone())
                };
            #[cfg(test)]
            TEST_RUN_LAUNCHES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            match run(&program, &extra, &cwd, timeout) {
                Ok(out) if out.exit_code == Some(0) => ok(json!({
                    "passed": true,
                    "exit_code": out.exit_code,
                    "output": out.stdout,
                    "stderr": out.stderr,
                })),
                Ok(out) => err(json!({
                    "passed": false,
                    "exit_code": out.exit_code,
                    "output": out.stdout,
                    "stderr": out.stderr,
                })
                .to_string()),
                Err(e) => err(e.to_string()),
            }
        })
    })
}

/// `test/list` — detect the test framework present in the workspace.
pub fn test_list() -> ToolHandler {
    Arc::new(move |args: serde_json::Value, _state: &dyn VibeState| {
        let args = args.clone();
        Box::pin(async move {
            let project = args
                .get("project")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let cwd = match ensure_workspace(&project) {
                Ok(p) => p,
                Err(e) => return err(e),
            };
            let mut frameworks: Vec<String> = Vec::new();
            if cwd.join("Cargo.toml").exists() {
                frameworks.push("cargo".into());
            }
            if cwd.join("package.json").exists() {
                frameworks.push("npm".into());
            }
            if cwd.join("pyproject.toml").exists() || cwd.join("requirements.txt").exists() {
                frameworks.push("python".into());
            }
            ok(json!({"frameworks": frameworks, "detected": !frameworks.is_empty()}))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{
        ensure_workspace, restore_workspace_root, set_workspace_root, write_rel_file,
        WORKSPACE_ENV_LOCK,
    };
    use crate::types::{
        DbPool, LlmConfig, VibeProgressEvent, VibeRun, VibeRunSignal,
    };
    use std::collections::HashMap;
    use tokio::sync::{broadcast, RwLock};
    use uuid::Uuid;

    struct TestState {
        pool: DbPool,
        runs: Arc<RwLock<HashMap<Uuid, VibeRun>>>,
    }

    impl TestState {
        fn new() -> Self {
            let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
                "postgres://offline/offline",
            );
            Self {
                pool: diesel::r2d2::Pool::builder()
                    .connection_timeout(std::time::Duration::from_millis(50))
                    .build_unchecked(manager),
                runs: Arc::new(RwLock::new(HashMap::new())),
            }
        }
    }

    impl VibeState for TestState {
        fn db_pool(&self) -> &DbPool {
            &self.pool
        }
        fn broadcast_progress(&self, _event: VibeProgressEvent) {}
        fn progress_sender(&self) -> Option<&broadcast::Sender<VibeProgressEvent>> {
            None
        }
        fn active_runs(&self) -> &Arc<RwLock<HashMap<Uuid, VibeRun>>> {
            &self.runs
        }
        fn run_signal_sender(&self) -> Option<&broadcast::Sender<VibeRunSignal>> {
            None
        }
        fn llm_config(&self, _bot_id: &Uuid) -> Option<LlmConfig> {
            None
        }
    }

    fn reset_launches() {
        TEST_RUN_LAUNCHES.store(0, std::sync::atomic::Ordering::SeqCst);
    }

    fn launches() -> usize {
        TEST_RUN_LAUNCHES.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[tokio::test]
    async fn static_index_html_reports_no_tests_without_launching_a_process() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-test-tools-{}", Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let project = "static-index-fixture";
        ensure_workspace(project).expect("create workspace");
        write_rel_file(
            project,
            "index.html",
            b"<!doctype html><html><head><title>Static</title></head><body><h1>Hello</h1></body></html>",
        )
        .expect("write static page");
        reset_launches();
        let state = TestState::new();
        let result = (test_run())(json!({ "project": project }), &state).await;
        assert!(result.success, "a skipped no-test run is still an OK result");
        assert_eq!(result.data["passed"], json!(false));
        assert_eq!(result.data["skipped"], json!(true));
        assert_eq!(result.data["reason"], json!("no_test_framework"));
        assert!(
            result.data["message"]
                .as_str()
                .unwrap_or("")
                .contains("No test framework detected"),
            "reason must be visible: {}",
            result.data
        );
        assert_eq!(launches(), 0, "no process may be launched when no suite exists");
        let _ = std::fs::remove_dir_all(&tmp);
        restore_workspace_root(previous);
    }

    #[tokio::test]
    async fn package_json_without_test_script_reports_no_test_script() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-test-tools-{}", Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let project = "pkg-no-script-fixture";
        ensure_workspace(project).expect("create workspace");
        write_rel_file(
            project,
            "package.json",
            br#"{"name":"pkg-no-script-fixture","scripts":{"build":"echo build"}}"#,
        )
        .expect("write package.json");
        reset_launches();
        let state = TestState::new();
        let result = (test_run())(json!({ "project": project }), &state).await;
        assert!(result.success);
        assert_eq!(result.data["passed"], json!(false));
        assert_eq!(result.data["skipped"], json!(true));
        assert_eq!(result.data["reason"], json!("no_test_script"));
        assert!(
            result.data["message"]
                .as_str()
                .unwrap_or("")
                .contains("No test script in package.json"),
            "reason must explain the missing script: {}",
            result.data
        );
        assert_eq!(launches(), 0, "npm must not be launched without a test script");
        let _ = std::fs::remove_dir_all(&tmp);
        restore_workspace_root(previous);
    }

    #[tokio::test]
    async fn configured_suite_pass_fail_and_missing_runtime_are_distinguishable() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-test-tools-{}", Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let project = "configured-suite-fixture";
        ensure_workspace(project).expect("create workspace");
        write_rel_file(project, "test-marker.txt", b"test fixture\n").expect("write marker");
        let state = TestState::new();

        reset_launches();
        let passed = (test_run())(
            json!({
                "project": project,
                "command": "cat",
                "args": ["test-marker.txt"],
                "timeout_secs": 10
            }),
            &state,
        )
        .await;
        assert!(passed.success, "passing suite: {}", passed.data);
        assert_eq!(passed.data["passed"], json!(true));
        assert_eq!(passed.data["exit_code"], json!(0));
        assert_eq!(launches(), 1, "configured suite must be invoked exactly once");

        let failed = (test_run())(
            json!({
                "project": project,
                "command": "cat",
                "args": ["missing-suite-fixture.txt"],
                "timeout_secs": 10
            }),
            &state,
        )
        .await;
        assert!(!failed.success, "failing suite must not look like a pass");
        assert!(!failed.data.as_str().unwrap_or("").contains("\"passed\":true"));
        assert!(
            failed
                .error
                .as_deref()
                .is_some_and(|error| error.contains("\"passed\":false")),
            "failing suite must report passed:false: {:?}",
            failed.error
        );
        assert_eq!(launches(), 2, "each explicit configured call runs once");

        write_rel_file(
            project,
            "package.json",
            br#"{"name":"configured-suite-fixture","scripts":{"test":"node --test"}}"#,
        )
        .expect("write package.json with test");
        reset_launches();
        let unavailable = (test_run())(json!({ "project": project }), &state).await;
        assert!(
            !unavailable.success,
            "an unavailable runtime must not be presented as a clean pass"
        );
        assert!(
            unavailable
                .error
                .as_deref()
                .is_some_and(|error| error.contains("command not in allowlist: npm")),
            "missing runtime must explain the refused runner: {:?}",
            unavailable.error
        );
        assert_eq!(launches(), 1, "the refused runner was attempted once");
        let _ = std::fs::remove_dir_all(&tmp);
        restore_workspace_root(previous);
    }
}
