//! Offline regression tests for #4503 — selected Source Control commits.
//!
//! Each test creates a disposable Git repository under the OS temp directory
//! and drives the same `commit_request` entry point used by the HTTP handler.
//! The push boundary test uses a disposable local bare repository.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde_json::Map;
use serde_json::Value;

use super::{commit_request, run_git_command};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRepo {
    path: PathBuf,
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        match fs::remove_dir_all(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => log::warn!("could not remove {}: {error}", self.path.display()),
        }
    }
}

fn git(repo: &Path, args: &[&str]) -> String {
    let repo_text = match repo.to_str() {
        Some(text) => text,
        None => panic!("test repo path is not valid UTF-8"),
    };
    match run_git_command(repo_text, args, None) {
        Ok(output) => output,
        Err(error) => panic!("git {args:?} failed: {error}"),
    }
}

fn write_file(repo: &Path, rel: &str, contents: &str) {
    let path = repo.join(rel);
    if let Some(parent) = path.parent() {
        if let Err(error) = fs::create_dir_all(parent) {
            panic!("could not create {}: {error}", parent.display());
        }
    }
    if let Err(error) = fs::write(&path, contents) {
        panic!("could not write {rel}: {error}");
    }
}

fn remove_file(repo: &Path, rel: &str) {
    if let Err(error) = fs::remove_file(repo.join(rel)) {
        panic!("could not remove {rel}: {error}");
    }
}

fn make_repo() -> TempRepo {
    let unique = format!(
        "botgit-4503-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(unique);
    if let Err(error) = fs::create_dir_all(&path) {
        panic!("could not create test repo: {error}");
    }
    git(&path, &["init", "-q"]);
    write_file(&path, "excluded.txt", "base\n");
    write_file(&path, "selected.txt", "base\n");
    write_file(&path, "deleted.txt", "base\n");
    git(&path, &["add", "--", "excluded.txt", "selected.txt", "deleted.txt"]);
    git(
        &path,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "initial",
        ],
    );
    TempRepo { path }
}

fn make_bare_remote() -> TempRepo {
    let unique = format!(
        "botgit-4503-remote-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(unique);
    if let Err(error) = fs::create_dir_all(&path) {
        panic!("could not create bare remote: {error}");
    }
    git(&path, &["init", "--bare", "-q"]);
    TempRepo { path }
}

fn files(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

fn run_commit(repo: &TempRepo, message: &str, names: &[&str]) -> Map<String, Value> {
    let repo_text = match repo.path.to_str() {
        Some(text) => text,
        None => panic!("test repo path is not valid UTF-8"),
    };
    let runner = |repo: &str, args: &[&str], env: Option<(&str, &str)>| {
        run_git_command(repo, args, env)
    };
    match commit_request(repo_text, message, &files(names), &runner) {
        Ok(body) => body,
        Err(error) => panic!("commit request failed validation: {error:?}"),
    }
}

fn response_text<'a>(body: &'a Map<String, Value>, key: &str) -> &'a str {
    match body.get(key).and_then(Value::as_str) {
        Some(value) => value,
        None => panic!("response missing string field {key}: {body:?}"),
    }
}

fn head(repo: &TempRepo) -> String {
    git(&repo.path, &["rev-parse", "HEAD"]).trim().to_string()
}

fn committed_paths(repo: &TempRepo) -> Vec<String> {
    let mut paths: Vec<String> = git(&repo.path, &["show", "--name-only", "--format=", "HEAD"])
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    paths.sort();
    paths
}

fn staged_paths(repo: &TempRepo) -> Vec<String> {
    let mut paths: Vec<String> = git(&repo.path, &["diff", "--cached", "--name-only"])
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    paths.sort();
    paths
}

fn index_content(repo: &TempRepo, path: &str) -> String {
    let spec = format!(":{path}");
    git(&repo.path, &["show", &spec])
}

