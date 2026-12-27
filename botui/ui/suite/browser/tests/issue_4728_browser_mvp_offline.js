/* #4728 offline regression: Browser app MVP (URL/tabs/navigation, bookmarks+
 * session history, screenshot/task panel, localized strings, sample fixture).
 * Source contracts + locale parity; no server, browser or network required. */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

function check(condition, label) {
    assert.ok(condition, label);
}

const html = read("botui/ui/suite/browser/browser.html");
const inline = read("botui/ui/suite/browser/browser-inline.js");
const library = read("botui/ui/suite/browser/browser-library.js");
const capture = read("botui/ui/suite/browser/browser-capture.js");
const agentic = read("botui/ui/suite/browser/browser-agentic.js");
const nav = read("botui/ui/suite/browser/browser-nav.js");
const tabs = read("botui/ui/suite/browser/browser-tabs.js");
const controls = read("botui/ui/suite/browser/browser-controls.js");
const chrome = read("botui/ui/suite/browser/browser-chrome.css");

const rustLibrary = read("botserver/crates/botbrowser/src/library.rs");
const rustLibraryTests = read("botserver/crates/botbrowser/src/library_tests.rs");
const rustRoutes = read("botserver/crates/botbrowser/src/api/configure_routes.rs");
const rustHandlers = read("botserver/crates/botbrowser/src/api/handle_library.rs");
const rustTabs = read("botserver/crates/botbrowser/src/api/handle_tabs.rs");
const rustNavigation = read("botserver/crates/botbrowser/src/navigation.rs");

check(html.includes("/suite/browser/browser-library.js") && html.includes("/suite/browser/browser-capture.js"),
    "library and capture modules are loaded");
check(html.includes('id="btn-library"') && html.includes('id="browser-library-panel"'),
    "bookmarks/history button and panel exist");
check(html.includes('id="browser-bookmarks-list"') && html.includes('id="browser-history-list"'),
    "bookmarks and history lists exist");
check(html.includes('id="browser-history-clear"') && html.includes('id="browser-fixture-load"'),
    "history clear and sample fixture actions exist");
check(html.includes('id="browser-url-suggestions"') && html.includes('list="browser-url-suggestions"'),
    "address bar has bookmarks/history suggestions");
check(html.includes('data-i18n-title="browser-action-bookmark"') &&
    html.includes('data-i18n-title="browser-library"'),
    "toolbar controls carry localized title keys");
check(html.includes('data-i18n="browser-bookmarks"') &&
    html.includes('data-i18n="browser-history"') &&
    html.includes('data-i18n="browser-fixture-load"'),
    "new visible labels use i18n keys");
check(html.includes('data-i18n="browser-start-title"') &&
    html.includes('data-i18n-aria-label="browser-quick-links"'),
    "start page labels use i18n keys");

// Open URL, tabs and navigation.
check(nav.includes("function notifyVisited(page)") && nav.includes("ctx.onVisited(page.url || \"\", page.title || \"\")"),
    "successful navigation reports visited page");
check(nav.includes("else if (!/^[a-z][a-z0-9+.-]*:/i.test(url)") && nav.includes('url = "https://" + url'),
    "bare host URLs open as https instead of a search");
check(tabs.includes("ctx.onTabClosed") && inline.includes("reopenTab") && controls.includes('lower === "t"'),
    "closed tabs can be reopened");
check(inline.includes("history: [], historyIndex: -1"), "per-tab history remains");
check(controls.includes('btn-library') && controls.includes('command && lower === "h"'),
    "library button and shortcut are wired");

// Bookmarks and session history.
check(library.includes('var BOOKMARK_KEY = "gb-browser-bookmarks"') &&
    library.includes('var HISTORY_KEY = "gb-browser-history"'),
    "bookmarks and history are persisted locally");
check(library.includes("function addBookmark") && library.includes("function recordVisit"),
    "bookmark and visit recording exist");
check(library.includes("if (exists) return;") && library.includes("bookmarks.some(function (item) { return item.url === url; })"),
    "bookmark/fixture merge is idempotent by URL");
check(library.includes('syncWrite("/bookmarks", "POST"') && library.includes('syncWrite("/history", "POST"'),
    "bookmarks/history sync with browser API");
check(library.includes('request("/fixtures/seed", { method: "POST"') &&
    library.includes("function loadFixture()"),
    "sample fixture is loaded on demand");
check(library.includes("browser-history-item") === false && library.includes("browser-library-item"),
    "library rows render with accessible buttons");
check(chrome.includes(".browser-library-panel") && chrome.includes(".browser-library-item"),
    "library panel styles use theme tokens");
check(library.indexOf("var(--") === -1 && !/color:\s*#/.test(chrome.slice(chrome.indexOf(".browser-library-panel"))),
    "no ad-hoc colors in library styles");

// Screenshot and browser task.
check(capture.includes('fetch("/api/browser/session"') &&
    capture.includes('+ "/screenshot"') && capture.includes("X-Browser-Capability"),
    "screenshot uses the browser session API with capability");
check(capture.includes("cleanupSession") && capture.includes('method: "DELETE"'),
    "screenshot closes the temporary session");
check(capture.includes("browser-screenshot-no-page") &&
    capture.includes("browser-screenshot-capture-failed"),
    "screenshot failure states are localized");
check(agentic.includes("function authHeaders()") && agentic.includes("credentials: 'same-origin'"),
    "task panel requests carry session credentials");
check(agentic.includes("browser-task-title") && agentic.includes("browser-task-start") &&
    agentic.includes("browser-task-required") && agentic.includes("browser-task-plan"),
    "task panel UI strings are localized");
check(agentic.includes("browser-memory-title") && agentic.includes("browser-memory-ask"),
    "memory panel UI strings are localized");

