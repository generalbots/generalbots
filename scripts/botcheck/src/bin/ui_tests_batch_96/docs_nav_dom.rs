//! Port of `botui/ui/suite/tests/webtest-docs-nav/01_dom.js` (#2485).

use super::support::{captures, require_text, suite};
use std::collections::BTreeMap;

fn matching(selector: &str, pattern: &str) -> Option<Vec<String>> {
    captures(selector, pattern).into_iter().next()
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
    if let Some(caps) = matching(selector, r"^([a-zA-Z]+)\.([\w-]+)$") {
        return upper == caps[1].to_uppercase() && classes.contains(&caps[2].as_str());
    }
    if let Some(caps) = matching(selector, r#"^\.([\w-]+)\[([^=\]]+)="([^"]+)"\]$"#) {
        return classes.contains(&caps[1].as_str())
            && attrs.get(&caps[2]).map(|value| value == &caps[3]).map_or(false, |matched| matched);
    }
    if let Some(caps) = matching(selector, r"^\.([\w-]+)$") {
        return classes.contains(&caps[1].as_str());
    }
    if let Some(caps) = matching(selector, r"^#([\w-]+)$") {
        let target = &caps[1];
        return id == Some(target.as_str())
            || attrs.get("id").map(|value| value == target).map_or(false, |matched| matched);
    }
    if let Some(caps) = matching(selector, r#"^([a-zA-Z]+)\[([^=\]]+)="([^"]+)"\]$"#) {
        return upper == caps[1].to_uppercase()
            && attrs.get(&caps[2]).map(|value| value == &caps[3]).map_or(false, |matched| matched);
    }
    if let Some(caps) = matching(selector, r#"^\[([^=\]]+)="([^"]+)"\]$"#) {
        return attrs.get(&caps[1]).map(|value| value == &caps[2]).map_or(false, |matched| matched);
    }
    if let Some(caps) = matching(selector, r"^([a-zA-Z]+)\[([^\]]+)\]$") {
        return upper == caps[1].to_uppercase() && attrs.contains_key(&caps[2]);
    }
    if let Some(caps) = matching(selector, r"^\[([^\]=]+)\]$") {
        return attrs.contains_key(&caps[1]);
    }
    if matching(selector, r"^[a-zA-Z][\w-]*$").is_some() {
        return upper == selector.to_uppercase();
    }
    false
}

#[test]
fn nav_dom_exports_fake_node_document_walk_serialize_parse_and_selectors() {
    let dom = suite("tests/webtest-docs-nav/01_dom.js");
    for needle in [
        "function walk(root, fn) {",
        "function hasAttr(node, name) {",
        "function matches(node, selector) {",
        "function serialize(node) {",
        "function parseHtml(html, ownerDoc) {",
        "function FakeNode(tag, ownerDoc) {",
        "this.dataset = new Proxy({}, {",
        "this.style = {};",
        "this.listeners = {};",
        "this.value = \"\";",
        "this.hidden = false;",
        "this.scrollTop = 0;",
        "Object.defineProperty(FakeNode.prototype, \"className\", {",
        "Object.defineProperty(FakeNode.prototype, \"textContent\", {",
        "Object.defineProperty(FakeNode.prototype, \"data\", {",
        "Object.defineProperty(FakeNode.prototype, \"id\", {",
        "Object.defineProperty(FakeNode.prototype, \"innerHTML\", {",
        "Object.defineProperty(FakeNode.prototype, \"parentElement\", {",
        "Object.defineProperty(FakeNode.prototype, \"nextElementSibling\", {",
        "Object.defineProperty(FakeNode.prototype, \"attributes\", {",
        "FakeNode.prototype.appendChild = function (child) {",
        "FakeNode.prototype.removeChild = function (child) {",
        "FakeNode.prototype.insertBefore = function (child, ref) {",
        "FakeNode.prototype.setAttribute = function (name, value) {",
        "FakeNode.prototype.getAttribute = function (name) { return hasAttr(this, name) ? this._attrs[name] : null; };",
        "FakeNode.prototype.hasAttribute = function (name) { return hasAttr(this, name); };",
        "FakeNode.prototype.removeAttribute = function (name) {",
        "FakeNode.prototype.addEventListener = function (type, fn) {",
        "FakeNode.prototype.removeEventListener = function (type, fn) {",
        "FakeNode.prototype.dispatch = function (type, event) {",
        "FakeNode.prototype.contains = function (node) {",
        "FakeNode.prototype.querySelector = function (selector) {",
        "FakeNode.prototype.querySelectorAll = function (selector) {",
        "FakeNode.prototype.closest = function (selector) {",
        "FakeNode.prototype.focus = function () {",
        "FakeNode.prototype.select = function () { return this; };",
        "FakeNode.prototype.click = function () {",
        "FakeNode.prototype.getBoundingClientRect = function () { return { top: 0, left: 0, bottom: 0, right: 0 }; };",
        "FakeNode.prototype.scrollTo = function (options) { this._lastScrollTo = options; };",
        "function makeDocument(readyState) {",
        "createTextNode: function (text) {",
        "createRange: function () {",
        "module.exports = { FakeNode: FakeNode, makeDocument: makeDocument, walk: walk };",
    ] {
        require_text(&dom, needle, "nav stub DOM contract");
    }
    require_text(&dom, "readyState: readyState || \"complete\",", "default document readyState");
    require_text(&dom, "this.tagName = String(tag || \"\").toUpperCase();", "node tag uppercase");
    require_text(&dom, "this.nodeType = this.tagName === \"#TEXT\" ? 3 : 1;", "text node type");
    require_text(&dom, "var voids = /^(br|img|input|hr|meta|link|area|base|col|embed|source|track|wbr)$/i;", "void elements");
}

#[test]
fn nav_dom_selector_matcher_covers_supported_forms() {
    let mut attrs = BTreeMap::new();
    attrs.insert("id".to_string(), "docs-nav-pane".to_string());
    attrs.insert("data-nav-tab".to_string(), "headings".to_string());
    attrs.insert("contenteditable".to_string(), "true".to_string());
    let classes = ["gb-nav-tab", "is-active"];
    assert!(matches("div", None, &classes, &attrs, "*"));
    assert!(matches("div", None, &classes, &attrs, "div.gb-nav-tab"));
    assert!(!matches("button", None, &classes, &attrs, "div.gb-nav-tab"));
    assert!(matches("div", None, &classes, &attrs, ".gb-nav-tab[data-nav-tab=\"headings\"]"));
    assert!(!matches("div", None, &classes, &attrs, ".gb-nav-tab[data-nav-tab=\"pages\"]"));
    assert!(matches("div", None, &classes, &attrs, ".is-active"));
    assert!(matches("div", None, &classes, &attrs, "#docs-nav-pane"));
    assert!(!matches("div", None, &classes, &attrs, "#other"));
    assert!(matches("div", None, &classes, &attrs, "div[data-nav-tab=\"headings\"]"));
    assert!(matches("div", None, &classes, &attrs, "[data-nav-tab=\"headings\"]"));
    assert!(matches("div", None, &classes, &attrs, "div[contenteditable]"));
    assert!(matches("div", None, &classes, &attrs, "[contenteditable]"));
    assert!(matches("article", None, &[], &attrs, "article"));
    assert!(matches("ARTICLE", None, &[], &attrs, "article"));
    assert!(!matches("div", None, &classes, &attrs, "div span"));
    assert!(matches("article", Some("a1"), &classes, &attrs, "#a1"));
}
