//! Port of `botui/ui/suite/tests/webtest-docs-large/01_dom.js`.
//!
//! The source file is a stub-DOM helper with no `test()` calls. This port
//! checks its exported helper contract and mirrors selector matching for the
//! selector forms used by the large-document suites.

use super::support::{require_text, suite};
use regex::{Captures, Regex};
use std::collections::BTreeMap;

fn group<'a>(caps: &Captures<'a>, index: usize) -> &'a str {
    match caps.get(index) {
        Some(value) => value.as_str(),
        None => "",
    }
}

fn rx(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(value) => Some(value),
        Err(_) => None,
    }
}

fn matches(
    tag: &str,
    id: Option<&str>,
    classes: &[&str],
    attrs: &BTreeMap<String, String>,
    selector: &str,
) -> bool {
    let selector = selector.trim();
    if selector == "*" {
        return true;
    }
    let upper = tag.to_uppercase();
    if let Some(caps) = rx(r"^([a-zA-Z][\w-]*)\.([\w-]+)$")
        .and_then(|pattern| pattern.captures(selector))
    {
        return upper == group(&caps, 1).to_uppercase() && classes.contains(&group(&caps, 2));
    }
    if let Some(caps) = rx(r"^\.([\w-]+)$")
        .and_then(|pattern| pattern.captures(selector))
    {
        return classes.contains(&group(&caps, 1));
    }
    if let Some(caps) = rx(r"^#([\w-]+)$")
        .and_then(|pattern| pattern.captures(selector))
    {
        let target = group(&caps, 1);
        return id == Some(target) || attrs.get("id").map(|value| value.as_str()) == Some(target);
    }
    if let Some(caps) = rx(r#"^([a-zA-Z][\w-]*)\[([^=\]]+)="([^"]+)"\]$"#)
        .and_then(|pattern| pattern.captures(selector))
    {
        return upper == group(&caps, 1).to_uppercase()
            && attrs.get(group(&caps, 2)).map(|value| value.as_str()) == Some(group(&caps, 3));
    }
    if let Some(caps) = rx(r#"^\[([^=\]]+)="([^"]+)"\]$"#)
        .and_then(|pattern| pattern.captures(selector))
    {
        return attrs.get(group(&caps, 1)).map(|value| value.as_str()) == Some(group(&caps, 2));
    }
    if let Some(caps) = rx(r"^([a-zA-Z][\w-]*)\[([^\]]+)\]$")
        .and_then(|pattern| pattern.captures(selector))
    {
        return upper == group(&caps, 1).to_uppercase() && attrs.contains_key(group(&caps, 2));
    }
    if let Some(caps) = rx(r"^\[([^\]=]+)\]$")
        .and_then(|pattern| pattern.captures(selector))
    {
        return attrs.contains_key(group(&caps, 1));
    }
    if let Some(pattern) = rx(r"^[a-zA-Z][\w-]*$") {
        if pattern.is_match(selector) {
            return upper == selector.to_uppercase();
        }
    }
    false
}

#[test]
fn large_dom_exports_fake_node_document_and_selector_helpers() {
    let dom = suite("tests/webtest-docs-large/01_dom.js");
    for needle in [
        "function walk(root, fn) {",
        "function hasAttr(node, name) {",
        "function matches(node, selector) {",
        "function FakeNode(tag, ownerDoc) {",
        "this.dataset = new Proxy({}, {",
        "FakeNode.prototype.appendChild = function (child) {",
        "FakeNode.prototype.removeChild = function (child) {",
        "FakeNode.prototype.setAttribute = function (name, value) {",
        "FakeNode.prototype.getAttribute = function (name) {",
        "FakeNode.prototype.hasAttribute = function (name) { return hasAttr(this, name); };",
        "FakeNode.prototype.dispatch = function (type, event) {",
        "FakeNode.prototype.querySelector = function (selector) {",
        "FakeNode.prototype.querySelectorAll = function (selector) {",
        "FakeNode.prototype.closest = function (selector) {",
        "FakeNode.prototype.focus = function () {",
        "function makeDocument() {",
        "function byClass(node, cls) {",
        "function withAttr(node, name) {",
        "module.exports = {",
    ] {
        require_text(&dom, needle, "stub DOM contract");
    }
    require_text(&dom, "if (this.tagName === \"#TEXT\" || !this.children.length) return this._text;", "textContent reads children");
    require_text(&dom, "this.children = [];", "textContent setter clears children");
    require_text(&dom, "activeElement: null,", "document tracks active element");
    require_text(&dom, "readyState: \"loading\",", "document starts loading");
    require_text(&dom, "this.hidden = false;", "node hidden default");
    require_text(&dom, "this.disabled = false;", "node disabled default");
    require_text(&dom, "byClass,", "byClass exported");
    require_text(&dom, "withAttr,", "withAttr exported");
}

#[test]
fn large_dom_selector_matching_covers_supported_forms() {
    let mut attrs = BTreeMap::new();
    attrs.insert("data-block-id".to_string(), "blk-000001".to_string());
    attrs.insert("contenteditable".to_string(), "true".to_string());
    attrs.insert("id".to_string(), "docTitle".to_string());
    let classes = ["gb-large-block", "active"];
    assert!(matches("div", None, &classes, &attrs, "*"));
    assert!(matches("div", None, &classes, &attrs, "div.gb-large-block"));
    assert!(!matches("article", None, &classes, &attrs, "article.gb-large-block"));
    assert!(matches("div", None, &classes, &attrs, ".active"));
    assert!(matches("input", Some("docTitle"), &[], &attrs, "#docTitle"));
    assert!(matches("div", None, &classes, &attrs, "[contenteditable=\"true\"]"));
    assert!(matches("div", None, &classes, &attrs, "div[data-block-id=\"blk-000001\"]"));
    assert!(matches("div", None, &classes, &attrs, "div[contenteditable]"));
    assert!(matches("div", None, &classes, &attrs, "[data-block-id]"));
    assert!(!matches("div", None, &classes, &attrs, "span[data-block-id]"));
    assert!(matches("article", None, &[], &attrs, "ARTICLE"));
    assert!(!matches("div", None, &classes, &attrs, ":not(.x)"));
}
