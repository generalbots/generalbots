//! Offline Rust botcheck regression for issue #4510:
//! Vibe VM Run must replace the managed source set as a whole (renames,
//! deletions, file-to-directory changes), keep generated state/app data/deps
//! separate, stage and validate before switching, leave the previous revision
//! coherent on failure, report the serving revision, and key dependency caches
//! so removing a lockfile cannot reuse stale modules.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test vibe -- vibe_run_revisions::`

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[path = "../../../../../botserver/crates/botvibe/src/vm_incus/run_revision_plan.rs"]
mod plan;

use plan::{
    manifest_paths, node_dependency, node_dependency_at, normalize_run_path,
    runtime_data_to_carry, stale_paths, SourceFile,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

fn source(path: &str, body: &str) -> SourceFile {
    SourceFile {
        path: path.to_string(),
        bytes: body.as_bytes().to_vec(),
    }
}

#[derive(Default)]
struct ActiveRevision {
    revision: String,
    manifest: BTreeSet<String>,
    files: BTreeMap<String, String>,
    runtime: BTreeMap<String, String>,
}

/// Mirrors the production commit rule: a failed staged push leaves the active
/// revision untouched; a successful switch installs the fresh snapshot plus
/// carried runtime data, dropping every previous managed path.
fn deploy(
    active: &mut ActiveRevision,
    snapshot: &[SourceFile],
    attempt: &str,
    fail_at: Option<&str>,
) -> Result<String, String> {
    let staged_files: BTreeMap<String, String> = snapshot
        .iter()
        .map(|file| {
            (
                file.path.clone(),
                String::from_utf8_lossy(&file.bytes).into_owned(),
            )
        })
        .collect();
    if let Some(blocked) = fail_at {
        if staged_files.contains_key(blocked) {
            return Err(format!("push failed at {blocked}"));
        }
    }
    let next_manifest = manifest_paths(snapshot);
    let mut existing: Vec<String> = active.manifest.iter().cloned().collect();
    existing.extend(active.runtime.keys().cloned());
    let carry = runtime_data_to_carry(&active.manifest, &next_manifest, &existing);
    let stale = stale_paths(&active.manifest, &next_manifest);
    let revision = plan::revision_id(snapshot, attempt);
    let mut files = staged_files;
    let mut runtime = BTreeMap::new();
    for path in carry {
        assert!(!stale.contains(&path), "stale managed path carried as data");
        if let Some(value) = active.runtime.get(&path) {
            files.insert(path.clone(), value.clone());
            runtime.insert(path, value.clone());
        }
    }
    *active = ActiveRevision {
        revision: revision.clone(),
        manifest: next_manifest,
        files,
        runtime,
    };
    Ok(revision)
}

#[test]
fn three_runs_replace_removed_assets_and_failed_upload_keeps_previous_revision() {
    let mut active = ActiveRevision::default();
    let rev1 = deploy(
        &mut active,
        &[
            source("index.js", "v1"),
            source("style.css", "css-v1"),
            source("public/a.txt", "asset-a-v1"),
        ],
        "run1",
        None,
    )
    .unwrap_or_else(|error| panic!("run1 failed: {error}"));
    active
        .runtime
        .insert("data/app.db".to_string(), "sqlite-bytes".to_string());
    active
        .runtime
        .insert("uploads/logo.png".to_string(), "png-bytes".to_string());
    active.runtime.insert(
        "node_modules/pkg/index.js".to_string(),
        "dependency-cache".to_string(),
    );
    active
        .runtime
        .insert(".vibe-deps-hash".to_string(), "old-stamp".to_string());

    let rev2 = deploy(
        &mut active,
        &[
            source("index.js", "v2"),
            source("style.css", "css-v2"),
            source("public/b.txt", "asset-b-v2"),
        ],
        "run2",
        None,
    )
    .unwrap_or_else(|error| panic!("run2 failed: {error}"));
    assert_ne!(rev1, rev2);
    assert!(!active.files.contains_key("public/a.txt"));
    assert_eq!(active.files.get("public/b.txt").map(String::as_str), Some("asset-b-v2"));
    assert_eq!(active.files.get("index.js").map(String::as_str), Some("v2"));
    assert_eq!(active.files.get("style.css").map(String::as_str), Some("css-v2"));
    assert_eq!(active.files.get("data/app.db").map(String::as_str), Some("sqlite-bytes"));
    assert_eq!(active.files.get("uploads/logo.png").map(String::as_str), Some("png-bytes"));
    assert!(!active.files.contains_key("node_modules/pkg/index.js"));
    assert!(!active.files.contains_key(".vibe-deps-hash"));
    assert!(active.runtime.contains_key("data/app.db"));

    let failed = deploy(
        &mut active,
        &[
            source("index.js", "v3"),
            source("blocked.js", "broken"),
            source("style.css", "css-v3"),
        ],
        "run3",
        Some("blocked.js"),
    );
    assert!(failed.is_err());
    assert_eq!(active.revision, rev2);
    assert_eq!(active.files.get("index.js").map(String::as_str), Some("v2"));
    assert_eq!(active.files.get("style.css").map(String::as_str), Some("css-v2"));
    assert_eq!(active.files.get("public/b.txt").map(String::as_str), Some("asset-b-v2"));
    assert!(!active.files.contains_key("blocked.js"));
    assert_eq!(active.files.get("data/app.db").map(String::as_str), Some("sqlite-bytes"));

    let rev3 = deploy(
        &mut active,
        &[
            source("index.js", "v3"),
            source("blocked.js", "fixed"),
            source("style.css", "css-v3"),
        ],
        "run3",
        None,
    )
    .unwrap_or_else(|error| panic!("retry failed: {error}"));
    assert_ne!(rev2, rev3);
    assert_eq!(active.files.get("index.js").map(String::as_str), Some("v3"));
    assert_eq!(active.files.get("blocked.js").map(String::as_str), Some("fixed"));
    assert_eq!(active.files.get("style.css").map(String::as_str), Some("css-v3"));
    assert!(!active.files.contains_key("public/b.txt"));
    assert_eq!(active.files.get("data/app.db").map(String::as_str), Some("sqlite-bytes"));
    assert_eq!(active.files.get("uploads/logo.png").map(String::as_str), Some("png-bytes"));
    assert_eq!(active.files.len(), 5);
}

#[test]
fn file_and_directory_changes_in_both_directions_replace_cleanly() {
    let mut active = ActiveRevision::default();
    deploy(&mut active, &[source("asset", "file")], "dir1", None)
        .unwrap_or_else(|error| panic!("file run failed: {error}"));
    deploy(&mut active, &[source("asset/index.html", "dir")], "dir2", None)
        .unwrap_or_else(|error| panic!("dir run failed: {error}"));
    assert!(!active.files.contains_key("asset"));
    assert_eq!(
        active.files.get("asset/index.html").map(String::as_str),
        Some("dir")
    );

    deploy(&mut active, &[source("toggle/index.html", "dir")], "dir3", None)
        .unwrap_or_else(|error| panic!("toggle dir failed: {error}"));
    deploy(&mut active, &[source("toggle", "file")], "dir4", None)
        .unwrap_or_else(|error| panic!("toggle file failed: {error}"));
    assert!(!active.files.contains_key("toggle/index.html"));
    assert_eq!(active.files.get("toggle").map(String::as_str), Some("file"));
}

#[test]
fn typed_project_lockfile_removal_changes_dependency_cache_key() {
    let package = source(
        "package.json",
        r#"{"dependencies":{"typescript":"5.4.0"}}"#,
    );
    let lock = source("package-lock.json", r#"{"lockfileVersion":3}"#);
    let main = source("src/main.ts", "export const ready = true;");
    let with_lock = vec![package.clone(), lock, main.clone()];
    let without_lock = vec![package.clone(), main.clone()];
    let first = node_dependency(&with_lock).unwrap_or_else(|| panic!("missing root plan"));
    let second = node_dependency(&without_lock).unwrap_or_else(|| panic!("missing plan"));
    assert!(first.has_lockfile);
    assert!(!second.has_lockfile);
    assert_ne!(first.key, second.key);
    assert!(!with_lock.is_empty() && !without_lock.is_empty());

    let nested = vec![
        source("web/package.json", r#"{"dependencies":{"typescript":"5.4.0"}}"#),
        source("web/package-lock.json", r#"{"lockfileVersion":3}"#),
    ];
    let nested_plan = node_dependency_at(&nested, "web/package.json")
        .unwrap_or_else(|| panic!("missing nested plan"));
    let nested_without_lock = vec![source(
        "web/package.json",
        r#"{"dependencies":{"typescript":"5.4.0"}}"#,
    )];
    let nested_no_lock = node_dependency_at(&nested_without_lock, "web/package.json")
        .unwrap_or_else(|| panic!("missing nested plan without lockfile"));
    assert!(nested_plan.has_lockfile);
    assert!(!nested_no_lock.has_lockfile);
    assert_ne!(nested_plan.key, nested_no_lock.key);
}

#[test]
fn run_paths_reject_traversal_and_normalize_relative_paths() {
    for bad in ["/etc/passwd", "../escape.js", "a/../../b", "..\\escape.js", "a//b", ""] {
        assert!(normalize_run_path(bad).is_err(), "accepted hostile path {bad:?}");
    }
    assert_eq!(normalize_run_path("src\\main.js").unwrap_or_default(), "src/main.js");
    assert_eq!(normalize_run_path("./public/a.txt").unwrap_or_default(), "public/a.txt");
}

#[test]
fn source_uses_staged_revisions_rollback_and_revision_reporting() {
    let deploy = read_repo("botserver/crates/botvibe/src/vm_incus/run_deploy.rs");
    for needle in [
        "prepare_run_files(files, &temp)",
        "push_run_files(name, &prepared)",
        "backup_previous_run_unit(name, &previous)",
        "install_staged_run_unit(name, &previous)",
        "activate_run_revision(name, &previous, &attempted)",
        "rollback_run_revision(name, &previous, &attempted, start_attempted)",
        "cleanup_run_attempt(name, &attempted, &deps, proxy_created, host_port)",
        "commit_run_revision(name, &attempted, &deps, &temp)",
        "attach_run_failure_revisions(error, serving, attempted)",
        "phase=file_transfer",
        "phase=provision staged dependencies",
        "phase=app_process switch",
        "phase=preview serving",
        "Environment=PYTHONPATH={path}",
        "workspace_file_present(files, &resolved.entry)",
        "push_run_static_server(name, &temp, server_js)",
        "ExecStart=/usr/bin/node /opt/vibe/generated-static.cjs",
        "\"start Vibe application\"",
    ] {
        contains(&deploy, needle, "run_deploy staging/switch contract");
    }
    for phase in [
        "provision",
        "start",
        "file_transfer",
        "app_process",
        "readiness",
        "preview",
        "workspace",
    ] {
        contains(
            &deploy,
            &format!("RunFailure::new(\"{phase}\""),
            "run phase",
        );
    }

    let revision = read_repo("botserver/crates/botvibe/src/vm_incus/run_revision.rs");
    for needle in [
        "/opt/vibe/revisions",
        "/opt/vibe/generated/manifests",
        "/opt/vibe/deps",
        "/opt/vibe/data",
        "prepare_run_files",
        "push_run_manifest",
        "prune_orphan_revisions",
    ] {
        contains(&revision, needle, "revision layout");
    }
    assert!(
        !revision.contains("/opt/vibe/app/"),
        "managed source pushes must target revisions, not the live app directory"
    );

    let switch = read_repo("botserver/crates/botvibe/src/vm_incus/run_switch.rs");
    for needle in [
        "runtime_data_to_carry",
        "stale_paths",
        "carry_runtime_data",
        "vibe-app.service.previous",
        "vibe-app.service.next",
        "activate_run_revision",
        "-sfn",
        "-T",
    ] {
        contains(&switch, needle, "switch contract");
    }

    let rollback = read_repo("botserver/crates/botvibe/src/vm_incus/run_rollback.rs");
    for needle in [
        "rollback_run_revision",
        "cleanup_run_attempt",
        "prune_dependency_caches",
        "vibe-app.service.previous",
        "active-revision",
        "is-active",
    ] {
        contains(&rollback, needle, "rollback contract");
    }

    let deps = read_repo("botserver/crates/botvibe/src/vm_incus/run_revision_deps.rs");
    for needle in [
        "/opt/vibe/deps/node-",
        "/opt/vibe/deps/py-",
        "package-lock.json",
        "npm dependency install failed",
        "pip dependency install failed",
        "install_staged_run_dependencies",
    ] {
        contains(&deps, needle, "separated dependency cache");
    }

    let tier = read_repo("botserver/crates/botvibe/src/projects_api/workspace_run_tier.rs");
    for needle in [
        "\"serving_revision\"",
        "\"attempted_revision\"",
        "\"phase\": phase",
        "sanitize_message",
        "Vibe Run failed at {phase}",
    ] {
        contains(&tier, needle, "run failure revision report");
    }
    let files = read_repo("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
    contains(&files, "\"serving_revision\": success.revision", "success serving revision");
    contains(
        &files,
        "run_failure_response_with_revisions",
        "failure response carries revision fields",
    );
    let recovery = read_repo("botserver/crates/botvibe/src/vm_lifecycle/recovery.rs");
    for needle in [
        "pub(crate) serving_revision: Option<String>",
        "pub(crate) attempted_revision: Option<String>",
        "pub(crate) struct DevRunSuccess",
    ] {
        contains(&recovery, needle, "lifecycle revision result");
    }
}
