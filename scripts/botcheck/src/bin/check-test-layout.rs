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

/// Nested helpers awaiting migration in #4598-#4608, relative to regressions/.
/// Remove each line when the corresponding file is migrated. Never exempt
/// an entire directory or a stem shared by multiple feature suites.
const LEGACY_PATHS: &str = include_str!("../../legacy-test-paths.txt");

fn is_bad_top_level(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("issue_") || lower.starts_with("ui-tests-issue-") || lower.contains("batch")
}

fn is_bad_regression_path(path: &Path) -> bool {
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return true;
    };
    if path.extension().is_none_or(|ext| ext != "rs") {
        return false;
    }
    let lower = stem.to_ascii_lowercase();
    // Keep the stricter area-entry naming policy for public feature modules.
    if path.components().count() <= 2
        && (lower.starts_with("issue_")
            || lower.starts_with("ui-tests-issue-")
            || lower.starts_with("batch_")
            || lower.contains("ui-tests-batch"))
    {
        return true;
    }
    let suffix = ["ui-tests-issue-", "ui-tests-batch-", "issue", "batch"]
        .iter()
        .find_map(|prefix| lower.strip_prefix(*prefix))
        .unwrap_or(&lower);
    !suffix.is_empty()
        && suffix
            .chars()
            .all(|c| c.is_ascii_digit() || c == '_' || c == '-')
        && !LEGACY_PATHS.lines().any(|entry| Path::new(entry) == path)
}

fn check_repo(root: &Path) -> Result<Vec<String>, String> {
    let tests = root.join("scripts/botcheck/tests");
    let mut errors = Vec::new();
    let entries =
        fs::read_dir(&tests).map_err(|error| format!("read {}: {error}", tests.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", tests.display()))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_file() && name.ends_with(".rs") && is_bad_top_level(&name) {
            errors.push(format!(
                "tests/{name}: issue/batch-named top-level test file"
            ));
        }
    }
    let regressions = tests.join("regressions");
    walk(&regressions, &regressions, &mut errors)?;
    errors.sort();
    Ok(errors)
}

fn walk(root: &Path, dir: &Path, errors: &mut Vec<String>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", dir.display()))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| format!("read {}: {error}", path.display()))?;
        if kind.is_dir() {
            walk(root, &path, errors)?;
        } else if is_bad_regression_path(path.strip_prefix(root).map_err(|e| e.to_string())?) {
            errors.push(format!("{}: issue/batch-only module stem", path.display()));
        }
    }
    Ok(())
}

fn self_test() -> bool {
    let bad_top = [
        "issue_4340.rs",
        "ui-tests-issue-4340.rs",
        "ui-tests-batch-01.rs",
    ];
    let good_top = ["office.rs", "business.rs", "apps-ui.rs"];
    let bad_paths = [
        "issue_4247.rs",
        "office/batch_07.rs",
        "office/import/0074.rs",
        "business/deep/feature/issue_3593.rs",
        "vibe/upload/batch-13.rs",
    ];
    let good_paths = [
        "office_fidelity_4247.rs",
        "office/import/sheet_backend.rs",
        "business/ledger/issue_3593_preview.rs",
        "office/sample/0074.xml",
    ];
    bad_top.iter().all(|n| is_bad_top_level(n))
        && good_top.iter().all(|n| !is_bad_top_level(n))
        && bad_paths
            .iter()
            .all(|n| is_bad_regression_path(Path::new(n)))
        && good_paths
            .iter()
            .all(|n| !is_bad_regression_path(Path::new(n)))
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
