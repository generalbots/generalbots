"use strict";

// #3523 — offline contract for the Integrations setup pane.
//
// The shipped modules run in a Node `vm` (no browser, no server, no network).
// The checks keep a granted sign-in separate from an import: a dry run is a
// preview, only a finished non-dry job is verified, and a partial job exposes
// the retry that replays the same request through the idempotency ledger.

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MODULES = path.join(__dirname, "..", "integrations", "modules");
var PASS = 0;
var FAIL = 0;

function test(name, fn) {
    try {
        fn();
        PASS++;
    } catch (error) {
        FAIL++;
        console.error("FAIL " + name + ": " + (error && error.message));
    }
}

function assert(condition, message) {
    if (!condition) throw new Error(message || "assertion failed");
}

function t(key, fallback, params) {
    var text = fallback;
    Object.keys(params || {}).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
}

function loadModules() {
    var window = { gbT: t };
    var sandbox = {
        window: window,
        document: {
            readyState: "complete",
            addEventListener: function () {},
            getElementById: function () { return null; },
            querySelector: function () { return null; },
            querySelectorAll: function () { return []; }
        },
        console: console,
        Map: Map,
        Set: Set,
        Promise: Promise,
        JSON: JSON,
        Object: Object,
        Array: Array,
        String: String,
        Number: Number,
        Date: Date,
        RegExp: RegExp,
        Intl: Intl,
        setTimeout: function () {},
        requestAnimationFrame: function (fn) { fn(); }
    };
    ["01_state.js", "03_details_fields.js", "03c_setup_guide.js"].forEach(function (file) {
        var full = path.join(MODULES, file);
        vm.runInNewContext(fs.readFileSync(full, "utf8"), sandbox, { filename: full });
    });
    return window.GBIntegrationsCatalog;
}

var api = loadModules();

function provider() {
    return {
        id: "drive",
        name: "Drive",
        auth: {
            method: "oauth2",
            least_privilege: ["files.readonly", "drive.metadata.readonly"],
            scopes: ["drive.metadata.readonly", "drive.file"]
        },
        actions: []
    };
}

function stateWith(connection) {
    return {
        connectors: connection ? [connection] : [],
        providerMap: new Map(),
        files: {
            destination: { bucket: "bot.gbai", path: "imports" }
        }
    };
}

function connection() {
    return {
        id: "00000000-0000-0000-0000-000000000001",
        provider_slug: "drive",
        status: "active",
        last_test_status: "ready",
        last_test_detail: "",
        granted_scopes: ["drive.metadata.readonly"]
    };
}

function status(overrides) {
    return Object.assign({
        connection_id: "00000000-0000-0000-0000-000000000001",
        provider: "drive",
        auth_kind: "oauth2",
        permissions: { reviewed: true, reviewed_at: "2026-12-13T10:00:00Z", granted_scopes: [] },
        test: { status: "ready", tested_at: "2026-12-13T10:00:00Z", passed: true },
        target: "bot.gbai/imports",
        first_sync: {
            state: "not_started", supported: true, job_id: null, destination: null,
            dry_run: false, total: 0, imported: 0, skipped: 0, failed: 0,
            unresolved: 0, can_retry: false, retry_url: null, target_url: "/drive",
            updated_at: null
        },
        steps: [],
        latest_error: null
    }, overrides || {});
}

function render(sync, options) {
    var connectionRow = connection();
    var state = stateWith(connectionRow);
    api.setupStatus = {};
    api.setupStatus[connectionRow.id] = status(Object.assign({ first_sync: sync }, options || {}));
    return api.detailsHelpers.renderSetupGuide(provider(), state, null);
}

test("the permission review lists catalog scopes once and exposes the acknowledgement", function () {
    var html = render(status().first_sync);
    assert(html.indexOf("Required permissions") !== -1, "permission step is present");
    assert(html.indexOf("files.readonly") !== -1, "least-privilege item is shown");
    assert(html.split("<li>drive.metadata.readonly</li>").length === 2,
        "a scope declared twice is listed once");
    assert(html.indexOf("drive.file") !== -1, "a declared scope is shown");
    assert(html.indexOf("Permissions reviewed") !== -1, "reviewed state is shown");
});

test("a verified import shows counts and is not called a preview", function () {
    var html = render({
        state: "verified", supported: true, job_id: "job-1", destination: "bot.gbai/imports",
        dry_run: false, total: 10, imported: 7, skipped: 2, failed: 1, unresolved: 1,
        can_retry: false, retry_url: null, target_url: "/drive", updated_at: null
    });
    assert(html.indexOf("Import verified") !== -1, "verified badge is present");
    assert(html.indexOf("First sync verified") !== -1, "verified wording is present");
    assert(html.indexOf("7 imported") !== -1, "successful count is present");
    assert(html.indexOf("Open destination in Drive") !== -1, "target view link is present");
});

test("a dry run is a preview and never claims a verified import", function () {
    var html = render({
        state: "preview_ready", supported: true, job_id: "job-2", destination: "bot.gbai/imports",
        dry_run: true, total: 10, imported: 0, skipped: 0, failed: 0, unresolved: 0,
        can_retry: false, retry_url: null, target_url: "/drive", updated_at: null
    });
    assert(html.indexOf("Dry run planned 10 items") !== -1, "preview count is present");
    assert(html.indexOf("Nothing has been written yet") !== -1, "preview is explicit");
    assert(html.indexOf("Import verified") === -1, "a dry run is not an import");
});

test("a partial sync exposes success, failure and a retry of unresolved items", function () {
    var html = render({
        state: "partial", supported: true, job_id: "job-3", destination: "bot.gbai/imports",
        dry_run: false, total: 10, imported: 7, skipped: 1, failed: 2, unresolved: 2,
        can_retry: true, retry_url: "/api/transfers/job-3/retry", target_url: "/drive",
        updated_at: null
    });
    assert(html.indexOf("Partial sync: 7 imported, 2 failed, 1 skipped") !== -1, "counts are shown");
    assert(html.indexOf("Retry unresolved items") !== -1, "retry action is present");
    assert(html.indexOf("/api/transfers/job-3/retry") !== -1, "retry replays the same job");
});

test("a connector without a file sync says so instead of inventing one", function () {
    var html = render({
        state: "not_applicable", supported: false, job_id: null, destination: null,
        dry_run: false, total: 0, imported: 0, skipped: 0, failed: 0, unresolved: 0,
        can_retry: false, retry_url: null, target_url: null, updated_at: null
    }, { provider: "hubspot" });
    assert(html.indexOf("1 → 2") !== -1, "the pane renumbers to the steps that exist");
    assert(html.indexOf("Target location") === -1, "no destination step for a connector with no file sync");
    assert(html.indexOf("Preview first sync") === -1, "no first-sync step is invented");
    assert(html.indexOf("Test connection") !== -1, "the credential test remains available");
});

test("a disconnected provider offers Resume setup without a server call", function () {
    var html = api.detailsHelpers.renderSetupGuide(provider(), stateWith(null), null);
    assert(html.indexOf("Resume setup") !== -1, "resume action is present");
    assert(html.indexOf("Connect the account first") !== -1, "sign-in is separated from import");
});

console.log("integrations_setup_guide: " + PASS + " passed, " + FAIL + " failed");
process.exit(FAIL === 0 ? 0 : 1);
