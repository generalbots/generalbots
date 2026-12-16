use super::support::{read, require_text};

#[test]
fn stream_selection_dom_fixture_supplies_identity_and_selection_contracts() {
    let dom = read("botui/ui/suite/tests/issue_3843_stream_selection_dom.js");
    require_text(&dom, "function escapeHtml(value)", "escapeHtml helper");
    require_text(&dom, "function GNode(doc, tag, nodeType)", "GNode constructor");
    require_text(&dom, "function GRange(doc)", "GRange constructor");
    require_text(&dom, "function GSelection(doc)", "GSelection constructor");
    require_text(&dom, "function GDocument()", "GDocument constructor");
    require_text(&dom, "GNode.prototype.appendChild = function (child)", "appendChild");
    require_text(&dom, "GNode.prototype.removeChild = function (child)", "removeChild");
    require_text(&dom, "this.ownerDocument._selectionDetached(child);", "removal detaches selection");
    require_text(&dom, "GNode.prototype.dispatchEvent = function (event)", "event dispatch");
    require_text(&dom, "GNode.prototype.closest = function (selector)", "closest selector");
    require_text(&dom, "GNode.prototype.querySelectorAll = function (selector)", "querySelectorAll");
    require_text(&dom, "Object.defineProperty(GNode.prototype, \"isConnected\"", "isConnected getter");
    require_text(&dom, "Object.defineProperty(GNode.prototype, \"innerHTML\"", "innerHTML parser");
    require_text(&dom, "GRange.prototype.selectNodeContents = function (node)", "range selectNodeContents");
    require_text(&dom, "GSelection.prototype.toString = function ()", "selection to string");
    require_text(&dom, "GDocument.prototype.createRange = function ()", "createRange");
    require_text(&dom, "GDocument.prototype.getSelection = function ()", "getSelection");
    require_text(&dom, "GDocument.prototype._parse = function (html)", "HTML fragment parser");
    require_text(
        &dom,
        "module.exports = { GDocument: GDocument, escapeHtml: escapeHtml };",
        "DOM fixture exports",
    );
}
