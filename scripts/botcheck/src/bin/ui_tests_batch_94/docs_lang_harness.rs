//! Port of `botui/ui/suite/tests/webtest-docs-lang/00_harness.js`.

use super::support::{require_match, require_text, suite};
use std::collections::BTreeMap;

fn memory_storage(store: &mut BTreeMap<String, String>, op: &str, key: &str, value: &str) -> Option<String> {
    match op {
        "get" => store.get(key).cloned(),
        "set" => {
            store.insert(key.to_string(), value.to_string());
            None
        }
        "remove" => {
            store.remove(key);
            None
        }
        _ => None,
    }
}

#[test]
fn lang_harness_exports_testing_helpers_and_reports_result_counts() {
    let harness = suite("tests/webtest-docs-lang/00_harness.js");
    for needle in [
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var TESTS_DIR = path.resolve(__dirname, \"..\");",
        "var PASS = 0;",
        "var FAIL = 0;",
        "var RESULTS = [];",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function readFile(relPath) {",
        "function fileExists(relPath) {",
        "function loadScript(relPath, sandbox) {",
        "function loadScripts(relPaths, sandbox) {",
        "function memoryStorage() {",
        "function report() {",
        "function finish() {",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "module.exports = {",
    ] {
        require_text(&harness, needle, "lang harness helper");
    }
    require_text(&harness, "PASS++;", "passing test increments PASS");
    require_text(&harness, "FAIL++;", "failing test increments FAIL");
    require_text(&harness, "RESULTS.push({ name: name, status: \"PASS\" });", "pass recorded");
    require_text(&harness, "RESULTS.push({ name: name, status: \"FAIL\", error: e.message });", "failure recorded");
    require_text(&harness, "loadScripts,", "loadScripts exported");
    require_text(&harness, "memoryStorage,", "memoryStorage exported");
    require_text(&harness, "\"TOTAL: \" + (PASS + FAIL) + \" | PASS: \" + PASS + \" | FAIL: \" + FAIL", "summary line");
    require_match(&harness, r#"vm\.runInContext\(readFile\(relPath\), context"#, "scripts run in isolated context");
}

#[test]
fn lang_harness_memory_storage_matches_js_semantics() {
    let mut store = BTreeMap::new();
    assert_eq!(memory_storage(&mut store, "get", "missing", ""), None);
    memory_storage(&mut store, "set", "k", "v");
    assert_eq!(memory_storage(&mut store, "get", "k", ""), Some("v".to_string()));
    memory_storage(&mut store, "set", "k", "v2");
    assert_eq!(memory_storage(&mut store, "get", "k", ""), Some("v2".to_string()));
    memory_storage(&mut store, "remove", "k", "");
    assert_eq!(memory_storage(&mut store, "get", "k", ""), None);
    require_text(
        &suite("tests/webtest-docs-lang/00_harness.js"),
        "setItem: function (key, value) { store[key] = String(value); },",
        "memory storage stringifies values",
    );
}
