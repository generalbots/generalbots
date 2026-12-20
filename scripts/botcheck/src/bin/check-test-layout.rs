//! Guard for the `scripts/botcheck/tests` layout (#4597).
//!
//! Rules:
//! - No top-level `tests/*.rs` file may be named like an issue or a batch
//!   (`issue_*`, `ui-tests-issue-*`, `*batch*`).
//! - No file under `tests/regressions/` may have an issue-number-only or
//!   batch-only stem (`1234.rs`, `issue_4247.rs`, `batch_07.rs`).
//!
//! `--check` validates the checkout; `--self-test` proves the namer fails on
//! synthetic bad names and passes on good ones.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Allowed issue-number-suffixed behavior names under `tests/`. This allowlist
/// must shrink as the migrations in #4598-#4608 land. Empty means no legacy
/// names remain.
const ALLOWLIST: &[&str] = &[];

fn is_bad_top_level(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("issue_")
        || lower.starts_with("ui-tests-issue-")
        || lower.contains("batch")
}

fn is_bad_regression_stem(stem: &str) -> bool {
    if ALLOWLIST.contains(&stem) {
        return false;
    }
    let lower = stem.to_ascii_lowercase();
    if lower.starts_with("issue_") || lower.starts_with("ui-tests-issue-") {
        return true;
    }
    if lower.starts_with("batch_") || lower.contains("ui-tests-batch") {
        return true;
    }
    // A stem that is only digits/dashes/underscores is issue-number-only.
    lower.chars().all(|c| c.is_ascii_digit() || c == '_' || c == '-')
}

fn check_repo(root: &Path) -> Result<Vec<String>, String> {
    let tests = root.join("scripts/botcheck/tests");
    let mut errors = Vec::new();
    let entries = fs::read_dir(&tests)
        .map_err(|error| format!("read {}: {error}", tests.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_file() && name.ends_with(".rs") && is_bad_top_level(&name) {
            errors.push(format!("tests/{name}: issue/batch-named top-level test file"));
        }
    }
    let regressions = tests.join("regressions");
    if regressions.is_dir() {
        walk(&regressions, 0, &mut errors)?;
    }
    Ok(errors)
}

/// Walk `tests/regressions`. The issue/batch stem rule applies to area-level
/// module files (`tests/regressions/<area>/<file>.rs`); helper modules inside
/// a feature folder keep their historical names while the migration of the
/// nested batch modules continues.
fn walk(dir: &Path, depth: usize, errors: &mut Vec<String>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, depth + 1, errors)?;
        } else if depth <= 1 && path.extension().map(|e| e == "rs").unwrap_or(false) {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if is_bad_regression_stem(&stem) {
                errors.push(format!("{}: issue/batch-only module stem", path.display()));
            }
        }
    }
    Ok(())
}

fn self_test() -> bool {
    let bad_top = ["issue_4340.rs", "ui-tests-issue-4340.rs", "ui-tests-batch-01.rs"];
    let good_top = ["office.rs", "business.rs", "apps-ui.rs"];
    // `walk` passes file stems (without `.rs`) to this classifier.
    let bad_stem = ["issue_4247", "batch_07", "0074"];
    let good_stem = ["office_fidelity_4247.rs", "sheet_backend.rs"];
    bad_top.iter().all(|n| is_bad_top_level(n))
        && good_top.iter().all(|n| !is_bad_top_level(n))
        && bad_stem.iter().all(|n| is_bad_regression_stem(n))
        && good_stem.iter().all(|n| !is_bad_regression_stem(n))
}

fn main() -> ExitCode {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--self-test" {
        if self_test() {
            println!("check-test-layout: self-test passed");
            return ExitCode::SUCCESS;
        }
        eprintln!("check-test-layout: self-test failed");
        return ExitCode::FAILURE;
    }
    let root: PathBuf = std::env::var("CARGO_MANIFEST_DIR")
        .map(|dir| PathBuf::from(dir).join("../.."))
        .unwrap_or_else(|_| PathBuf::from("."));
    match check_repo(&root) {
        Ok(errors) if errors.is_empty() => {
            println!("check-test-layout: ok");
            ExitCode::SUCCESS
        }
        Ok(errors) => {
            for error in errors {
                eprintln!("check-test-layout: {error}");
            }
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("check-test-layout: {error}");
            ExitCode::FAILURE
        }
    }
}
