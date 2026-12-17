//! Rust port of botui/ui/suite/tests/webtest-slides-large/02_sandbox.js.
//! The JavaScript file is a Node `vm` fixture helper for 13_delta_vm.js.
//! Rust cannot execute that VM sandbox, so this port pins the fixture contract
//! and verifies the modules it loads exist; runtime VM execution is a gap.

use super::support::{exists, require_all, require_text, suite};

const SANDBOX_JS: &str = "tests/webtest-slides-large/02_sandbox.js";

const MODULES: &[&str] = &[
    "slides/modules/01_state.js",
    "slides/modules/13_delta.js",
];

#[test]
fn sandbox_fixture_modules_thenables_and_stubs() {
    let src = suite(SANDBOX_JS);
    require_all(
        &src,
        &[
            "var MODULES = [",
            "  \"slides/modules/01_state.js\",",
            "  \"slides/modules/13_delta.js\",",
            "function thenable(value, failed) {",
            "function defaultResponse() {",
            "ok: true,",
            "status: 200,",
            "json: function () { return thenable({ ok: true }); },",
            "function fixture(options) {",
            "var calls = { fetch: [], refresh: [], toast: [], registered: [], listeners: [] };",
            "__SLIDES_PRESENTATION_ID: \"deck-fixture\",",
            "getSlidesPresentationId: function () { return \"deck-fixture\"; },",
            "refreshSlideView: function (index) { calls.refresh.push(index); },",
            "GBToasts: {",
            "show: function (scope, message, kind) {",
            "calls.toast.push({ scope: scope, message: message, kind: kind });",
            "GBDocDelta: {",
            "register: function (kind, fn) {",
            "calls.registered.push({ kind: kind, fn: fn });",
            "var ctx = h.loadModules(MODULES, sandbox);",
            "function bodyAt(fx, index) {",
            "var raw = fx.calls.fetch[index].opts.body;",
            "return JSON.parse(raw);",
        ],
        "02_sandbox fixture contract",
    );
    require_all(
        &src,
        &[
            "module.exports = {",
            "  MODULES,",
            "  thenable,",
            "  defaultResponse,",
            "  fixture,",
            "  bodyAt,",
        ],
        "02_sandbox exports",
    );
    assert_eq!(MODULES.len(), 2, "sandbox loads two modules");
    for rel in MODULES {
        assert!(exists(&format!("botui/ui/suite/{rel}")), "sandbox module exists: {rel}");
        assert!(
            !suite(rel).is_empty(),
            "sandbox module is non-empty: {rel}"
        );
    }
    require_all(
        &src,
        &[
            "document: {",
            "getElementById: function (id) {",
            "querySelector: function () { return null; },",
            "addEventListener: function (name) { calls.listeners.push(name); },",
            "window: {",
            "fetch: function (url, opts) {",
            "calls.fetch.push({ url: url, opts: opts || {} });",
        ],
        "02_sandbox DOM/fetch stubs",
    );
}
