//! Offline handler-capture contract for #4458 workspace commands: every
//! supported parameter changes observed behavior in an isolated workspace.

use super::contract_test_support::{invoke, MockState, WorkspaceFixture};
use crate::tool_executor::{ToolRegistry, VibeToolExecutor};
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn harness_handlers_observe_supported_arguments_in_isolated_workspace() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = WorkspaceFixture::new("handlers");
    let executor = VibeToolExecutor::new(Arc::new(ToolRegistry::new()));

    // file/write, file/read, file/list, file/exists and file/delete reflect
    // project/path/content changes.
    let write_a = invoke(
        &executor,
        "file/write",
        json!({"project":"fixture","path":"notes/a.txt","content":"hello"}),
    )
    .await;
    assert!(write_a.success && write_a.data["bytes"] == json!(5));
    let write_b = invoke(
        &executor,
        "file/write",
        json!({"project":"fixture","path":"notes/b.txt","content":"world"}),
    )
    .await;
    assert!(write_b.success);
    let read_a = invoke(
        &executor,
        "file/read",
        json!({"project":"fixture","path":"notes/a.txt"}),
    )
    .await;
    let read_b = invoke(
        &executor,
        "file/read",
        json!({"project":"fixture","path":"notes/b.txt"}),
    )
    .await;
    assert_eq!(read_a.data["content"], json!("hello"));
    assert_eq!(read_b.data["content"], json!("world"));
    assert_ne!(read_a.data["content"], read_b.data["content"]);
    let root_list = invoke(&executor, "file/list", json!({"project":"fixture"})).await;
    let notes_list = invoke(
        &executor,
        "file/list",
        json!({"project":"fixture","path":"notes"}),
    )
    .await;
    assert!(root_list.data["entries"]
        .as_array()
        .is_some_and(|entries| entries.contains(&json!("notes/"))));
    assert!(notes_list.data["entries"]
        .as_array()
        .is_some_and(|entries| entries.contains(&json!("notes/a.txt"))));
    assert_ne!(root_list.data["entries"], notes_list.data["entries"]);
    let exists_a = invoke(
        &executor,
        "file/exists",
        json!({"project":"fixture","path":"notes/a.txt"}),
    )
    .await;
    let exists_missing = invoke(
        &executor,
        "file/exists",
        json!({"project":"fixture","path":"notes/missing.txt"}),
    )
    .await;
    assert_eq!(exists_a.data["exists"], json!(true));
    assert_eq!(exists_missing.data["exists"], json!(false));

    // file/replace old/new and all=true observed from the resulting bytes.
    invoke(
        &executor,
        "file/write",
        json!({"project":"fixture","path":"replace.txt","content":"alpha beta"}),
    )
    .await;
    let replaced = invoke(
        &executor,
        "file/replace",
        json!({"project":"fixture","path":"replace.txt","old":"alpha","new":"gamma"}),
    )
    .await;
    assert!(replaced.success && replaced.data["replacements"] == json!(1));
    let replaced_read = invoke(
        &executor,
        "file/read",
        json!({"project":"fixture","path":"replace.txt"}),
    )
    .await;
    assert_eq!(replaced_read.data["content"], json!("gamma beta"));
    invoke(
        &executor,
        "file/write",
        json!({"project":"fixture","path":"replace.txt","content":"one one"}),
    )
    .await;
    let replaced_all = invoke(
        &executor,
        "file/replace",
        json!({"project":"fixture","path":"replace.txt","old":"one","new":"two","all":true}),
    )
    .await;
    assert!(replaced_all.success && replaced_all.data["replacements"] == json!(2));
    let all_read = invoke(
        &executor,
        "file/read",
        json!({"project":"fixture","path":"replace.txt"}),
    )
    .await;
    assert_eq!(all_read.data["content"], json!("two two"));
    invoke(
        &executor,
        "file/write",
        json!({"project":"fixture","path":"replace.txt","content":"one one"}),
    )
    .await;
    let ambiguous = invoke(
        &executor,
        "file/replace",
        json!({"project":"fixture","path":"replace.txt","old":"one","new":"two"}),
    )
    .await;
    assert!(!ambiguous.success);
    assert!(ambiguous.error.unwrap_or_default().contains("ambiguous"));

    // file/set-title title affects the escaped HTML title.
    invoke(
        &executor,
        "file/write",
        json!({
            "project":"fixture",
            "path":"index.html",
            "content":"<html><head><title>Old</title></head><body>Keep</body></html>"
        }),
    )
    .await;
    let titled = invoke(
        &executor,
        "file/set-title",
        json!({"project":"fixture","title":"New & <Safe>"}),
    )
    .await;
    assert!(titled.success);
    let html = invoke(
        &executor,
        "file/read",
        json!({"project":"fixture","path":"index.html"}),
    )
    .await;
    let html_text = html.data["content"].as_str().unwrap_or("");
    assert!(html_text.contains("<title>New &amp; &lt;Safe&gt;</title>"));
    assert!(html_text.contains("Keep"));

    let deleted = invoke(
        &executor,
        "file/delete",
        json!({"project":"fixture","path":"notes/b.txt"}),
    )
    .await;
    assert!(deleted.success);
    let exists_deleted = invoke(
        &executor,
        "file/exists",
        json!({"project":"fixture","path":"notes/b.txt"}),
    )
    .await;
    assert_eq!(exists_deleted.data["exists"], json!(false));

    // shell/run command and args change the captured execution output.
    let list_cmd = invoke(
        &executor,
        "shell/run",
        json!({"project":"fixture","command":"ls","args":["notes"],"timeout_secs":30}),
    )
    .await;
    let cat_cmd = invoke(
        &executor,
        "shell/run",
        json!({"project":"fixture","command":"cat","args":["notes/a.txt"],"timeout_secs":30}),
    )
    .await;
    assert!(list_cmd.success && list_cmd.data["stdout"].as_str().unwrap_or("").contains("a.txt"));
    assert!(cat_cmd.success && cat_cmd.data["stdout"] == json!("hello"));
    assert_ne!(list_cmd.data["stdout"], cat_cmd.data["stdout"]);

    // logs/read bounds the tail with lines; logs/list reflects log files.
    let log_content = (1..=250)
        .map(|line| format!("line-{line}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let logs_dir = workspace.root.join("fixture").join("logs");
    std::fs::create_dir_all(&logs_dir).expect("create logs fixture");
    std::fs::write(logs_dir.join("app.log"), log_content).expect("write log fixture");
    let tail2 = invoke(
        &executor,
        "logs/read",
        json!({"project":"fixture","path":"logs/app.log","lines":2}),
    )
    .await;
    assert!(tail2.success);
    assert_eq!(tail2.data["total_lines"], json!(250));
    assert_eq!(tail2.data["lines"], json!(["line-249", "line-250"]));
    let tail3 = invoke(
        &executor,
        "logs/read",
        json!({"project":"fixture","path":"logs/app.log","lines":3}),
    )
    .await;
    assert_eq!(tail3.data["lines"], json!(["line-248", "line-249", "line-250"]));
    let default_tail = invoke(
        &executor,
        "logs/read",
        json!({"project":"fixture","path":"logs/app.log"}),
    )
    .await;
    let default_lines = default_tail.data["lines"].as_array().cloned().unwrap_or_default();
    assert_eq!(default_lines.len(), 200);
    assert_eq!(default_lines.first(), Some(&json!("line-51")));
    assert_eq!(default_lines.last(), Some(&json!("line-250")));
    let missing_log = invoke(
        &executor,
        "logs/read",
        json!({"project":"fixture","path":"logs/missing.log"}),
    )
    .await;
    assert!(!missing_log.success);
    let listed_logs = invoke(&executor, "logs/list", json!({"project":"fixture"})).await;
    assert_eq!(listed_logs.data["count"], json!(1));
    std::fs::write(logs_dir.join("second.log"), "second\n").expect("second log fixture");
    let listed_logs2 = invoke(&executor, "logs/list", json!({"project":"fixture"})).await;
    assert_eq!(listed_logs2.data["count"], json!(2));

    // test/list and test/run observe the project, command and args.
    let no_framework = invoke(&executor, "test/list", json!({"project":"fixture"})).await;
    assert_eq!(no_framework.data["frameworks"], json!([]));
    invoke(
        &executor,
        "file/write",
        json!({"project":"fixture","path":"package.json","content":"{}"}),
    )
    .await;
    let npm_list = invoke(&executor, "test/list", json!({"project":"fixture"})).await;
    assert_eq!(npm_list.data["frameworks"], json!(["npm"]));
    invoke(
        &executor,
        "file/write",
        json!({"project":"fixture","path":"Cargo.toml","content":"[package]\nname = \"fixture\"\n"}),
    )
    .await;
    let both_list = invoke(&executor, "test/list", json!({"project":"fixture"})).await;
    assert_eq!(both_list.data["frameworks"], json!(["cargo", "npm"]));
    let test_ls = invoke(
        &executor,
        "test/run",
        json!({"project":"fixture","command":"ls","args":["notes"],"timeout_secs":300}),
    )
    .await;
    let test_cat = invoke(
        &executor,
        "test/run",
        json!({"project":"fixture","command":"cat","args":["notes/a.txt"],"timeout_secs":300}),
    )
    .await;
    assert!(test_ls.success);
    assert!(test_cat.success);
    assert_ne!(test_ls.data["output"], test_cat.data["output"]);
    let args_only = invoke(
        &executor,
        "test/run",
        json!({"project":"fixture","args":["--version"]}),
    )
    .await;
    assert!(!args_only.success);
    assert!(args_only
        .error
        .unwrap_or_default()
        .contains("explicit test command"));
}

#[tokio::test]
async fn deploy_app_rejects_inline_files_and_unknown_types_before_dispatch() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let _workspace = WorkspaceFixture::new("deploy");
    // deploy_app explicitly rejects inline files and unknown project types
    // before constructing the deployment router.
    let state = MockState::new();
    let handler = super::executor::deploy_app_handler();
    let inline = handler(
        json!({
            "app_name":"fixture-app",
            "org":"fixture-org",
            "project_type":"site",
            "files":{"index.html":"MARKER"}
        }),
        &state,
    )
    .await;
    assert!(!inline.success);
    assert!(inline
        .error
        .unwrap_or_default()
        .contains("does not accept inline files"));
    let unknown_type = handler(
        json!({"app_name":"fixture-app","org":"fixture-org","project_type":"plugin"}),
        &state,
    )
    .await;
    assert!(!unknown_type.success);
    assert!(unknown_type
        .error
        .unwrap_or_default()
        .contains("Unknown project type"));
}
