//! Rust guard for botui/ui/suite/tests/webtest-office-search/01_dom.js.
//! The JS file is a FakeNode DOM fixture with no assertions of its own; this
//! module pins the fixture contract that the command-palette/search suites use.

use super::support::{read, require_text};

const DOM: &str = "botui/ui/suite/tests/webtest-office-search/01_dom.js";

#[test]
fn office_search_dom_fixture_exports_and_node_api() {
    let src = read(DOM);
    require_text(
        &src,
        "module.exports = { FakeNode, makeDocument, el, walk, escapeText, find };",
        "DOM fixture exports",
    );
    for needle in [
        "function FakeNode(tag, ownerDoc)",
        "this.tagName = String(tag || \"\").toUpperCase();",
        "this.listeners = {};",
        "this.classList = {",
        "this.dataset = new Proxy({},",
        "FakeNode.prototype.appendChild = function (child)",
        "FakeNode.prototype.insertBefore = function (child, ref)",
        "FakeNode.prototype.removeChild = function (child)",
        "FakeNode.prototype.setAttribute = function (name, value)",
        "FakeNode.prototype.getAttribute = function (name)",
        "FakeNode.prototype.removeAttribute = function (name)",
        "FakeNode.prototype.querySelector = function (selector)",
        "FakeNode.prototype.querySelectorAll = function (selector)",
        "FakeNode.prototype.closest = function (selector)",
        "FakeNode.prototype.focus = function ()",
        "FakeNode.prototype.getBoundingClientRect = function ()",
        "FakeNode.prototype.setSelectionRange = function (start, end)",
        "FakeNode.prototype.scrollIntoView = function (options)",
    ] {
        require_text(&src, needle, "FakeNode API");
    }
}

#[test]
fn office_search_dom_parser_selector_and_bubbling_contract() {
    let src = read(DOM);
    for needle in [
        "function matchesSimple(node, selector)",
        "if (selector === \"*\") return true;",
        "function find(root, selector, all)",
        "var VOID_TAGS = {",
        "function applyParsedAttrs(node, attrText)",
        "function serializeNode(node)",
        "function parseChildren(node, html)",
        "Object.defineProperty(FakeNode.prototype, \"className\"",
        "Object.defineProperty(FakeNode.prototype, \"textContent\"",
        "Object.defineProperty(FakeNode.prototype, \"innerHTML\"",
        "Object.defineProperty(FakeNode.prototype, \"firstChild\"",
        "FakeNode.prototype.addEventListener = function (type, fn)",
        "FakeNode.prototype.removeEventListener = function (type, fn)",
        "FakeNode.prototype.dispatchEvent = function (event)",
        "if (node._isDocumentBody && node._ownerDoc) {",
        "this._ownerDoc.dispatchEvent(event);",
        "FakeNode.prototype.contains = function (node)",
    ] {
        require_text(&src, needle, "DOM fixture behavior");
    }
    require_text(&src, "function escapeText(value)", "escape helper");
    require_text(&src, "function makeDocument()", "document factory");
    require_text(&src, "doc.body = new FakeNode(\"body\", doc);", "body node");
    require_text(&src, "doc.documentElement = new FakeNode(\"html\", doc);", "html node");
    require_text(&src, "doc.head = new FakeNode(\"head\", doc);", "head node");
    require_text(&src, "function el(tag, attrs)", "element helper");
}
