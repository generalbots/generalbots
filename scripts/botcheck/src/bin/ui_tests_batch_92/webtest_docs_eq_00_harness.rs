use super::support::{repo_root, require_text, suite};
use std::path::PathBuf;

#[test]
fn docs_eq_harness_exports_runner_and_reports_failure_exit_code() {
    let harness = suite("tests/webtest-docs-eq/00_harness.js");
    require_text(
        &harness,
        r#"var SUITE_DIR = path.resolve(__dirname, "..", "..");"#,
        "suite dir resolves two levels up from tests/webtest-docs-eq",
    );
    let resolved = repo_root().join("botui/ui/suite/tests/webtest-docs-eq/../..");
    assert_eq!(
        normalized_tail(&resolved),
        normalized_tail(&repo_root().join("botui/ui/suite")),
        "harness SUITE_DIR maps to botui/ui/suite"
    );
    require_text(&harness, "function test(name, fn) {", "test runner defined");
    require_text(
        &harness,
        "function assert(condition, msg) {",
        "assert helper defined",
    );
    require_text(
        &harness,
        "function readFile(relPath) {",
        "file reader defined",
    );
    require_text(
        &harness,
        "function fileExists(relPath) {",
        "file existence helper defined",
    );
    require_text(
        &harness,
        "function loadScript(relPath, sandbox) {",
        "vm script loader defined",
    );
    require_text(&harness, "function report() {", "report helper defined");
    require_text(&harness, "function finish() {", "finish helper defined");
    require_text(
        &harness,
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "failed tests set non-zero exit code",
    );
    for export in [
        "fs,",
        "path,",
        "SUITE_DIR,",
        "TESTS_DIR,",
        "test,",
        "assert,",
        "readFile,",
        "fileExists,",
        "loadScript,",
        "log,",
        "finish,",
    ] {
        require_text(&harness, export, &format!("harness exports {export}"));
    }
}

fn normalized_tail(path: &PathBuf) -> String {
    let text = path.to_string_lossy();
    let mut parts = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                let _ = parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}
