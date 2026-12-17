//! Rust guard for botui/ui/suite/tests/webtest-office-search/02_sandbox.js.
//! The JS file only builds the stubbed window/document/fetch/timer sandbox used
//! by the search suites; it contains no assertions, so this module pins its
//! fixture contract and verifies every loaded module exists.

use super::support::{exists, read, require_text};

const SANDBOX: &str = "botui/ui/suite/tests/webtest-office-search/02_sandbox.js";

const MODULES: &[&str] = &[
    "js/command-palette-catalog.js",
    "js/command-palette-rank.js",
    "js/command-palette-editor.js",
    "js/command-palette-chat.js",
    "js/command-palette-nav.js",
    "js/command-palette.js",
    "js/gb-search.js",
];

#[test]
fn office_search_sandbox_exports_and_module_list_exist() {
    let src = read(SANDBOX);
    require_text(
        &src,
        "module.exports = { MODULES, FIXED_NOW, SyncThenable, GbEvent, create };",
        "sandbox exports",
    );
    for module in MODULES {
        require_text(&src, module, "sandbox MODULES entry");
        let rel = format!("botui/ui/suite/{module}");
        assert!(exists(&rel), "sandbox loads missing module {rel}");
    }
    require_text(
        &src,
        "var FIXED_NOW = Date.UTC(2026, 0, 15, 12, 0, 0);",
        "fixed clock",
    );
    require_text(&src, "2026-01-15T12:00:00.000Z", "fixed ISO date");
}

#[test]
fn office_search_sandbox_sync_thenable_and_event_contract() {
    let src = read(SANDBOX);
    for needle in [
        "function SyncThenable(value, rejected)",
        "SyncThenable.prototype.then = function (onOk, onErr)",
        "SyncThenable.prototype.catch = function (onErr)",
        "SyncThenable.prototype.finally = function (onDone)",
        "Shipped modules chain `.finally` after `.catch`",
        "function GbEvent(type)",
        "this.preventDefaultCalls = 0;",
        "this.stopPropagationCalls = 0;",
        "this.stopImmediatePropagationCalls = 0;",
        "GbEvent.prototype.preventDefault = function () { this.preventDefaultCalls++; };",
        "GbEvent.prototype.stopPropagation = function () { this.stopPropagationCalls++; };",
        "GbEvent.prototype.stopImmediatePropagation = function () { this.stopImmediatePropagationCalls++; };",
    ] {
        require_text(&src, needle, "sandbox thenable/event contract");
    }
}

#[test]
fn office_search_sandbox_fixture_options_and_fetch_routes() {
    let src = read(SANDBOX);
    for needle in [
        "function create(opts)",
        "var catalog = opts.catalog === undefined ? defaultCatalog() : opts.catalog;",
        "var searchResults = opts.searchResults === undefined ? defaultSearchResults() : opts.searchResults;",
        "var searchStatus = opts.searchStatus === undefined ? 200 : opts.searchStatus;",
        "var tourIds = opts.tourIds === undefined ? [] : opts.tourIds;",
        "if (url.indexOf(\"/api/apps/catalog\") === 0) {",
        "if (url.indexOf(\"/api/ui/search\") === 0) {",
        "var ok = searchStatus >= 200 && searchStatus < 300;",
        "return { ok: false, status: 404, json: function () {",
        "\"gb-access-token\": \"fixed-token\"",
        "launchFromMenu: function (appId, title, hxGet)",
        "openDeepLink: function (app, params, options)",
        "openDeepLink: function (app, params)",
        "prompt: function (text, callback)",
        "callback(opts.promptValue === undefined ? \"doc-42\" : opts.promptValue);",
        "fx.flushTimers = function () {",
        "fx.ctrlK = function () {",
        "fx.typeQuery = function (value) {",
        "fx.searchQuery = function (value) {",
        "fx.mountSearch = function () { win.GBUniversalSearch.mount(searchInput); };",
        "fx.searchPanel = function () { return doc.getElementById(\"gb-search-panel\"); };",
    ] {
        require_text(&src, needle, "sandbox fixture contract");
    }
    for app in ["docs", "slides", "sheet", "drive", "vibe-extra"] {
        require_text(&src, &format!("id: \"{app}\""), "default catalog app");
    }
    for result in ["Ada Lovelace", "Q3 variance.xlsx"] {
        require_text(&src, result, "default search result");
    }
}
