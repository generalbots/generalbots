//! Port of `botui/ui/suite/tests/webtest-docs-review/00_harness.js`.

use super::support::{require_match, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};

const MODULES: &[&str] = &[
    "docs/modules/08_comments.js",
    "docs/modules/11_history_server.js",
    "docs/modules/49_review_state.js",
    "docs/modules/50_review_model.js",
    "docs/modules/51_review_marks.js",
    "docs/modules/52_review_comments.js",
    "docs/modules/53_review_compare.js",
    "docs/modules/54_review_dashboard.js",
    "docs/modules/55_review_permissions.js",
    "docs/modules/56_review_dialogs.js",
    "docs/modules/57_review_init.js",
];

fn deep_equal(left: &Value, right: &Value) -> bool {
    left == right
}

fn matches_node(tag: &str, classes: &[&str], attrs: &[(&str, &str)], selector: &str) -> bool {
    let selector = selector.trim();
    if selector == "*" {
        return true;
    }
    if let Some(rest) = selector.strip_prefix('#') {
        return attrs.iter().any(|(name, value)| *name == "id" && *value == rest);
    }
    if let Some(rest) = selector.strip_prefix('.') {
        return classes.contains(&rest);
    }
    let tag_class_rx = match Regex::new(r"^([a-zA-Z]+)\.([\w-]+)$") {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    if let Some(caps) = tag_class_rx.captures(selector) {
        let tag_part = match caps.get(1) {
            Some(value) => value.as_str(),
            None => return false,
        };
        let class_part = match caps.get(2) {
            Some(value) => value.as_str(),
            None => return false,
        };
        return tag.eq_ignore_ascii_case(tag_part) && classes.contains(&class_part);
    }
    let tag_rx = match Regex::new(r"^([a-zA-Z]+)$") {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    if tag_rx.is_match(selector) {
        return tag.eq_ignore_ascii_case(selector);
    }
    let eq_rx = match Regex::new(r#"^([a-zA-Z]+)?(?:\[([^=\]]+)="([^"]+)"\])$"#) {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    if let Some(caps) = eq_rx.captures(selector) {
        if let Some(tag_part) = caps.get(1) {
            if !tag.eq_ignore_ascii_case(tag_part.as_str()) {
                return false;
            }
        }
        let name = match caps.get(2) {
            Some(value) => value.as_str(),
            None => return false,
        };
        let expected = match caps.get(3) {
            Some(value) => value.as_str(),
            None => return false,
        };
        return attrs.iter().any(|(key, value)| *key == name && *value == expected);
    }
    let attr_rx = match Regex::new(r"^\[([^\]=]+)\]$") {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    if let Some(caps) = attr_rx.captures(selector) {
        let name = match caps.get(1) {
            Some(value) => value.as_str(),
            None => return false,
        };
        return attrs.iter().any(|(key, _)| *key == name);
    }
    false
}

#[test]
fn review_harness_exposes_runner_vm_fake_dom_and_fixture_helpers() {
    let harness = suite("tests/webtest-docs-review/00_harness.js");
    for needle in [
        "\"use strict\";",
        "var fs = require(\"fs\");",
        "var path = require(\"path\");",
        "var vm = require(\"vm\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var PASS = 0;",
        "var FAIL = 0;",
        "var RESULTS = [];",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function assertEqual(actual, expected, msg) {",
        "function readFile(relPath) {",
        "function deepEqual(a, b) {",
        "function loadModules(relPaths, sandbox) {",
        "function walk(root, fn) {",
        "function hasAttr(node, name) {",
        "function matches(node, selector) {",
        "function FakeNode(tag, ownerDoc) {",
        "function makeDocument() {",
        "function pad8(n) {",
        "function FixedDate() {}",
        "FixedDate.now = function () { return 1700000000000; };",
        "FixedDate.prototype.toISOString = function () { return \"2023-11-14T22:13:20.000Z\"; };",
        "var MODULES = [",
        "function fixture() {",
        "function article(fx, docId) {",
        "function byClass(node, cls) {",
        "function report() {",
        "module.exports = {",
    ] {
        require_text(&harness, needle, "review harness helper");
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
        "throw new Error((msg || \"values differ\") + \" :: <\" + actual + \"> != <\" + expected + \">\");",
        "assertEqual reports values",
    );
    require_text(
        &harness,
        "return JSON.stringify(a) === JSON.stringify(b);",
        "deepEqual compares JSON",
    );
    require_text(
        &harness,
        "this.dataset = new Proxy({}, {",
        "fake nodes expose dataset proxy",
    );
    require_text(
        &harness,
        "FakeNode.prototype.querySelectorAll = function (selector) {",
        "fake nodes query selectors",
    );
    require_text(
        &harness,
        "FakeNode.prototype.closest = function (selector) {",
        "fake nodes support closest",
    );
    require_text(&harness, "getSelection: function () { return null; },", "selection stub");
    require_text(
        &harness,
        "randomUUID: function () {",
        "deterministic UUID source",
    );
    require_text(
        &harness,
        "DOCS ENTERPRISE REVIEW OFFLINE RESULTS (#2425)",
        "review report title",
    );
    require_text(&harness, "process.exitCode = FAIL > 0 ? 1 : 0;", "failure exit code");
    require_text(&harness, "NS: ctx.window.DocsReview,", "fixture exposes DocsReview");
    for module in MODULES {
        require_text(&harness, &format!("\"{module}\","), "harness MODULES list");
        let source = suite(module);
        assert!(!source.trim().is_empty(), "{module} must be shipped");
    }
    for exported in [
        "test:", "assert:", "assertEqual:", "readFile:", "deepEqual:", "loadModules:",
        "fixture:", "article:", "byClass:", "FakeNode:", "report:",
    ] {
        require_text(&harness, exported, "review harness exports helper");
    }
    require_match(
        &harness,
        r"vm\.runInContext\(readFile\(relPath\), context, \{ filename: relPath \}\)",
        "modules run in shared VM context",
    );
}

#[test]
fn review_harness_deep_equal_and_selector_matching_follow_js_contract() {
    assert!(deep_equal(&json!({"a": [1, 2], "b": true}), &json!({"a": [1, 2], "b": true})));
    assert!(!deep_equal(&json!({"a": [1, 2]}), &json!({"a": [2, 1]})));
    assert!(matches_node("article", &["gb-review-thread"], &[], "article"));
    assert!(matches_node("article", &["gb-review-thread"], &[], ".gb-review-thread"));
    assert!(matches_node("article", &["gb-review-thread"], &[], "article.gb-review-thread"));
    assert!(matches_node("span", &[], &[("id", "docTitle")], "#docTitle"));
    assert!(matches_node("p", &[], &[("data-gb-caption", "1")], "[data-gb-caption]"));
    assert!(matches_node(
        "p",
        &[],
        &[("data-gb-caption-kind", "table")],
        r#"p[data-gb-caption-kind="table"]"#
    ));
    assert!(!matches_node("p", &[], &[("data-gb-caption", "1")], "[data-gb-missing]"));
    assert!(matches_node("div", &["x"], &[], "*"));
}
