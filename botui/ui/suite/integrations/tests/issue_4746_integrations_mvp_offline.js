#!/usr/bin/env node
"use strict";
/* #4746 — offline contract checks for the Integrations MVP tabs:
 * API keys, webhooks, connectors, ETL jobs, connection sync, fixture and
 * localized catalogs. No browser, network, database or Vault access. */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../../..");
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function exists(rel) { return fs.existsSync(path.join(ROOT, rel)); }
function makeElement(extra) {
    return Object.assign({
        hidden: false,
        textContent: "",
        innerHTML: "",
        attrs: {},
        dataset: {},
        setAttribute: function (name, value) { this.attrs[name] = value; },
        addEventListener: function () {},
        contains: function () { return true; },
        focus: function () {},
        reset: function () {},
        querySelector: function () { return null; },
        classList: { toggle: function () {} },
        getAttribute: function (name) { return this.attrs[name] || null; }
    }, extra || {});
}
function loadModule(rel, sandbox) {
    var source = read(rel);
    vm.runInContext(source, sandbox, { filename: rel });
}
function namespaceSandbox(extra) {
    var sandbox = Object.assign({
        window: {},
        document: {
            cookie: "csrf_token=cookie-token",
            addEventListener: function () {},
            querySelectorAll: function () { return []; },
            querySelector: function () { return null; }
        },
        navigator: {},
        console: console,
        Promise: Promise,
        WeakMap: WeakMap,
        Map: Map,
        Set: Set,
        URL: URL,
        URLSearchParams: URLSearchParams,
        setTimeout: setTimeout,
        requestAnimationFrame: function (callback) { callback(); },
        Intl: Intl,
        Date: Date,
        Number: Number,
        Object: Object,
        Array: Array,
        String: String,
        Error: Error,
        encodeURIComponent: encodeURIComponent,
        decodeURIComponent: decodeURIComponent,
        fetch: function () { throw new Error("offline test must stub fetch"); }
    }, extra || {});
    sandbox.window.GBIntegrationsCatalog = {};
    vm.createContext(sandbox);
    return sandbox;
}

(function testMarkupContracts() {
    var html = read("botui/ui/suite/integrations/integrations.html");
    ["data-tab=\"access\"", "data-tab=\"etl\"", "data-panel=\"access\"", "data-panel=\"etl\"",
        "data-apikey-form", "data-webhook-form", "data-connector-form", "data-etl-form",
        "data-integrations-fixture", "data-integrations-fixture-status",
        "/suite/css/identity-tokens.css",
        "/suite/js/gb-modal.js",
        "/suite/integrations/integrations-access.css",
        "/suite/integrations/modules/13_access.js",
        "/suite/integrations/modules/14_etl.js",
        "/suite/integrations/modules/15_fixture.js"
    ].forEach(function (needle) {
        assert.ok(html.indexOf(needle) !== -1, "markup missing " + needle);
    });
    assert.ok(html.indexOf("integrations-access-tab") !== -1, "access tab label localized");
    assert.ok(html.indexOf("integrations-etl-tab") !== -1, "ETL tab label localized");
})();

(function testCsrfCookieFallback() {
    var sandbox = namespaceSandbox();
    loadModule("botui/ui/suite/integrations/modules/01_state.js", sandbox);
    var ns = sandbox.window.GBIntegrationsCatalog;
    assert.strictEqual(ns.csrfToken(), "cookie-token", "csrf_token cookie used when helper absent");
    sandbox.document.cookie = "a=1; csrf_token=first%20value; b=2";
    assert.strictEqual(ns.csrfToken(), "first value", "cookie value decoded");
    sandbox.window.GBSecurity = { getCsrfToken: function () { return "security-token"; } };
    assert.strictEqual(ns.csrfToken(), "security-token", "GBSecurity helper keeps precedence");
})();

