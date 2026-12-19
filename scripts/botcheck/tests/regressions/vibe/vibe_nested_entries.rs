//! Offline Rust botcheck regression for issue #4509:
//! nested Node and Python entry files keep their complete validated relative
//! path, browser assets do not shadow a real server entry, declared entries
//! must exist in the snapshot, and deployment checks presence before starting.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4509_vibe_nested_entries`
#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use std::fs;
use std::path::{Path, PathBuf};

#[path = "../../../../../botserver/crates/botvibe/src/vm_incus/web_entry.rs"]
mod web_entry;

use serde_json::{json, Value};
use web_entry::{exec_start_line, resolve_web_entry, workspace_file_present};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn f(path: &str) -> Value {
    json!({ "path": path, "content": [1, 2, 3] })
}

fn pkg_json(manifest: Value) -> Value {
    let bytes: Vec<Value> = serde_json::to_vec(&manifest)
        .unwrap_or_else(|error| panic!("serialize package.json: {error}"))
        .into_iter()
        .map(|byte| json!(byte))
        .collect();
    json!({ "path": "package.json", "content": bytes })
}

fn assert_node_service(files: &[Value], expected_entry: &str) {
    let resolved = resolve_web_entry(files);
    assert_eq!(
        resolved.entry, expected_entry,
        "resolved entry must keep the full relative path"
    );
    assert!(!resolved.is_python, "{expected_entry} must run with Node");
    assert!(
        !resolved.needs_static_fallback,
        "{expected_entry} is a real server entry, not a static fallback"
    );
    let interpreter = concat!("/usr/bin/", "node");
    let line = exec_start_line(interpreter, &resolved.entry)
        .unwrap_or_else(|error| panic!("exec_start_line failed: {error}"));
    assert_eq!(
        line,
        format!("ExecStart={interpreter} /opt/vibe/app/{expected_entry}")
    );
}

fn assert_python_service(files: &[Value], expected_entry: &str) {
    let resolved = resolve_web_entry(files);
    assert_eq!(
        resolved.entry, expected_entry,
        "resolved entry must keep the full relative path"
    );
    assert!(resolved.is_python, "{expected_entry} must run with Python");
    assert!(
        !resolved.needs_static_fallback,
        "{expected_entry} is a real server entry, not a static fallback"
    );
    let interpreter = concat!("/usr/bin/", "python3");
    let line = exec_start_line(interpreter, &resolved.entry)
        .unwrap_or_else(|error| panic!("exec_start_line failed: {error}"));
    assert_eq!(
        line,
        format!("ExecStart={interpreter} /opt/vibe/app/{expected_entry}")
    );
}

#[test]
fn entry_matrix_keeps_exact_service_paths_in_both_file_orders() {
    let rows: Vec<(Vec<Value>, &str, bool)> = vec![
        (vec![f("index.js")], "index.js", false),
        (vec![f("src/index.js")], "src/index.js", false),
        (vec![f("api/server.js")], "api/server.js", false),
        (vec![f("backend/main.py")], "backend/main.py", true),
        (
            vec![f("app.py"), f("public/index.js")],
            "app.py",
            true,
        ),
        (
            vec![f("server.js"), f("index.js")],
            "server.js",
            false,
        ),
    ];
    for (files, expected, is_python) in rows {
        let mut reversed = files.clone();
        reversed.reverse();
        for ordered in [files, reversed] {
            if is_python {
                assert_python_service(&ordered, expected);
            } else {
                assert_node_service(&ordered, expected);
            }
        }
    }
}

#[test]
fn browser_assets_do_not_select_node_or_shadow_python() {
    let static_only = resolve_web_entry(&[f("public/index.js"), f("public/index.html")]);
    assert!(
        static_only.needs_static_fallback,
        "a browser asset must not be launched as a Node server"
    );
    assert_eq!(static_only.entry, "server.js");

    for files in [
        vec![f("app.py"), f("static/index.js")],
        vec![f("static/index.js"), f("app.py")],
        vec![f("backend/main.py"), f("public/index.js")],
        vec![f("public/index.js"), f("backend/main.py")],
    ] {
        let resolved = resolve_web_entry(&files);
        assert!(resolved.is_python, "python server must win over browser asset");
        assert!(!resolved.needs_static_fallback);
        assert!(
            resolved.entry == "app.py" || resolved.entry == "backend/main.py",
            "unexpected python entry: {}",
            resolved.entry
        );
    }
}

#[test]
fn declared_entries_keep_paths_and_missing_files_are_not_launched() {
    let declared = pkg_json(json!({
        "main": "src/main.js",
        "scripts": { "start": format!("node {}", "src/main.js") }
    }));
    for files in [
        vec![f("index.js"), f("src/main.js"), declared.clone()],
        vec![declared.clone(), f("src/main.js"), f("index.js")],
    ] {
        assert_node_service(&files, "src/main.js");
    }

    let start = pkg_json(json!({
        "scripts": { "start": format!("node {}", "app.js") }
    }));
    for files in [
        vec![start.clone(), f("app.js")],
        vec![f("app.js"), start.clone()],
    ] {
        assert_node_service(&files, "app.js");
    }

    let missing = pkg_json(json!({ "main": "dist/missing.js" }));
    let resolved = resolve_web_entry(&[missing.clone(), f("index.html")]);
    assert_ne!(resolved.entry, "dist/missing.js");
    assert!(resolved.needs_static_fallback);
    assert!(!workspace_file_present(
        &[missing.clone(), f("index.html")],
        "dist/missing.js"
    ));

    for files in [
        vec![missing.clone(), f("src/index.js")],
        vec![f("src/index.js"), missing.clone()],
    ] {
        assert_node_service(&files, "src/index.js");
    }
}

#[test]
fn run_deploy_checks_resolved_entry_presence_before_starting_service() {
    let deploy = read_repo("botserver/crates/botvibe/src/vm_incus/run_deploy.rs");
    let check = deploy
        .find("workspace_file_present(files, &resolved.entry)")
        .unwrap_or_else(|| panic!("run_deploy must verify the resolved entry exists"));
    let start = deploy
        .find("\"start Vibe application\"")
        .unwrap_or_else(|| panic!("run_deploy must still start vibe-app.service"));
    assert!(
        check < start,
        "presence check must happen before the service is started"
    );
    assert!(
        deploy.contains("if resolved.needs_static_fallback {"),
        "static fallback must stay gated on needs_static_fallback"
    );
    assert!(
        deploy.contains("let exec_start = if resolved.needs_static_fallback {"),
        "the generated static server must only supply ExecStart in the fallback branch"
    );
    assert!(
        deploy.contains("push_run_static_server(name, &temp, server_js)"),
        "static fallback server push must exist"
    );
}
