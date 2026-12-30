//! Offline regression tests for #4504 — Source Control untracked files.
//!
//! These tests create throwaway Git repositories under the OS temp directory
//! and exercise the real porcelain status/diff classification helpers.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::diff::{build_file_diff, MAX_DIFF_BYTES};
use crate::porcelain::collect_status;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRepo {
    path: PathBuf,
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_git(repo: &Path, args: &[&str]) -> String {
    let output = match Command::new("git").arg("-C").arg(repo).args(args).output() {
        Ok(output) => output,
        Err(error) => panic!("could not run git {args:?}: {error}"),
    };
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn write_file(repo: &Path, rel: &str, contents: &[u8]) {
    let path = repo.join(rel);
    if let Some(parent) = path.parent() {
        assert!(
            fs::create_dir_all(parent).is_ok(),
            "could not create parent for {rel}"
        );
    }
    assert!(fs::write(path, contents).is_ok(), "could not write {rel}");
}

fn make_repo() -> TempRepo {
    let unique = format!(
        "botgit-4504-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(unique);
    assert!(fs::create_dir_all(&path).is_ok(), "could not create test repo");
    run_git(&path, &["init", "-q"]);
    write_file(&path, ".gitignore", b"*.ignored\n");
    write_file(
        &path,
        "package.json",
        b"{\n  \"scripts\": {\n    \"test\": \"node --test tests/old.test.mjs\"\n  }\n}\n",
    );
    run_git(&path, &["add", ".gitignore", "package.json"]);
    run_git(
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

fn repo_string(repo: &TempRepo) -> String {
    repo.path.to_string_lossy().into_owned()
}

#[test]
fn status_enumerates_untracked_leaf_paths_and_keeps_ignores() {
    let repo = make_repo();
    write_file(
        &repo.path,
        "package.json",
        b"{\n  \"scripts\": {\n    \"test\": \"node --test tests/one.test.mjs\"\n  }\n}\n",
    );
    write_file(&repo.path, "tests/one.test.mjs", b"import x from 'node:test';\n");
    write_file(
        &repo.path,
        "tests/nested/two.test.mjs",
        b"import x from 'node:test';\n",
    );
    write_file(&repo.path, "secret.ignored", b"ignored\n");

    let entries = match collect_status(&repo_string(&repo)) {
        Ok(entries) => entries,
        Err(error) => panic!("status failed: {error}"),
    };
    let paths: Vec<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    assert!(paths.contains(&"package.json"), "tracked manifest missing: {paths:?}");
    assert!(paths.contains(&"tests/one.test.mjs"), "leaf missing: {paths:?}");
    assert!(
        paths.contains(&"tests/nested/two.test.mjs"),
        "nested leaf missing: {paths:?}"
    );
    assert!(!paths.contains(&"tests/"), "directory must not be a row: {paths:?}");
    assert!(!paths.contains(&"secret.ignored"), "ignored file leaked: {paths:?}");

    let nested = entries
        .iter()
        .find(|entry| entry.path == "tests/nested/two.test.mjs");
    assert!(matches!(
        nested,
        Some(entry) if entry.status == "untracked" && entry.letter == "U"
    ));
    let manifest = entries.iter().find(|entry| entry.path == "package.json");
    assert!(matches!(
        manifest,
        Some(entry) if entry.status == "modified" && entry.letter == "M"
    ));
}

#[test]
fn untracked_text_diff_shows_additions_without_staging() {
    let repo = make_repo();
    let repo_path = repo_string(&repo);
    write_file(
        &repo.path,
        "tests/one.test.mjs",
        b"import test from 'node:test';\ntest('one', () => {});\n",
    );
    write_file(
        &repo.path,
        "tests/nested/two.test.mjs",
        b"export const two = 2;\n",
    );

    for (file, expected_line) in [
        ("tests/one.test.mjs", "+import test from 'node:test';"),
        ("tests/nested/two.test.mjs", "+export const two = 2;"),
    ] {
        let outcome = build_file_diff(&repo_path, file);
        assert_eq!(outcome.state, "text", "{file}");
        assert!(outcome.error.is_none(), "{file}");
        assert!(
            outcome.diff.contains("new file mode 100644"),
            "{file}: {}",
            outcome.diff
        );
        assert!(
            outcome.diff.contains(&format!("+++ b/{file}")),
            "{file}: {}",
            outcome.diff
        );
        assert!(
            outcome.diff.contains(expected_line),
            "{file}: {}",
            outcome.diff
        );
    }

    let staged = run_git(&repo.path, &["diff", "--cached", "--name-only"]);
    assert!(
        staged.trim().is_empty(),
        "preview must not stage anything: {staged}"
    );
    let entries = match collect_status(&repo_path) {
        Ok(entries) => entries,
        Err(error) => panic!("status failed: {error}"),
    };
    assert!(entries
        .iter()
        .any(|entry| entry.path == "tests/one.test.mjs" && entry.status == "untracked"));
    assert!(entries
        .iter()
        .any(|entry| entry.path == "tests/nested/two.test.mjs" && entry.status == "untracked"));
}

#[test]
fn tracked_diff_still_renders_and_untracked_states_are_distinct() {
    let repo = make_repo();
    let repo_path = repo_string(&repo);
    write_file(
        &repo.path,
        "package.json",
        b"{\n  \"scripts\": {\n    \"test\": \"node --test tests/one.test.mjs\"\n  }\n}\n",
    );
    let manifest = build_file_diff(&repo_path, "package.json");
    assert_eq!(manifest.state, "text");
    assert!(manifest.diff.contains("+    \"test\": \"node --test tests/one.test.mjs\""));

    write_file(&repo.path, "tests/empty.test.mjs", b"");
    write_file(&repo.path, "tests/binary.test.mjs", b"\x00\x01\x02");
    let oversized = vec![b'a'; MAX_DIFF_BYTES as usize + 1];
    write_file(&repo.path, "tests/large.test.mjs", &oversized);
    assert_eq!(build_file_diff(&repo_path, "tests/empty.test.mjs").state, "empty");
    assert_eq!(build_file_diff(&repo_path, "tests/binary.test.mjs").state, "binary");
    assert_eq!(build_file_diff(&repo_path, "tests/large.test.mjs").state, "oversized");
    assert_eq!(build_file_diff(&repo_path, "tests/missing.test.mjs").state, "unavailable");
    assert_eq!(build_file_diff(&repo_path, "package.json").state, "text");

    write_file(
        &repo.path,
        "package.json",
        b"{\n  \"scripts\": {\n    \"test\": \"node --test tests/old.test.mjs\"\n  }\n}\n",
    );
    assert_eq!(build_file_diff(&repo_path, "package.json").state, "unchanged");
}

#[test]
fn status_branch_matches_the_selected_review_ref_exactly() {
    let repo = make_repo();
    run_git(&repo.path, &["checkout", "-qb", "review/website-4343"]);
    assert_eq!(
        crate::command::current_branch(&repo_string(&repo)).as_deref(),
        Some("review/website-4343")
    );
}