(function testRevokeConfirmation() {
    var sandbox = namespaceSandbox();
    loadModule("botui/ui/suite/integrations/modules/01_state.js", sandbox);
    loadModule("botui/ui/suite/integrations/modules/09_lifecycle.js", sandbox);
    var ns = sandbox.window.GBIntegrationsCatalog;
    ns.getState = function () {
        return { connectors: [{ id: "one", display_name: "A & B", provider_slug: "demo" }] };
    };
    var root = { querySelectorAll: function () { return []; } };
    assert.match(ns.revokeImpactText(root, "one"), /uses A & B\./);
    root.querySelectorAll = function () { return [{ dataset: { provider: "demo" } }]; };
    assert.match(ns.revokeImpactText(root, "one"), /A & B is used by 1 automation.*0 other/);
})();

(function testFallbackInterpolation() {
    var sandbox = namespaceSandbox();
    loadModule("botui/ui/suite/integrations/modules/02a_render_test_cell.js", sandbox);
    var ns = sandbox.window.GBIntegrationsCatalog;
    ns.testDetails = {};
    ns.copyButton = function () { return ""; };
    ns.text = function (value, fallback) { return value || fallback || ""; };
    ns.escapeHtml = function (value) { return String(value === null || value === undefined ? "" : value); };
    var html = ns.buildTestCell({
        id: "conn-1", provider_slug: "github", last_test_status: "ready",
        last_tested_at: "2026-01-15T09:00:00Z", latency_ms: 42
    }, {
        statusBadge: function () { return "ready"; },
        relativeDate: function () { return ""; },
        formatDate: function () { return "today"; },
        expiryState: function () { return ""; }
    });
    assert.ok(html.indexOf("Latency: 42 ms") !== -1, "latency fallback interpolates without gbT");
    assert.ok(html.indexOf("{ $ms }") === -1, "literal placeholder is not rendered");
})();

(function testLoadModulesExportHooks() {
    var sandbox = namespaceSandbox();
    loadModule("botui/ui/suite/integrations/modules/13_access.js", sandbox);
    loadModule("botui/ui/suite/integrations/modules/14_etl.js", sandbox);
    loadModule("botui/ui/suite/integrations/modules/15_fixture.js", sandbox);
    var ns = sandbox.window.GBIntegrationsCatalog;
    ["installAccessPanel", "activateAccessPanel", "reloadAccessPanels",
        "installEtlPanel", "activateEtlPanel", "reloadEtlPanels",
        "installFixture", "loadFixture"
    ].forEach(function (name) {
        assert.strictEqual(typeof ns[name], "function", name + " exported");
    });
})();

