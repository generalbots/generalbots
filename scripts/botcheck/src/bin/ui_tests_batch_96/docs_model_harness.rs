//! Port of `botui/ui/suite/tests/webtest-docs-model/00_harness.js` (#2423).

use super::support::{require_match, require_text, suite};
use regex::Regex;
use std::collections::BTreeMap;

fn attr_matches(attrs: &BTreeMap<String, String>, token: &str) -> bool {
    let trimmed = token.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return false;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let mut parts = inner.splitn(2, '=');
    let name = match parts.next() {
        Some(value) => value,
        None => "",
    };
    match parts.next() {
        None => attrs.contains_key(name),
        Some(raw) => {
            let cleaned = raw.trim_matches(|ch| ch == '"' || ch == '\'');
            attrs.get(name).map_or(false, |value| value == cleaned)
        }
    }
}

fn matches_simple(tag: &str, classes: &[&str], attrs: &BTreeMap<String, String>, token: &str) -> bool {
    let token = token.trim();
    if token.is_empty() {
        return false;
    }
    if let Some(cut) = token.find(":not(") {
        if !matches_simple(tag, classes, attrs, &token[..cut]) {
            return false;
        }
        let negated = token[cut + 5..].trim_end_matches(')');
        return !matches_simple(tag, classes, attrs, negated);
    }
    let mut rest = token;
    if let Some(head) = rest.chars().next() {
        if head.is_ascii_alphabetic() {
            let end = match rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')) {
                Some(value) => value,
                None => rest.len(),
            };
            let wanted = &rest[..end];
            if tag.to_lowercase() != wanted.to_lowercase() {
                return false;
            }
            rest = &rest[end..];
        }
    }
    while !rest.is_empty() {
        if rest.starts_with('.') {
            let end = match rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')) {
                Some(value) => value,
                None => rest.len(),
            };
            if end <= 1 {
                return false;
            }
            let class = &rest[1..end];
            if !classes.contains(&class) {
                return false;
            }
            rest = &rest[end..];
            continue;
        }
        if rest.starts_with('[') {
            let end = match rest.find(']') {
                Some(value) => value + 1,
                None => return false,
            };
            if !attr_matches(attrs, &rest[..end]) {
                return false;
            }
            rest = &rest[end..];
            continue;
        }
        return false;
    }
    true
}

#[test]
fn model_harness_declares_exact_shipped_module_list_and_exports() {
    let harness = suite("tests/webtest-docs-model/00_harness.js");
    for module in super::docs_model_types::MODEL_MODULES {
        require_text(&harness, &format!("\"{module}\""), "MODEL_MODULES entry");
    }
    let list = super::docs_model_types::MODEL_MODULES
        .iter()
        .map(|module| format!("\"{module}\""))
        .collect::<Vec<_>>()
        .join(r#"\s*,\s*"#);
    require_match(&harness, &list, "MODEL_MODULES order");
    for needle in [
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var PASS = 0;",
        "var FAIL = 0;",
        "var RESULTS = [];",
        "function test(name, fn) {",
        "function note(message) {",
        "function assert(condition, msg) {",
        "function equal(actual, expected, msg) {",
        "function deepEqual(actual, expected, msg) {",
        "function readFile(relPath) {",
        "function readRepo(relPath) {",
        "function matchesSimple(node, token) {",
        "function matches(node, selector) {",
        "function createDom() {",
        "function makeDate(clock) {",
        "function loadModel(options) {",
        "function event(options) {",
        "function finish() {",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "module.exports = {",
        "MODEL_MODULES,",
        "loadModel,",
        "createDom,",
        "event,",
    ] {
        require_text(&harness, needle, "docs-model harness contract");
    }
    require_text(&harness, "vm.runInContext(readFile(rel), context, { filename: rel });", "modules run in vm context");
    require_text(&harness, "crypto: {", "stubbed crypto uuid");
    require_text(&harness, "localStorage", "stubbed localStorage");
    require_text(&harness, "gbT: function (key, fallback, params) {", "gbT stub records calls");
    require_text(&harness, "DOCS STRUCTURED MODEL OFFLINE RESULTS (#2423)", "report title");
}

#[test]
fn model_harness_selector_matcher_handles_not_and_attribute_forms() {
    let mut attrs = BTreeMap::new();
    attrs.insert("data-x".to_string(), "1".to_string());
    attrs.insert("id".to_string(), "docTitle".to_string());
    let classes = ["gb-model-dialog", "is-open"];
    assert!(matches_simple("div", &classes, &attrs, "div.gb-model-dialog"));
    assert!(matches_simple("div", &classes, &attrs, "div.gb-model-dialog:not(.closed)"));
    assert!(!matches_simple("div", &classes, &attrs, "div.gb-model-dialog:not(.is-open)"));
    assert!(matches_simple("div", &classes, &attrs, "[data-x=\"1\"]"));
    assert!(matches_simple("div", &classes, &attrs, "[data-x]"));
    assert!(!matches_simple("div", &classes, &attrs, "[data-x=\"2\"]"));
    assert!(!matches_simple("span", &classes, &attrs, "div.is-open"));
    assert!(!matches_simple("div", &classes, &attrs, ""));
    let rx = match Regex::new(r"^[a-zA-Z][\w-]*$") {
        Ok(value) => value,
        Err(_) => {
            assert!(false, "selectors regex");
            return;
        }
    };
    assert!(rx.is_match("h1"));
}