#[test]
fn selected_commit_includes_only_checked_files_and_keeps_unrelated_staged_work() {
    let repo = make_repo();
    write_file(&repo.path, "excluded.txt", "staged\n");
    git(&repo.path, &["add", "--", "excluded.txt"]);
    write_file(&repo.path, "selected.txt", "selected\n");
    write_file(&repo.path, "new.txt", "new\n");
    remove_file(&repo.path, "deleted.txt");
    let before = head(&repo);

    let body = run_commit(
        &repo,
        "selected commit",
        &["selected.txt", "new.txt", "deleted.txt"],
    );
    assert_eq!(response_text(&body, "status"), "success", "{body:?}");
    assert_ne!(head(&repo), before, "commit must move the branch tip");
    assert_eq!(
        committed_paths(&repo),
        vec!["deleted.txt", "new.txt", "selected.txt"],
        "only the selected tracked, new and deleted paths are committed"
    );
    assert_eq!(staged_paths(&repo), vec!["excluded.txt"]);
    assert_eq!(index_content(&repo, "excluded.txt"), "staged\n");
    assert_eq!(index_content(&repo, "selected.txt"), "selected\n");
    let status = git(&repo.path, &["status", "--porcelain=v1"]);
    assert_eq!(status, "M  excluded.txt\n", "remaining index: {status:?}");
}

#[test]
fn first_selected_commit_on_unborn_branch_keeps_unrelated_staged_work() {
    let unique = format!(
        "botgit-4503-root-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(unique);
    if let Err(error) = fs::create_dir_all(&path) {
        panic!("could not create test repo: {error}");
    }
    let repo = TempRepo { path };
    git(&repo.path, &["init", "-q"]);
    write_file(&repo.path, "new.txt", "new\n");
    write_file(&repo.path, "other.txt", "other\n");
    git(&repo.path, &["add", "--", "other.txt"]);

    let body = run_commit(&repo, "root commit", &["new.txt"]);
    assert_eq!(response_text(&body, "status"), "success", "{body:?}");
    assert_eq!(committed_paths(&repo), vec!["new.txt"]);
    assert_eq!(staged_paths(&repo), vec!["other.txt"]);
    assert_eq!(index_content(&repo, "other.txt"), "other\n");
    let status = git(&repo.path, &["status", "--porcelain=v1"]);
    assert_eq!(status, "A  other.txt\n", "remaining index: {status:?}");
}

#[test]
fn partial_staging_of_an_unselected_file_is_preserved() {
    let repo = make_repo();
    write_file(&repo.path, "excluded.txt", "one\ntwo\nthree\n");
    git(&repo.path, &["add", "--", "excluded.txt"]);
    git(
        &repo.path,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "three lines",
        ],
    );
    write_file(&repo.path, "excluded.txt", "ONE\ntwo\nthree\n");
    git(&repo.path, &["add", "--", "excluded.txt"]);
    write_file(&repo.path, "excluded.txt", "ONE\ntwo\nthree\nFOUR\n");
    write_file(&repo.path, "selected.txt", "selected\n");

    let body = run_commit(&repo, "partial", &["selected.txt"]);
    assert_eq!(response_text(&body, "status"), "success", "{body:?}");
    assert_eq!(committed_paths(&repo), vec!["selected.txt"]);
    assert_eq!(staged_paths(&repo), vec!["excluded.txt"]);
    let staged = index_content(&repo, "excluded.txt");
    assert!(staged.contains("ONE"), "staged hunk kept: {staged:?}");
    assert!(!staged.contains("FOUR"), "unstaged hunk kept out: {staged:?}");
    let status = git(&repo.path, &["status", "--porcelain=v1"]);
    assert_eq!(status, "MM excluded.txt\n", "remaining index: {status:?}");
}

#[test]
fn missing_selected_path_stage_failure_aborts_before_commit() {
    let repo = make_repo();
    write_file(&repo.path, "excluded.txt", "staged\n");
    git(&repo.path, &["add", "--", "excluded.txt"]);
    write_file(&repo.path, "selected.txt", "selected\n");
    let before = head(&repo);

    let body = run_commit(&repo, "missing file", &["selected.txt", "gone.txt"]);
    assert_eq!(response_text(&body, "status"), "failure", "{body:?}");
    let error = response_text(&body, "error");
    assert!(
        error.contains("did not match"),
        "actual stage failure returned: {error:?}"
    );
    assert_eq!(info_error(&body), error);
    assert_eq!(head(&repo), before, "branch tip must not move");
    assert_eq!(staged_paths(&repo), vec!["excluded.txt"]);
    assert_eq!(index_content(&repo, "excluded.txt"), "staged\n");
    let status = git(&repo.path, &["status", "--porcelain=v1"]);
    assert_eq!(
        status, "M  excluded.txt\n M selected.txt\n",
        "selection stays uncommitted and staged work stays: {status:?}"
    );
}