async function testPanelRequests() {
    var requests = [];
    var sandbox = namespaceSandbox();
    loadModule("botui/ui/suite/integrations/modules/01_state.js", sandbox);
    loadModule("botui/ui/suite/integrations/modules/02a_render_test_cell.js", sandbox);
    loadModule("botui/ui/suite/integrations/modules/13_access.js", sandbox);
    loadModule("botui/ui/suite/integrations/modules/14_etl.js", sandbox);
    loadModule("botui/ui/suite/integrations/modules/15_fixture.js", sandbox);
    var ns = sandbox.window.GBIntegrationsCatalog;
    ns.escapeHtml = function (value) { return String(value === null || value === undefined ? "" : value); };
    ns.text = function (value, fallback) { return value || fallback || ""; };
    ns.titleCase = function (value) { return String(value || ""); };
    ns.announce = function () {};
    ns.context = { botId: "00000000-0000-0000-0000-000000000474" };
    ns.fetchContext = function () { return Promise.resolve(ns.context); };
    sandbox.fetch = async function () {
        return { ok: false, status: 503, json: async function () { return { code: "vault_unavailable" }; } };
    };
    await assert.rejects(ns.fetchJson("/api/user/integrations/webhooks", { method: "POST", body: {} }),
        function (error) { return error.status === 503 && error.code === "vault_unavailable"; });
    ns.fetchJson = function (url, options) {
        requests.push({ url: url, method: options && options.method || "GET" });
        if (url.indexOf("/fixture") !== -1) return Promise.resolve({ total_inserted: 9 });
        return Promise.resolve({ items: [] });
    };
    sandbox.window.gbT = function (_, fallback) { return fallback; };
    var cell = ns.buildTestCell({ latency_ms: 0 }, { expiryState: function () { return ""; } });
    assert.ok(cell.includes("Latency: 0 ms"), "unresolved Fluent placeholders get values");
    assert.match(ns.requestFailure({ status: 429 }, "failed"), /quota/);
    assert.match(ns.requestFailure({ status: 403 }, "failed"), /permission/);
    assert.match(ns.requestFailure({ code: "sample_scope_required", status: 403 }, "failed"), /sample workspace/);
    assert.match(ns.requestFailure({ code: "vault_unavailable", status: 503 }, "failed"), /Vault is unavailable/);
    assert.strictEqual(ns.requestFailure({ code: "storage_error", status: 503 }, "failed"), "failed");
    var state = {};
    ns.getState = function () { return state; };

    var list = makeElement();
    var status = makeElement();
    var root = makeElement({
        querySelector: function (selector) {
            if (selector.indexOf("list") !== -1 || selector.indexOf("view") !== -1) return list;
            if (selector.indexOf("status") !== -1) return status;
            if (selector.indexOf("error") !== -1) return makeElement();
            if (selector.indexOf("fixture") !== -1) return makeElement();
            return null;
        }
    });
    ns.activateAccessPanel(root);
    ns.activateEtlPanel(root);
    await new Promise(function (resolve) { setTimeout(resolve, 0); });
    assert.strictEqual(list.innerHTML, "", "empty lists leave the message to the live status region");
    var urls = requests.map(function (entry) { return entry.url; });
    assert.ok(urls.indexOf("/api/user/integrations/api-keys") !== -1, "API keys listed");
    assert.ok(urls.indexOf("/api/user/integrations/webhooks") !== -1, "webhooks listed");
    assert.ok(urls.indexOf("/api/user/integrations/connectors?bot_id=" + ns.context.botId) !== -1, "connectors listed with bot_id");
    assert.ok(urls.indexOf("/api/user/integrations/etl?bot_id=" + ns.context.botId) !== -1, "ETL jobs listed with bot_id");

    var originalFetch = ns.fetchJson;
    ns.fetchJson = function () {
        return Promise.resolve({ items: [{ id: "disabled", is_active: false, status: "disabled" }] });
    };
    ns.reloadAccessPanels(root);
    await new Promise(function (resolve) { setTimeout(resolve, 0); });
    assert.ok(list.innerHTML.includes("access-webhook-deliveries"), "disabled webhook history available");
    assert.ok(!list.innerHTML.includes("access-webhook-test"), "disabled webhook cannot send");
    ns.fetchJson = originalFetch;
    var reloads = [];
    ns.loadConnected = function () { reloads.push("connected"); };
    ns.reloadAccessPanels = function () { reloads.push("access"); };
    ns.reloadEtlPanels = function () { reloads.push("etl"); };
    ns.loadCatalog = function () { reloads.push("catalog"); };
    ns.loadSources = function () { reloads.push("sources"); };
    var fixtureStatus = makeElement();
    var fixtureRoot = makeElement({
        querySelector: function (selector) {
            if (selector === "[data-integrations-fixture-status]") return fixtureStatus;
            if (selector === "[data-integrations-fixture]") return makeElement();
            return null;
        }
    });
    await ns.loadFixture(fixtureRoot);
    assert.ok(requests.some(function (entry) {
        return entry.url === "/api/user/integrations/fixture" && entry.method === "POST";
    }), "fixture POST issued");
    assert.ok(fixtureStatus.textContent.indexOf("Sample integrations data is ready.") !== -1, "fixture success status shown");
    assert.ok(reloads.indexOf("connected") !== -1 && reloads.indexOf("access") !== -1 &&
        reloads.indexOf("etl") !== -1, "fixture reloads data panels");

    ns.fetchJson = function () {
        var error = new Error("forbidden");
        error.status = 403;
        return Promise.reject(error);
    };
    var forbiddenStatus = makeElement();
    var forbiddenRoot = makeElement({
        querySelector: function (selector) {
            if (selector === "[data-integrations-fixture-status]") return forbiddenStatus;
            return null;
        }
    });
    await ns.loadFixture(forbiddenRoot);
    assert.ok(forbiddenStatus.textContent.indexOf("Administrator access is required") !== -1, "403 reports admin requirement");
}

