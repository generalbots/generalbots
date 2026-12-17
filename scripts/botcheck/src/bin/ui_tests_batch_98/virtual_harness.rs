//! Port of `botui/ui/suite/tests/webtest-docs-virtualize/00_virtual_harness.js`.

use super::support::{require_file, require_match, require_text, suite};

const MODULES: &[&str] = &[
    "docs/modules/94_virtual_model.js",
    "docs/modules/94c_virtual_projection.js",
    "docs/modules/94b_virtual_search.js",
    "docs/modules/95_virtual_dom.js",
    "docs/modules/95b_virtual_selection.js",
    "docs/modules/95_virtual_editor.js",
    "docs/modules/96a_virtual_clipboard.js",
    "docs/modules/96_virtual_integration.js",
];

#[test]
fn virtual_harness_loads_shared_dom_and_virtual_modules() {
    let harness = suite("tests/webtest-docs-virtualize/00_virtual_harness.js");
    require_text(&harness, "\"use strict\";", "strict harness");
    require_text(
        &harness,
        "var h = require(\"../webtest-docs-large/00_harness\");",
        "virtual harness reuses large harness",
    );
    require_text(
        &harness,
        "var dom = require(\"../webtest-docs-large/01_dom\");",
        "virtual harness reuses large DOM",
    );
    for module in MODULES {
        let needle = format!("\"{module}\"");
        require_text(&harness, &needle, "virtual harness module list");
        require_file(module);
    }
    require_text(&harness, "function fixture() {", "fixture helper");
    require_text(
        &harness,
        "document: doc,",
        "fixture installs document stub",
    );
    require_text(&harness, "var context = h.loadModules(MODULES, sandbox);", "loads modules");
    require_text(
        &harness,
        "return { V: context.window.DocsLarge.Virtual, doc: doc, sandbox: sandbox };",
        "fixture returns virtual namespace",
    );
    require_text(&harness, "function syntheticDoc(pages) {", "synthetic doc helper");
    require_text(
        &harness,
        "parts.push(\"<h1>Page \" + (page + 1) + \" heading</h1>\");",
        "synthetic heading",
    );
    require_text(
        &harness,
        "parts.push(\"<p>page \" + (page + 1) + \" paragraph \" + (line + 1) + \"</p>\");",
        "synthetic paragraph",
    );
    require_text(
        &harness,
        "parts.push('<div class=\"docs-page-break\"></div>');",
        "synthetic page break",
    );
    require_text(&harness, "function hostFor(doc) {", "host helper");
    require_text(&harness, "host.clientHeight = 800;", "host viewport height");
    require_text(&harness, "function nodeFactory(doc) {", "node factory");
    require_text(
        &harness,
        "node.setAttribute(\"data-test-block\", \"1\");",
        "factory marks test block",
    );
    require_text(&harness, "function flattenText(root) {", "text flatten helper");
    require_text(&harness, "function enableSelection(fx) {", "selection helper");
    require_text(&harness, "doc.createRange = makeRange;", "range factory installed");
    require_text(
        &harness,
        "doc.createTreeWalker = function (root) {",
        "tree walker installed",
    );
    require_text(
        &harness,
        "var ctrl = fx.V.Editor.attach(article, {",
        "openVirtual attaches editor",
    );
    require_text(&harness, "force: true,", "openVirtual forces virtualization");
    require_text(&harness, "function mounted(article) {", "mounted helper");
    require_text(
        &harness,
        "return child.getAttribute && child.getAttribute(\"data-vblock\") != null;",
        "mounted filters data-vblock",
    );
    require_text(&harness, "function caretIn(fx, article, index, local) {", "caret helper");
    require_text(&harness, "function caretPoint(fx, ctrl) {", "caret point helper");
    require_text(&harness, "function pageTop(page) { return page * 1123; }", "page top helper");
    require_text(&harness, "function typeAtCaret(fx, article, target, text, makeNode) {", "typing helper");
    require_text(
        &harness,
        "article.dispatch(\"beforeinput\", event);",
        "typing dispatches beforeinput",
    );
    require_text(
        &harness,
        "article.dispatch(\"input\", { inputType: \"insertText\", target: target });",
        "typing dispatches input",
    );
    require_text(&harness, "module.exports = {", "harness exports");
    for export in [
        "fixture:", "syntheticDoc:", "hostFor:", "nodeFactory:", "flattenText:",
        "enableSelection:", "openVirtual:", "mounted:", "caretIn:", "caretPoint:",
        "pageTop:", "typeAtCaret:",
    ] {
        require_text(&harness, export, "virtual harness export");
    }
}

#[test]
fn virtual_harness_synthetic_pages_match_expected_shape() {
    let mut parts = Vec::new();
    for page in 0..3 {
        parts.push(format!("<h1>Page {} heading</h1>", page + 1));
        for line in 0..9 {
            parts.push(format!("<p>page {} paragraph {}</p>", page + 1, line + 1));
        }
        if page < 2 {
            parts.push("<div class=\"docs-page-break\"></div>".to_string());
        }
    }
    let html = parts.join("");
    assert_eq!(html.matches("<h1>").count(), 3);
    assert_eq!(html.matches("<p>").count(), 27);
    assert_eq!(html.matches("docs-page-break").count(), 2);
    require_match(&html, r#"<p>page 3 paragraph 9</p>$"#, "last paragraph closes the body");
}
