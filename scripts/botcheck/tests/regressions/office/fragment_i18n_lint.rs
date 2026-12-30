//! Regression coverage for #4858 lint tooling: `content-tools i18n_lint`
//! scans Rust `ui_fragments` for catalog keys and hardcoded Portuguese copy.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_content-tools");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run_lint() -> (bool, String, String) {
    let output = Command::new(BIN)
        .current_dir(repo_root())
        .args(["i18n_lint", "--check", "--json"])
        .output()
        .unwrap_or_else(|error| panic!("cannot run {BIN}: {error}"));
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn i18n_lint_check_passes_and_fragments_have_no_hardcoded_portuguese() {
    let (ok, stdout, stderr) = run_lint();
    assert!(
        ok,
        "i18n_lint --check must pass with the baseline:\n{stdout}\n{stderr}"
    );
    let payload: Value = serde_json::from_str(&stdout).expect("i18n_lint --json payload");
    let new = payload
        .get("new")
        .and_then(Value::as_array)
        .expect("i18n_lint new violations");
    assert!(
        new.is_empty(),
        "i18n_lint reported unbaselined violations: {new:?}"
    );
    let violations = payload
        .get("violations")
        .and_then(Value::as_array)
        .expect("i18n_lint violations");
    assert!(
        !violations.iter().any(|violation| {
            violation.get("kind").and_then(Value::as_str) == Some("HARDCODED_PT")
                && violation
                    .get("location")
                    .and_then(Value::as_str)
                    .is_some_and(|location| location.contains("ui_fragments/"))
        }),
        "Rust ui_fragments still contain hardcoded Portuguese strings"
    );
}