(function testBackendContracts() {
    var required = [
        "botserver/src/apps/integration_catalog/app_scope.rs",
        "botserver/src/apps/integration_catalog/access_keys.rs",
        "botserver/src/apps/integration_catalog/webhooks.rs",
        "botserver/src/apps/integration_catalog/connectors_routes.rs",
        "botserver/src/apps/integration_catalog/etl_routes.rs",
        "botserver/src/apps/integration_catalog/fixture.rs"
    ];
    required.forEach(function (rel) { assert.ok(exists(rel), rel + " exists"); });
    var routes = read("botserver/src/apps/integration_catalog/routes.rs");
    ["/api/user/integrations/api-keys", "/api/user/integrations/webhooks",
        "/api/user/integrations/connectors", "/api/user/integrations/etl",
        "/api/user/integrations/fixture"].forEach(function (route) {
        assert.ok(routes.indexOf(route) !== -1, "route registered: " + route);
    });

    var keys = read("botserver/src/apps/integration_catalog/access_keys.rs");
    assert.ok(keys.indexOf("hash_secret") !== -1, "API keys are hashed");
    assert.ok(keys.indexOf("revoked_at") !== -1 && keys.indexOf("key_prefix") !== -1, "key lifecycle fields used");
    assert.ok(keys.indexOf("value == \"user\"") !== -1, "scopes limited to user");

    var hooks = read("botserver/src/apps/integration_catalog/webhooks.rs");
    assert.ok(hooks.indexOf("validate_webhook_url") !== -1, "webhook URL validated");
    assert.ok(hooks.indexOf("webhook_vault_path") !== -1, "webhook signing secret uses Vault path");
    assert.ok(hooks.indexOf("webhook_deliveries") !== -1, "deliveries read from log");
    assert.ok(hooks.indexOf("put_secret") !== -1 && hooks.indexOf("delete_secret") !== -1, "Vault secret lifecycle handled");

    var connectors = read("botserver/src/apps/integration_catalog/connectors_routes.rs");
    assert.ok(connectors.includes("WHERE branch_id = $2 AND bot_id = $3") &&
        connectors.includes("WHERE id = $2 AND branch_id = $3 AND bot_id = $4"), "connector queries are branch/bot scoped");
    assert.ok(connectors.indexOf("key_is_secretish") !== -1, "secretish connector keys stripped");
    assert.ok(connectors.indexOf("last_test_status = 'ok'") !== -1 || connectors.indexOf("last_sync_status = 'success'") !== -1,
        "connector test/sync outcomes recorded");

    var etl = read("botserver/src/apps/integration_catalog/etl_routes.rs");
    assert.ok(etl.indexOf("e.branch_id = $1 AND e.bot_id = $2") !== -1, "ETL list is branch/bot scoped");
    assert.ok(etl.indexOf("branch_id") !== -1 && etl.indexOf("source == destination") !== -1, "ETL create validates distinct connectors");
    assert.ok(etl.indexOf("run_count = run_count + 1") !== -1, "ETL run increments run count");

    var fixture = read("botserver/src/apps/integration_catalog/fixture.rs");
    assert.ok(fixture.indexOf("Uuid::new_v5") !== -1, "fixture ids are deterministic UUID v5");
    assert.ok(fixture.indexOf("ON CONFLICT (id) DO NOTHING") !== -1, "fixture is idempotent");
    assert.ok(fixture.indexOf("require_workspace_admin") !== -1, "fixture is admin-only");
    assert.ok(fixture.indexOf("total_inserted") !== -1, "fixture reports insert count");
    assert.ok(fixture.includes("disabled:{api_key_id}"), "disabled key is unique and cannot authenticate");
    assert.ok(!/put_secret|hash_secret|fixture_api_secret/.test(fixture), "no usable credentials");
    assert.ok(fixture.includes("conn.transaction") && fixture.includes("if !sample_scope(&scope)"), "atomic sample-only seed");
    assert.ok(fixture.includes("sample_row") && !fixture.includes("@hourly"), "offline source row");

    var lifecycle = read("botserver/crates/botintegrations/src/handlers_lifecycle.rs");
    var biRoutes = read("botserver/crates/botintegrations/src/routes.rs");
    assert.ok(lifecycle.indexOf("pub async fn sync_connection") !== -1, "connection sync handler exists");
    assert.ok(biRoutes.indexOf("/integration-connections/:connection_id/sync") !== -1, "connection sync route registered");
})();