fn info_error(body: &Map<String, Value>) -> &str {
    match body.get("add").and_then(Value::as_str) {
        Some(value) => value,
        None => panic!("response missing add field: {body:?}"),
    }
}

#[test]
fn injected_stage_failure_returns_actual_error_without_commit_or_push() {
    let repo = make_repo();
    write_file(&repo.path, "excluded.txt", "staged\n");
    git(&repo.path, &["add", "--", "excluded.txt"]);
    write_file(&repo.path, "selected.txt", "selected\n");
    let before = head(&repo);
    let commit_called = AtomicBool::new(false);
    let add_called = Cell::new(false);
    let repo_text = match repo.path.to_str() {
        Some(text) => text,
        None => panic!("test repo path is not valid UTF-8"),
    };
    let runner = |repo: &str, args: &[&str], env: Option<(&str, &str)>| {
        if args.first() == Some(&"add") {
            add_called.set(true);
            return Err("simulated stage failure: index locked".to_string());
        }
        if args.iter().any(|arg| *arg == "commit") {
            commit_called.store(true, Ordering::Relaxed);
        }
        run_git_command(repo, args, env)
    };
    let body = match commit_request(
        repo_text,
        "injected",
        &files(&["selected.txt"]),
        &runner,
    ) {
        Ok(body) => body,
        Err(error) => panic!("valid path should reach the stage step: {error:?}"),
    };
    assert!(add_called.get(), "injected add failure must be exercised");
    assert_eq!(response_text(&body, "status"), "failure", "{body:?}");
    assert_eq!(
        response_text(&body, "error"),
        "simulated stage failure: index locked"
    );
    assert!(!commit_called.load(Ordering::Relaxed), "commit must not run");
    assert_eq!(head(&repo), before, "branch tip must not move");
    assert_eq!(staged_paths(&repo), vec!["excluded.txt"]);
    assert_eq!(index_content(&repo, "excluded.txt"), "staged\n");
}

#[test]
fn failed_selected_commit_does_not_push_to_disposable_bare_remote() {
    let repo = make_repo();
    let remote = make_bare_remote();
    let remote_text = match remote.path.to_str() {
        Some(text) => text,
        None => panic!("bare remote path is not valid UTF-8"),
    };
    git(&repo.path, &["remote", "add", "origin", remote_text]);
    git(&repo.path, &["push", "-u", "origin", "HEAD:refs/heads/main"]);
    let remote_head = git(&remote.path, &["rev-parse", "refs/heads/main"]);
    let local_head = git(&repo.path, &["rev-parse", "HEAD"]);

    write_file(&repo.path, "selected.txt", "selected update\n");
    let repo_text = match repo.path.to_str() {
        Some(text) => text,
        None => panic!("test repo path is not valid UTF-8"),
    };
    let push_called = AtomicBool::new(false);
    let runner = |repo: &str, args: &[&str], env: Option<(&str, &str)>| {
        if args.first() == Some(&"add") {
            return Err("simulated stage failure".to_string());
        }
        if args.first() == Some(&"push") {
            push_called.store(true, Ordering::Relaxed);
        }
        run_git_command(repo, args, env)
    };
    let body = match commit_request(
        repo_text,
        "must not push",
        &files(&["selected.txt"]),
        &runner,
    ) {
        Ok(body) => body,
        Err(error) => panic!("valid path should reach the stage step: {error:?}"),
    };

    assert_eq!(response_text(&body, "status"), "failure", "{body:?}");
    assert_eq!(git(&repo.path, &["rev-parse", "HEAD"]), local_head);
    assert!(!push_called.load(Ordering::Relaxed), "push must not run after stage failure");
    assert_eq!(
        git(&remote.path, &["rev-parse", "refs/heads/main"]),
        remote_head,
        "remote branch must remain at the initial tip"
    );
}

