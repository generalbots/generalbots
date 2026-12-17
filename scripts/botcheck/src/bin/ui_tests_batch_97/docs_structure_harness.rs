//! Port of `botui/ui/suite/tests/webtest-docs-structure/00_harness.js`.

use super::support::{require_text, suite};

const STRUCTURE_MODULES: &[&str] = &[
    "docs/modules/42_structure_core.js",
    "docs/modules/43_structure_numbering.js",
    "docs/modules/44_structure_fields.js",
    "docs/modules/45_structure_captions.js",
];

fn matches_node(tag: &str, class_name: &str, attributes: &[(&str, Option<&str>)], selector: &str) -> bool {
    let selector = selector.trim();
    if selector.starts_with('[') {
        let inner = selector
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'));
        let inner = match inner {
            Some(value) => value,
            None => return false,
        };
        let (name, expected) = match inner.find('=') {
            Some(at) => {
                let name = &inner[..at];
                let raw = &inner[at + 1..];
                let trimmed = raw
                    .strip_prefix('"')
                    .and_then(|value| value.strip_suffix('"'));
                (name, trimmed)
            }
            None => (inner, None),
        };
        for (key, value) in attributes {
            if *key != name {
                continue;
            }
            return match expected {
                Some(expected) => *value == Some(expected),
                None => true,
            };
        }
        return false;
    }
    if let Some(cls) = selector.strip_prefix('.') {
        return class_name.split_whitespace().any(|part| part == cls);
    }
    tag.eq_ignore_ascii_case(selector)
}

#[test]
fn structure_harness_exposes_runner_dom_builder_and_module_loader() {
    let harness = suite("tests/webtest-docs-structure/00_harness.js");
    for needle in [
        "\"use strict\";",
        "var fs = require(\"fs\");",
        "var path = require(\"path\");",
        "var vm = require(\"vm\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var TESTS_DIR = path.resolve(__dirname, \"..\");",
        "var PASS = 0;",
        "var FAIL = 0;",
        "var RESULTS = [];",
        "function log(message) {",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function readFile(relPath) {",
        "function fileExists(relPath) {",
        "function loadScript(relPath, sandbox) {",
        "function matches(node, selector) {",
        "function queryAll(root, selector) {",
        "function createDom() {",
        "function textNode(data) {",
        "function clone(node, doc, deep) {",
        "function makeElement(tag, doc) {",
        "var documentStub = {",
        "var STRUCTURE_MODULES = [",
        "function loadStructure(options) {",
        "function report() {",
        "function finish() {",
        "module.exports = {",
    ] {
        require_text(&harness, needle, "structure harness helper");
    }
    require_text(&harness, "PASS++;", "pass increments PASS");
    require_text(&harness, "FAIL++;", "fail increments FAIL");
    require_text(
        &harness,
        "RESULTS.push({ name: name, status: \"PASS\" });",
        "pass recorded",
    );
    require_text(
        &harness,
        "RESULTS.push({ name: name, status: \"FAIL\", error: e.message });",
        "failure recorded",
    );
    require_text(
        &harness,
        "if (!condition) throw new Error(msg || \"Assertion failed\");",
        "assert throws",
    );
    require_text(
        &harness,
        "var context = vm.createContext(sandbox);",
        "loadScript creates VM context",
    );
    require_text(
        &harness,
        "vm.runInContext(readFile(relPath), context, { filename: relPath });",
        "loadScript runs shipped file",
    );
    require_text(
        &harness,
        "STRUCTURE_MODULES.forEach(function (rel) {",
        "structure modules load in order",
    );
    require_text(
        &harness,
        "windowStub.gbT = function (key, fallback) { return fallback; };",
        "default translator returns fallback",
    );
    require_text(
        &harness,
        "randomUUID: function () { return \"12345678-abcd-efgh-ijkl-mnopqrstuvwx\"; },",
        "deterministic UUID stub",
    );
    require_text(
        &harness,
        "DOCS STRUCTURE OFFLINE RESULTS (#2426)",
        "structure report title",
    );
    require_text(&harness, "process.exitCode = FAIL > 0 ? 1 : 0;", "failure exit code");
    require_text(&harness, "function finish() {", "finish helper present");
    require_text(&harness, "report();", "finish reports results");
    for key in [
        "fs,", "path,", "vm,", "SUITE_DIR,", "TESTS_DIR,", "STRUCTURE_MODULES,",
        "test,", "assert,", "readFile,", "fileExists,", "loadScript,", "createDom,",
        "loadStructure,", "log,", "finish,",
    ] {
        require_text(&harness, key, "structure harness export");
    }
    for module in STRUCTURE_MODULES {
        require_text(&harness, &format!("\"{module}\","), "STRUCTURE_MODULES entry");
        let source = suite(module);
        require_text(&source, "\"use strict\";", module);
        assert!(!source.trim().is_empty(), "{module} must be shipped");
    }
}

#[test]
fn structure_harness_selector_matching_follows_js_contract() {
    assert!(matches_node("p", "gb-caption", &[], "p"));
    assert!(matches_node("p", "gb-caption", &[], ".gb-caption"));
    assert!(matches_node("p", "a gb-caption-prefix", &[], ".gb-caption-prefix"));
    assert!(matches_node("p", "", &[("data-gb-caption", Some("1"))], "[data-gb-caption]"));
    assert!(matches_node(
        "p",
        "",
        &[("data-gb-caption-kind", Some("table"))],
        r#"[data-gb-caption-kind="table"]"#
    ));
    assert!(!matches_node(
        "p",
        "",
        &[("data-gb-caption-kind", Some("figure"))],
        r#"[data-gb-caption-kind="table"]"#
    ));
    assert!(!matches_node("div", "", &[], "p"));
}