(function testLocaleParity() {
    var html = read("botui/ui/suite/integrations/integrations.html");
    var modules = ["13_access.js", "14_etl.js", "15_fixture.js"].map(function (name) {
        return read("botui/ui/suite/integrations/modules/" + name);
    }).join("\n");
    var keys = {};
    var htmlPattern = /data-i18n(?:-[a-z-]+)?="(integrations-[a-z0-9-]+)"/g;
    var match;
    while ((match = htmlPattern.exec(html)) !== null) keys[match[1]] = true;
    var jsPattern = /\bt\(\s*"(integrations-[a-z0-9-]+)"/g;
    while ((match = jsPattern.exec(modules)) !== null) keys[match[1]] = true;
    var keyList = Object.keys(keys).sort();
    assert.ok(keyList.length >= 90, "new integration keys referenced");
    var en = read("botlib/locales/en/integrations.ftl");
    var enAll = fs.readdirSync(path.join(ROOT, "botlib/locales/en")).filter(function (name) {
        return /\.ftl$/.test(name);
    }).map(function (name) {
        return read("botlib/locales/en/" + name);
    }).join("\n");
    keyList.forEach(function (key) {
        assert.ok(enAll.indexOf(key + " =") !== -1, "en missing " + key);
    });
    var marker = en.indexOf("# #4746");
    assert.ok(marker !== -1, "locale block marker present");
    var prefixes = ["integrations-access-", "integrations-apikeys-", "integrations-webhooks-",
        "integrations-etl-", "integrations-connectors-", "integrations-fixture-"];
    var mvpKeys = [];
    en.split(/\r?\n/).forEach(function (line) {
        var found = /^([a-zA-Z0-9_-]+)\s*=/.exec(line);
        if (!found) return;
        var key = found[1];
        if (prefixes.some(function (prefix) { return key.indexOf(prefix) === 0; }) ||
            ["integrations-copy-secret", "integrations-never", "integrations-connector-sync",
                "integrations-connector-syncing", "integrations-sync-needs-context",
                "integrations-sync-ready", "integrations-sync-completed", "integrations-sync-failed"
            ].indexOf(key) !== -1) {
            mvpKeys.push(key);
        }
    });
    assert.ok(mvpKeys.length >= 130, "new MVP keys defined in en");
    LOCALES.forEach(function (locale) {
        var dir = path.join(ROOT, "botlib/locales", locale);
        var text = fs.readdirSync(dir).filter(function (name) {
            return /\.ftl$/.test(name);
        }).map(function (name) {
            return fs.readFileSync(path.join(dir, name), "utf8");
        }).join("\n");
        var seen = {};
        text.split(/\r?\n/).forEach(function (line) {
            var found = /^([a-zA-Z0-9_-]+)\s*=/.exec(line);
            if (found) {
                assert.ok(!seen[found[1]], locale + " duplicate key " + found[1]);
                seen[found[1]] = true;
            }
        });
        mvpKeys.forEach(function (key) {
            assert.ok(read("botlib/locales/" + locale + "/integrations.ftl").indexOf(key + " =") !== -1,
                locale + " integrations.ftl missing " + key);
        });
        keyList.forEach(function (key) {
            assert.ok(seen[key], locale + " missing " + key);
        });
    });
})();

testPanelRequests().then(function () {
    console.log("PASS issue_4746_integrations_mvp_offline");
}).catch(function (error) {
    console.error(error);
    process.exitCode = 1;
});
