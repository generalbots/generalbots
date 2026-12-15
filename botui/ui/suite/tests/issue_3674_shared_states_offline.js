#!/usr/bin/env node
"use strict";
/*
 * #3674 — Retail, KYC, Learn and Fraud paint loading, empty, filtered, denied
 * and retry through the shared suite renderer (js/gb-states.js). Each app boots
 * in the tiny offline DOM and retry must repeat the original request once.
 * Run: node botui/ui/suite/tests/issue_3674_shared_states_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");
const SUITE = path.resolve(__dirname, "..");
const STATE_BLOCK = "[data-gb-states-block]";
function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}
function t(key, fallback, params) {
    let text = fallback === undefined || fallback === null ? String(key || "") : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}
function esc(value) {
    return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}
async function flush() {
    for (let i = 0; i < 24; i += 1) await Promise.resolve();
    await new Promise((resolve) => setImmediate(resolve));
    for (let i = 0; i < 8; i += 1) await Promise.resolve();
}
const results = { pass: 0, fail: 0 };
const pendingTests = [];
function test(name, fn) {
    pendingTests.push((async function () {
        try {
            await fn();
            results.pass += 1;
            console.log("[PASS] " + name);
        } catch (error) {
            results.fail += 1;
            console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
        }
    })());
}
function element(document, tag, id) {
    const node = document.createElement(tag || "div");
    if (id) node.setAttribute("id", id);
    document.body.appendChild(node);
    return node;
}
function deferred() {
    let release;
    const promise = new Promise((resolve) => { release = resolve; });
    return { promise, release };
}
function fetchStub(routes, calls) {
    return function (url) {
        calls.push(String(url));
        const route = routes.get(String(url).split("?")[0]);
        const value = typeof route === "function" ? route(url) : route;
        return Promise.resolve(value === undefined ? [] : value).then((body) => {
            const status = body && body.status ? body.status : 200;
            const ok = !(body && body.ok === false) && status < 400;
            const data = body && Object.prototype.hasOwnProperty.call(body, "data") ? body.data : body;
            return { ok: ok, status: status, json: async () => data, text: async () => (ok ? JSON.stringify(data) : "") };
        });
    };
}
function sandboxFor(document, routes, calls) {
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout, clearTimeout, Intl, Date, Math, JSON, Promise,
        localStorage: { getItem() { return null; }, setItem() {} },
        __GB_SESSION__: { role: "admin" },
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    sandbox.escapeHtml = esc;
    sandbox.GBAppLifecycle = { begin() {} };
    sandbox.fetch = fetchStub(routes, calls);
    sandbox.GBAppKit = {
        escapeHtml: esc,
        showFeedback() {},
        switchTab() {},
        setStatValues() { return false; },
        showModal() {},
        hideModal() {},
        apiCallDetailed(appId, url) {
            calls.push(url);
            const route = routes.get(String(url).split("?")[0]);
            const value = typeof route === "function" ? route(url) : route;
            return Promise.resolve(value === undefined ? { ok: true, status: 200, data: [] } : value);
        },
        apiCall(appId, url) {
            return sandbox.GBAppKit.apiCallDetailed(appId, url).then((result) => (result.ok ? result.data : null));
        },
    };
    return vm.createContext(sandbox);
}
function run(context, relative) {
    vm.runInContext(src(relative), context, { filename: relative });
}
function bootRetail(routes, calls) {
    const document = mini.createDocument();
    ["stock-tbody", "branches-tbody", "promos-tbody", "suppliers-tbody", "top-products-list",
        "branch-performance", "stock-alerts", "pricing-grid", "retail-stock-scope",
        "retail-branch-filter"].forEach((id) => {
        const tag = id.endsWith("tbody") ? "tbody" : id === "retail-branch-filter" ? "select" : "div";
        element(document, tag, id);
    });
    const context = sandboxFor(document, routes, calls);
    run(context, "js/gb-states.js");
    run(context, "retail/retail-states.js");
    run(context, "retail/retail-dashboard.js");
    run(context, "retail/retail.js");
    return { document, app: context.window._retail };
}
function bootKyc(routes, calls) {
    const document = mini.createDocument();
    ["verifications-grid", "kyc-signatures-tbody", "kyc-certificates-grid", "kyc-review-detail"]
        .forEach((id) => element(document, id === "kyc-signatures-tbody" ? "tbody" : "div", id));
    const context = sandboxFor(document, routes, calls);
    run(context, "js/gb-states.js");
    run(context, "kyc/kyc.js");
    return { document, app: context.window._kyc };
}
function bootLearn(routes, calls) {
    const document = mini.createDocument();
    ["la-courses-grid", "la-certs-grid", "la-badges-grid", "la-stats-list", "la-stat-hours",
        "la-stat-completed", "la-stat-streak", "la-stat-badges"].forEach((id) => element(document, "div", id));
    const context = sandboxFor(document, routes, calls);
    context.setTimeout = () => 0;
    run(context, "js/gb-states.js");
    run(context, "learn/learn-states.js");
    run(context, "learn/learn-app.js");
    return { document, app: context.window._learnApp };
}
function bootFraud(routes, calls) {
    const document = mini.createDocument();
    ["transactionsTableContainer", "rulesTableContainer", "blocklistTableContainer", "reportsContainer",
        "fraudQueue", "fraudDetail", "fraudQueueCount", "fraudAssistant", "statBlocked", "statReview",
        "statFalsePositive", "statAnalyzed", "toast"].forEach((id) => element(document, "div", id));
    element(document, "select", "filterStatus");
    const context = sandboxFor(document, routes, calls);
    context.fetch = fetchStub(routes, calls);
    context.gbFormatCurrency = (value) => "R$ " + Number(value || 0).toFixed(2);
    context.gbFormatDateTime = (value) => String(value || "");
    context.setTimeout = () => 0;
    run(context, "js/gb-states.js");
    run(context, "fraud/fraud-states.js");
    run(context, "fraud/fraud-review.js");
    run(context, "fraud/fraud.js");
    return { document, app: context.window._fraudApp };
}
/* ------------------------------------------------------------ one contract */
function blocks(host) { return host.querySelectorAll(STATE_BLOCK); }
function singleBlock(host) {
    const list = blocks(host);
    assert(list.length === 1, "expected exactly one shared state block, found " + list.length);
    return list[0];
}
function titleOf(block) {
    const node = block.querySelector(".empty-state-title");
    assert(node, "shared state block has no .empty-state-title");
    return node.textContent.trim();
}
function loading(host) {
    const block = singleBlock(host);
    assert(block.getAttribute("data-gb-states-block") === "loading", "block is not loading");
    assert(block.getAttribute("role") === "status", "loading block is not a status region");
    assert(block.getAttribute("aria-live") === "polite", "loading block is not polite");
    assert(host.getAttribute("aria-busy") === "true", "host is not aria-busy while loading");
    assert(block.querySelectorAll(".skeleton").length > 0, "loading block has no skeleton");
    return block;
}
function empty(host, expectedTitle) {
    const block = singleBlock(host);
    assert(block.getAttribute("data-gb-states-block") === "empty", "block is not empty");
    assert(block.getAttribute("role") === "status", "empty block is not a status region");
    assert(host.getAttribute("aria-busy") === null, "host stayed aria-busy after empty");
    assert(titleOf(block) === expectedTitle, "empty title was " + JSON.stringify(titleOf(block)) +
        ", expected " + JSON.stringify(expectedTitle));
    assert(!block.querySelector(".empty-state-action"), "empty state unexpectedly offers retry");
    return block;
}
function denied(host, expectedTitle) {
    const block = singleBlock(host);
    assert(block.getAttribute("data-gb-states-block") === "error", "denied block is not error");
    assert(block.getAttribute("role") === "alert", "denied block is not an alert");
    assert(block.getAttribute("aria-live") === "assertive", "denied block is not assertive");
    assert(host.getAttribute("aria-busy") === null, "host stayed aria-busy after denial");
    assert(titleOf(block) === expectedTitle, "denied title was " + JSON.stringify(titleOf(block)) +
        ", expected " + JSON.stringify(expectedTitle));
    const retry = block.querySelector(".empty-state-action");
    assert(retry, "denied block has no retry control");
    assert(retry.textContent.trim() === "Try again", "retry label is not the shared label");
    return retry;
}
function filtered(host, expectedTitle) {
    const block = singleBlock(host);
    assert(block.getAttribute("data-gb-states-block") === "filtered", "block is not filtered");
    assert(block.getAttribute("role") === "status", "filtered block is not a status region");
    assert(block.getAttribute("aria-live") === "polite", "filtered block is not polite");
    assert(host.getAttribute("aria-busy") === null, "host stayed aria-busy after filtering");
    assert(titleOf(block) === expectedTitle, "filtered title was " + JSON.stringify(titleOf(block)) +
        ", expected " + JSON.stringify(expectedTitle));
    const clear = block.querySelector(".empty-state-action");
    assert(clear, "filtered block offers no way out of the filter");
    assert(clear.textContent.trim() === "Clear filters", "filtered action label was " +
        JSON.stringify(clear.textContent.trim()));
    return clear;
}
function rows(host, selector, expected) {
    assert(blocks(host).length === 0, "stale shared state block left over data rows");
    assert(host.querySelectorAll(selector).length === expected, "expected " + expected + " " + selector + " rows");
}
async function deniedRetry(host, calls, url, load, routes, emptyTitle, deniedTitle) {
    const count = () => calls.filter((item) => item.indexOf(url) === 0).length;
    const before = count();
    routes.set(url, { ok: false, status: 403, data: null });
    await load();
    await flush();
    const retry = denied(host, deniedTitle);
    assert(count() === before + 1, "the denied request was not issued once");
    routes.set(url, { ok: true, status: 200, data: [] });
    retry.click();
    loading(host);
    await flush();
    empty(host, emptyTitle);
    assert(count() === before + 2, "retry did not issue the original request again");
}
const DENIED_TEXT = "Branch access was denied. The filter stays empty instead of showing every branch.";
const RETAIL_EMPTY = "No stock entries for this branch and period.";
const PRICING_EMPTY = "No Pricing Rules", PRICING_DESC = "Configure price tiers and branch-specific pricing";
const KYC_DENIED = "KYC data unavailable", KYC_EMPTY = "No Verifications";
test("retail paints loading, empty, filtered and denied through gbStates", async function () {
    const calls = [];
    const routes = new Map();
    const boot = bootRetail(routes, calls);
    const app = boot.app;
    const stock = boot.document.getElementById("stock-tbody");
    await flush();
    const gate = deferred();
    routes.set("/api/retail/stock", () => gate.promise);
    const pending = app.loadStock();
    loading(stock);
    gate.release({ ok: true, status: 200, data: [] });
    await pending;
    await flush();
    empty(stock, RETAIL_EMPTY);
    app.state.branches = [
        { id: "b1", code: "B1", name: "Branch One" },
        { id: "b2", code: "B2", name: "Branch Two" },
    ];
    app.state.currentBranch = "b1";
    app.state.stock = [
        { sku: "SKU-1", product: "Tea", branch_id: "b1", branch_name: "Branch One", available: 4, min: 2 },
        { sku: "SKU-2", product: "Coffee", branch_id: "b2", branch_name: "Branch Two", available: 1, min: 2 },
    ];
    app.renderStock();
    rows(stock, "tr[data-retail-key]", 1);
    assert(stock.querySelector("tr[data-retail-key]").getAttribute("data-retail-key") === "SKU-1",
        "filtered stock did not keep only the selected branch row");
    app.state.stock = [{ sku: "SKU-2", product: "Coffee", branch_id: "b2" }];
    const stockCalls = () => calls.filter((url) => url.indexOf("/api/retail/stock") === 0).length;
    const beforeFiltered = stockCalls();
    app.renderStock();
    const clearFilters = filtered(stock, "No matching results");
    assert(stock.querySelector(".retail-empty") === null, "the filtered state fell back to a legacy .retail-empty node");
    clearFilters.click();
    assert(app.state.currentBranch === "all", "clearing the filter did not reset the branch scope");
    loading(stock);
    await flush();
    empty(stock, RETAIL_EMPTY);
    assert(stockCalls() === beforeFiltered + 1, "clearing the filter did not issue exactly one stock request");
    await deniedRetry(stock, calls, "/api/retail/stock", app.loadStock, routes, RETAIL_EMPTY, DENIED_TEXT);
});
test("retail pricing empty state uses gbStates instead of the legacy .retail-empty node", async function () {
    const boot = bootRetail(new Map(), []);
    const app = boot.app;
    const grid = boot.document.getElementById("pricing-grid");
    await flush();
    grid.innerHTML = '<div class="retail-empty"><h3>Loading pricing rules...</h3></div>';
    app.state.branches = [];
    app.state.currentBranch = "all";
    app.renderPricing();
    const block = empty(grid, PRICING_EMPTY);
    assert(block.getAttribute("aria-live") === "polite", "pricing empty block is not polite");
    const desc = block.querySelector(".empty-state-message");
    assert(desc, "pricing empty block has no description");
    assert(desc.textContent.trim() === PRICING_DESC, "pricing empty description was " +
        JSON.stringify(desc.textContent.trim()) + ", expected " + JSON.stringify(PRICING_DESC));
    assert(grid.querySelector(".retail-empty") === null, "legacy .retail-empty node is still rendered");
    assert(grid.querySelector("h3") === null, "legacy hardcoded pricing heading is still rendered");
    app.state.branches = [{
        id: "b1", code: "B1", name: "Branch One",
        pricing_rules: [{ name: "Downtown retail margin", margin: 25, min_margin: 10, markup: 1.3 }],
    }];
    app.renderPricing();
    rows(grid, ".retail-card", 1);
    assert(grid.querySelector(".retail-card h4").textContent.trim() === "Downtown retail margin",
        "pricing card lost its rule name");
});
test("kyc paints loading, empty and denied, and its table shares the empty contract", async function () {
    const calls = [];
    const routes = new Map();
    const boot = bootKyc(routes, calls);
    const app = boot.app;
    const grid = boot.document.getElementById("verifications-grid");
    await flush();
    const gate = deferred();
    routes.set("/api/kyc/verifications", () => gate.promise);
    const pending = app.loadVerifications();
    loading(grid);
    gate.release({ ok: true, status: 200, data: [] });
    await pending;
    await flush();
    empty(grid, KYC_EMPTY);
    app.renderVerifications([{ id: "case-1", status: "approved", kind: "Identity check" }]);
    rows(grid, ".kyc-card", 1);
    app.renderVerifications([]);
    empty(grid, KYC_EMPTY);
    await deniedRetry(grid, calls, "/api/kyc/verifications", app.loadVerifications, routes, KYC_EMPTY, KYC_DENIED);
    await app.loadSignatures();
    await flush();
    empty(boot.document.getElementById("kyc-signatures-tbody"), "No documents awaiting signature");
    await app.loadCertificates();
    await flush();
    empty(boot.document.getElementById("kyc-certificates-grid"), "No digital certificates found");
});
test("learn courses, certifications and badges share loading, empty and retry", async function () {
    const calls = [];
    const routes = new Map([
        ["/api/learn/courses", []],
        ["/api/learn/certifications", []],
        ["/api/learn/progress", {}],
    ]);
    const boot = bootLearn(routes, calls);
    const app = boot.app;
    const grid = boot.document.getElementById("la-courses-grid");
    await flush();
    empty(grid, "No Courses Available");
    empty(boot.document.getElementById("la-certs-grid"), "No Certifications");
    empty(boot.document.getElementById("la-badges-grid"), "No badges earned yet");
    const gate = deferred();
    routes.set("/api/learn/courses", () => gate.promise);
    const pending = app.loadCourses();
    loading(grid);
    gate.release({ ok: true, status: 200, data: [{ id: "c1", title: "Safety", difficulty: "beginner" }] });
    await pending;
    await flush();
    rows(grid, ".learn-app-card", 1);
    await deniedRetry(grid, calls, "/api/learn/courses", app.loadCourses, routes, "No Courses Available",
        "Learn content unavailable");
});
test("fraud tables and review queue share empty, filtered, denied and retry states", async function () {
    const calls = [];
    const routes = new Map([
        ["/api/fraud/transactions", []],
        ["/api/fraud/rules", []],
        ["/api/fraud/blocklist", []],
        ["/api/fraud/reports", []],
        ["/api/fraud/events", []],
    ]);
    const boot = bootFraud(routes, calls);
    const app = boot.app;
    const table = boot.document.getElementById("transactionsTableContainer");
    const queue = boot.document.getElementById("fraudQueue");
    const filter = boot.document.getElementById("filterStatus");
    await flush();
    empty(table, "No transactions found");
    empty(boot.document.getElementById("rulesTableContainer"), "No rules configured");
    empty(boot.document.getElementById("blocklistTableContainer"), "Blocklist is empty");
    empty(boot.document.getElementById("reportsContainer"), "No reports generated");
    empty(queue, "No flagged transactions.");
    routes.set("/api/fraud/transactions", [
        { id: "t1", amount: 10, status: "review", created_at: "2026-12-14" },
        { id: "t2", amount: 20, status: "approved", created_at: "2026-12-14" },
    ]);
    await app.loadTransactions();
    await flush();
    rows(table, "tbody tr", 2);
    filter.value = "blocked";
    filter.dispatchEvent({ type: "change", target: filter });
    filtered(table, "No matching results").click();
    assert(filter.value === "", "clearing the filtered state did not reset the status filter");
    rows(table, "tbody tr", 2);
    const tableCalls = () => calls.filter((url) => url.indexOf("/api/fraud/transactions") === 0).length;
    const beforeDenied = tableCalls();
    routes.set("/api/fraud/transactions", { ok: false, status: 403, data: null });
    await app.loadTransactions();
    await flush();
    const retry = denied(table, "You do not have permission to view this fraud data.");
    routes.set("/api/fraud/transactions", [{ id: "t1", amount: 10, status: "review" }]);
    retry.click();
    loading(table);
    await flush();
    rows(table, "tbody tr", 1);
    assert(tableCalls() === beforeDenied + 2, "denied retry did not repeat the table request exactly once");
    const eventCalls = () => calls.filter((url) => url.indexOf("/api/fraud/events") === 0).length;
    const beforeError = eventCalls();
    routes.set("/api/fraud/events", { ok: false, status: 500, data: null });
    await app.loadEvents();
    await flush();
    const block = singleBlock(queue);
    assert(block.getAttribute("role") === "alert", "the failed signals feed is not an alert");
    assert(titleOf(block) === "Signals are unavailable. Flagged transactions could not be loaded.",
        "the failed signals feed does not name the failure");
    const queueRetry = block.querySelector("[data-retry-events]");
    assert(queueRetry, "the failed signals feed offers no retry control");
    assert(eventCalls() === beforeError + 1, "the failed signals feed was not requested once");
    routes.set("/api/fraud/events", [
        { id: "ev1", created_at: "2026-12-14T09:00:00Z", risk_score: 80, action_taken: "review" },
        { id: "ev2", created_at: "2026-12-14T08:00:00Z", risk_score: 60, triggered_rules: ["Velocity"] },
        { id: "ev3", action_taken: "allow" },
    ]);
    queueRetry.click();
    await flush();
    rows(queue, "[data-event-id]", 2);
    assert(boot.document.getElementById("fraudQueueCount").textContent === "2 awaiting review",
        "the recovered queue does not report the real count");
    assert(eventCalls() === beforeError + 2, "queue retry did not repeat the signals request exactly once");
});
test("shared state copy exists in all ten locale catalogs", async function () {
    const langs = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const keys = ["gb-state-loading", "gb-state-empty-title", "gb-state-empty-desc", "gb-state-error-title",
        "gb-state-error-desc", "gb-state-retry", "gb-state-filtered-title", "gb-state-filtered-desc",
        "gb-state-clear-filters", "fraud-access-denied", "fraud-access-denied-desc"];
    langs.forEach((lang) => {
        const root = path.join(SUITE, "..", "..", "..", "botlib", "locales", lang);
        const catalog = fs.readFileSync(path.join(root, "common.ftl"), "utf8") +
            fs.readFileSync(path.join(root, "suite-apps-extra.ftl"), "utf8");
        keys.forEach((key) => {
            assert(catalog.indexOf(key + " = ") !== -1, lang + " catalogs are missing " + key);
        });
    });
});
(async function main() {
    for (const pending of pendingTests) await pending;
    console.log("issue #3674 shared states offline: " + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
})();
