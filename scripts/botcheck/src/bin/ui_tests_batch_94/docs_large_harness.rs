//! Port of `botui/ui/suite/tests/webtest-docs-large/00_harness.js`.

use super::support::{require_match, require_text, suite};
use serde_json::json;

fn deep_equal(left: &serde_json::Value, right: &serde_json::Value) -> bool {
    left == right
}

#[test]
fn large_harness_exports_repo_and_suite_helpers() {
    let harness = suite("tests/webtest-docs-large/00_harness.js");
    for needle in [
        "var REPO_DIR = path.resolve(__dirname, \"..\", \"..\", \"..\", \"..\", \"..\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function assertEqual(actual, expected, msg) {",
        "function readFile(relPath) {",
        "function readRepo(relPath) {",
        "function fileExists(relPath) {",
        "function deepEqual(a, b) {",
        "function loadModules(relPaths, sandbox) {",
        "function note(text) {",
        "function report() {",
        "function finish() {",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "module.exports = {",
        "fs,",
        "path,",
        "vm,",
        "REPO_DIR,",
        "SUITE_DIR,",
        "assertEqual,",
        "readRepo,",
        "fileExists,",
        "deepEqual,",
        "loadModules,",
        "note,",
        "finish,",
    ] {
        require_text(&harness, needle, "large harness helper");
    }
    require_text(&harness, "DOCS LARGE .DOCX LOAD PATH OFFLINE RESULTS (#2533)", "large report title");
    require_text(&harness, "return JSON.stringify(a) === JSON.stringify(b);", "deepEqual uses deterministic JSON");
    require_text(&harness, "RESULTS.push({ name: \"[NOTE] \" + text, status: \"NOTE\" });", "notes recorded separately");
    require_text(&harness, "PASS++;", "passing test increments PASS");
    require_text(&harness, "FAIL++;", "failing test increments FAIL");
    require_text(
        &harness,
        "throw new Error((msg || \"values differ\") + \" :: <\" + actual + \"> != <\" + expected + \">\");",
        "assertEqual reports both values",
    );
    require_match(
        &harness,
        r#"relPaths\.forEach\(function \(relPath\) \{\s*vm\.runInContext\(readFile\(relPath\), context"#,
        "modules run in shared VM context",
    );
}

#[test]
fn large_harness_deep_equal_matches_json_structural_comparison() {
    assert!(deep_equal(&json!({"a": [1, 2], "b": true}), &json!({"a": [1, 2], "b": true})));
    assert!(!deep_equal(&json!({"a": [1, 2]}), &json!({"a": [1, 3]})));
    assert!(!deep_equal(&json!({"a": 1}), &json!({"a": 1, "b": 2})));
}
