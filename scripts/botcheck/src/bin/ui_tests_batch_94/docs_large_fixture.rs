//! Port of `botui/ui/suite/tests/webtest-docs-large/02_fixture.js`.
//!
//! The source file is the shared large-document fixture helper. This port
//! checks the fixture sandbox contract and mirrors the deterministic UUID and
//! padding helpers it feeds into the shipped modules.

use super::support::{require_text, suite};
use regex::Regex;

const MODULES: &[&str] = &[
    "docs/modules/84_large_state.js",
    "docs/modules/85_large_fixture.js",
    "docs/modules/86_large_window.js",
    "docs/modules/87_large_save.js",
    "docs/modules/88_large_degradation.js",
    "docs/modules/89_large_baseline.js",
    "docs/modules/90_large_inspector.js",
    "docs/modules/91_large_init.js",
];

fn pad8(n: u64) -> String {
    let mut text = n.to_string();
    while text.len() < 8 {
        text.insert(0, '0');
    }
    text
}

fn random_uuid(counter: u64) -> String {
    format!("{}-0000-4000-8000-000000000000", pad8(counter))
}

#[test]
fn large_fixture_loads_exact_shipped_module_list() {
    let fixture = suite("tests/webtest-docs-large/02_fixture.js");
    for module in MODULES {
        let quoted = format!("\"{module}\"");
        require_text(&fixture, &quoted, "fixture module entry");
    }
    let pattern = MODULES
        .iter()
        .map(|module| format!("\"{module}\""))
        .collect::<Vec<_>>()
        .join(r#"\s*,\s*"#);
    let list_rx = match Regex::new(&pattern) {
        Ok(rx) => rx,
        Err(_) => {
            assert!(false, "bad module list regex");
            return;
        }
    };
    let source = suite("tests/webtest-docs-large/02_fixture.js");
    assert!(list_rx.is_match(&source), "MODULES order must match the shipped modules");
    for module in MODULES {
        let text = suite(module);
        assert!(!text.trim().is_empty(), "{module} must not be empty");
    }
}

#[test]
fn large_fixture_fixes_date_and_math_deterministically() {
    let fixture = suite("tests/webtest-docs-large/02_fixture.js");
    require_text(&fixture, "FixedDate.now = function () { return 1700000000000; };", "fixed clock");
    require_text(
        &fixture,
        "FixedDate.prototype.toISOString = function () { return \"2023-11-14T22:13:20.000Z\"; };",
        "fixed ISO timestamp",
    );
    require_text(&fixture, "math.random = function () { return 0.5; };", "fixed random");
    require_text(&fixture, "Date: FixedDate,", "fixture injects Date");
    require_text(&fixture, "Math: fixedMath(),", "fixture injects Math");
    require_text(&fixture, "setTimeout: function () { return 0; },", "fixture disables timers");
    require_text(&fixture, "clearTimeout: function () {},", "fixture clears timers");
    assert_eq!(pad8(1), "00000001");
    assert_eq!(pad8(0), "00000000");
    assert_eq!(pad8(12345678), "12345678");
    assert_eq!(random_uuid(1), "00000001-0000-4000-8000-000000000000");
    assert_eq!(random_uuid(42), "00000042-0000-4000-8000-000000000000");
}

#[test]
fn large_fixture_seeds_sandbox_and_document_helpers() {
    let fixture = suite("tests/webtest-docs-large/02_fixture.js");
    for needle in [
        "function fixture() {",
        "var store = {};",
        "var doc = dom.makeDocument();",
        "var uuidCounter = 0;",
        "gbT: function (key, fallback) { return fallback; },",
        "localStorage: {",
        "removeItem: function (key) { delete store[key]; },",
        "clear: function () { Object.keys(store).forEach(function (key) { delete store[key]; }); },",
        "crypto: {",
        "randomUUID: function () {",
        "var context = h.loadModules(MODULES, sandbox);",
        "NS: context.window.DocsLarge,",
        "store: store,",
        "doc: doc,",
        "ctx: context,",
        "function article(fx, docId) {",
        "node.setAttribute(\"contenteditable\", \"true\");",
        "node.dataset.docId = docId || \"<a>\";",
        "fx.doc.body.appendChild(node);",
        "function registerNode(fx, id, node) {",
        "function titleInput(fx, value) {",
        "node.setAttribute(\"id\", \"docTitle\");",
        "function boot(fx) {",
        "fx.doc.dispatch(\"DOMContentLoaded\", {});",
        "function i18nKey(node) {",
        "return node.getAttribute(\"data-i18n\");",
        "module.exports = {",
    ] {
        require_text(&fixture, needle, "fixture contract");
    }
    require_text(&fixture, "return pad8(uuidCounter) + \"-0000-4000-8000-000000000000\";", "deterministic UUID shape");
    require_text(&fixture, "fixture,", "fixture exported");
    require_text(&fixture, "article,", "article exported");
    require_text(&fixture, "registerNode,", "registerNode exported");
    require_text(&fixture, "titleInput,", "titleInput exported");
    require_text(&fixture, "boot,", "boot exported");
    require_text(&fixture, "i18nKey,", "i18nKey exported");
}