#[test]
fn injected_whole_tree_stage_failure_also_aborts_before_commit() {
    let repo = make_repo();
    write_file(&repo.path, "selected.txt", "selected\n");
    let before = head(&repo);
    let commit_called = AtomicBool::new(false);
    let repo_text = match repo.path.to_str() {
        Some(text) => text,
        None => panic!("test repo path is not valid UTF-8"),
    };
    let runner = |repo: &str, args: &[&str], env: Option<(&str, &str)>| {
        if args.first() == Some(&"add") {
            return Err("simulated add -A failure".to_string());
        }
        if args.iter().any(|arg| *arg == "commit") {
            commit_called.store(true, Ordering::Relaxed);
        }
        run_git_command(repo, args, env)
    };
    let body = match commit_request(repo_text, "legacy", &[], &runner) {
        Ok(body) => body,
        Err(error) => panic!("whole-tree request should not fail validation: {error:?}"),
    };
    assert_eq!(response_text(&body, "status"), "failure", "{body:?}");
    assert_eq!(response_text(&body, "error"), "simulated add -A failure");
    assert!(!commit_called.load(Ordering::Relaxed), "commit must not run");
    assert_eq!(head(&repo), before);
    assert!(staged_paths(&repo).is_empty());
}

#[test]
fn failed_commit_preserves_branch_tip_and_index_state() {
    let repo = make_repo();
    write_file(&repo.path, "excluded.txt", "staged\n");
    git(&repo.path, &["add", "--", "excluded.txt"]);
    write_file(&repo.path, "selected.txt", "selected\n");
    let before = head(&repo);
    let repo_text = match repo.path.to_str() {
        Some(text) => text,
        None => panic!("test repo path is not valid UTF-8"),
    };
    let runner = |repo: &str, args: &[&str], env: Option<(&str, &str)>| {
        if args.iter().any(|arg| *arg == "commit") {
            return Err("simulated commit failure".to_string());
        }
        run_git_command(repo, args, env)
    };
    let body = match commit_request(
        repo_text,
        "will fail",
        &files(&["selected.txt"]),
        &runner,
    ) {
        Ok(body) => body,
        Err(error) => panic!("valid path should not fail validation: {error:?}"),
    };
    assert_eq!(response_text(&body, "status"), "failure", "{body:?}");
    assert_eq!(response_text(&body, "error"), "simulated commit failure");
    assert_eq!(head(&repo), before, "failed commit must not move HEAD");
    assert_eq!(staged_paths(&repo), vec!["excluded.txt"]);
    assert_eq!(index_content(&repo, "excluded.txt"), "staged\n");
    let status = git(&repo.path, &["status", "--porcelain=v1"]);
    assert_eq!(
        status, "M  excluded.txt\n M selected.txt\n",
        "selected file stays unstaged after failed commit: {status:?}"
    );
}

#[test]
fn whole_tree_commit_remains_compatible_for_legacy_callers() {
    let repo = make_repo();
    write_file(&repo.path, "excluded.txt", "changed\n");
    write_file(&repo.path, "selected.txt", "changed\n");
    remove_file(&repo.path, "deleted.txt");
    write_file(&repo.path, "new.txt", "new\n");

    let body = run_commit(&repo, "legacy commit", &[]);
    assert_eq!(response_text(&body, "status"), "success", "{body:?}");
    assert_eq!(
        committed_paths(&repo),
        vec!["deleted.txt", "excluded.txt", "new.txt", "selected.txt"]
    );
    assert!(staged_paths(&repo).is_empty());
    let status = git(&repo.path, &["status", "--porcelain=v1"]);
    assert_eq!(status, "", "whole-tree commit leaves a clean tree: {status:?}");
}

#[test]
fn invalid_commit_paths_are_rejected_before_staging() {
    let repo = make_repo();
    let repo_text = match repo.path.to_str() {
        Some(text) => text,
        None => panic!("test repo path is not valid UTF-8"),
    };
    let runner = |repo: &str, args: &[&str], env: Option<(&str, &str)>| {
        run_git_command(repo, args, env)
    };
    let result = commit_request(
        repo_text,
        "bad path",
        &files(&["../outside.txt"]),
        &runner,
    );
    match result {
        Err(super::CommitError::InvalidPath(error)) => {
            assert!(error.contains("traversal"), "unexpected error: {error}");
        }
        Ok(body) => panic!("traversal path must be rejected, got {body:?}"),
    }
}