// Backend library, fixture and documented tab/navigation routes.
check(rustLibrary.includes("pub const SAMPLE_BRANCH_ID") && rustLibrary.includes("pub fn fixture_id"),
    "fixture branch scope and deterministic ids exist");
check(rustLibrary.includes("Uuid::new_v5") && rustLibrary.includes("format!(\"gb-sample:{branch}:browser:{key}\")"),
    "fixture ids derive from branch and sample namespace");
check(rustLibrary.includes("self.bookmarks.iter().any(|item| item.id == id)") &&
    rustLibrary.includes("self.history.iter().any(|item| item.id == id)"),
    "fixture seed is idempotent by deterministic id");
check(rustLibrary.includes("owner_user_id") || rustLibrary.includes("LibraryScope"),
    "library records are scoped by verified owner/branch");
check(rustLibrary.includes("validate_navigation_url") &&
    rustLibrary.includes("MAX_BOOKMARKS") && rustLibrary.includes("MAX_HISTORY"),
    "library validates URLs and bounds storage");
check(rustLibraryTests.includes("fixture_seed_is_idempotent_and_preserves_user_records") &&
    rustLibraryTests.includes("library_scopes_are_isolated_by_owner_and_branch"),
    "offline Rust tests cover idempotence and tenant isolation");
check(rustRoutes.includes('"/api/browser/bookmarks"') &&
    rustRoutes.includes('"/api/browser/bookmarks/:id"') &&
    rustRoutes.includes('"/api/browser/history"') &&
    rustRoutes.includes('"/api/browser/history/:id"') &&
    rustRoutes.includes('"/api/browser/fixtures/seed"'),
    "bookmark, history and fixture routes are registered");
check(rustHandlers.includes("list_bookmarks") && rustHandlers.includes("record_visit") &&
    rustHandlers.includes("seed_fixture"),
    "library HTTP handlers exist");
check(rustRoutes.includes('"/api/browser/tabs/:id/navigate"') &&
    rustRoutes.includes('"/api/browser/tabs/:id/screenshot"') &&
    rustRoutes.includes('"/api/browser/tabs/:id/back"') &&
    rustRoutes.includes('"/api/browser/tabs/:id/forward"') &&
    rustRoutes.includes('"/api/browser/tabs/:id/refresh"'),
    "documented tab navigate/screenshot/history aliases exist");
check(rustTabs.includes("handle_back") && rustTabs.includes("handle_forward") &&
    rustTabs.includes("handle_refresh") && rustNavigation.includes("history.back()"),
    "tab history actions are implemented");

// No forbidden production patterns in owned Rust files.
for (const [name, source] of [
    ["library.rs", rustLibrary],
    ["handle_library.rs", rustHandlers],
    ["navigation.rs", rustNavigation]
]) {
    check(!/\.unwrap\(\)|\.expect\(|panic!\(|todo!\(|unimplemented!\(|#\[allow/.test(source),
        `${name} has no unwrap/expect/panic/allow`);
}

// Every new key exists in all ten locale catalogs with the same key set.
const newKeys = [
    "browser-start-title", "browser-quick-links", "browser-quick-general-bots",
    "browser-quick-github", "browser-quick-docs", "browser-library",
    "browser-bookmarks", "browser-bookmarks-empty", "browser-bookmark-removed",
    "browser-help-library", "browser-history", "browser-history-empty",
    "browser-history-clear", "browser-history-cleared", "browser-history-removed",
    "browser-url-suggestions", "browser-reopen-empty", "browser-fixture-load",
    "browser-fixture-ready", "browser-fixture-failed", "browser-screenshot-no-page",
    "browser-screenshot-capturing", "browser-screenshot-capture-failed",
    "browser-memory-title", "browser-memory-fact-placeholder",
    "browser-memory-fact-domain", "browser-memory-remember",
    "browser-memory-needs-page", "browser-memory-ask-title",
    "browser-memory-question-placeholder", "browser-memory-ask",
    "browser-memory-answering", "browser-memory-answer-failed",
    "browser-memory-empty", "browser-memory-unavailable", "browser-task-title",
    "browser-task-goal", "browser-task-goal-placeholder", "browser-task-policy",
    "browser-task-default-policy", "browser-task-budget", "browser-task-steps",
    "browser-task-start", "browser-task-starting", "browser-task-required",
    "browser-task-failed", "browser-task-plan", "browser-task-done",
    "browser-task-complete", "browser-task-step-detail", "browser-vm-tab",
    "browser-vm-controlled", "browser-vm-badge", "browser-vm-shared",
    "browser-vm-close", "browser-vm-open", "browser-vm-open-title",
    "browser-vm-name", "browser-vm-connecting", "browser-vm-status",
    "browser-vm-open-failed", "browser-vm-disconnected"
];
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
    const catalog = read(`botlib/locales/${locale}/suite-browser.ftl`);
    for (const key of newKeys) {
        check(catalog.includes(`\n${key} = `), `${locale} catalog has ${key}`);
    }
}

// Files stay within the repository size budget where practical.
for (const rel of [
    "botui/ui/suite/browser/browser-library.js",
    "botui/ui/suite/browser/browser-capture.js",
    "botui/ui/suite/browser/browser-agentic.js",
    "botui/ui/suite/browser/browser-inline.js",
    "botserver/crates/botbrowser/src/library.rs",
    "botserver/crates/botbrowser/src/library_tests.rs",
    "botserver/crates/botbrowser/src/navigation.rs"
]) {
    const lines = read(rel).split("\n").length;
    check(lines <= 450, `${rel} has ${lines} lines (<=450)`);
}

console.log("issue 4728 browser MVP offline checks passed");
