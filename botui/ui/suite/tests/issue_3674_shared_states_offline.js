#!/usr/bin/env node
"use strict";

/*
 * #3674 — Retail and KYC must paint loading, empty, filtered and denied
 * through the shared suite renderer (js/gb-states.js) instead of hardcoded
 * innerHTML. This harness boots both apps in the tiny offline DOM, runs the
 * same state contract against their hosts and checks the retry control keeps
 * issuing the original request.
 *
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
    const text = fallback === undefined || fallback === null ? String(key || "") : String(fallback);
    return text.replace(/\{(\w+)\}/g, (placeholder, name) => params?.[name] ?? placeholder);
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

function sandboxFor(document, routes, calls) {
    function resolveRoute(url) {
        const route = routes.get(url) || routes.get(String(url).split("?")[0]);
        const value = typeof route === "function" ? route(url) : route;
        return value && typeof value.then === "function"
            ? value
            : Promise.resolve(value || { ok: true, status: 200, data: [] });
    }
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout,
        clearTimeout,
        Intl,
        Date,
        Math,
        JSON,
        Promise,
        localStorage: { getItem() { return null; }, setItem() {} },
        __GB_SESSION__: { role: "admin" },
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    sandbox.GBAppLifecycle = { begin() {} };
    sandbox.GBAppKit = {
        escapeHtml: esc,
        showFeedback() {},
        switchTab() {},
        setStatValues() { return false; },
        showModal() {},
        hideModal() {},
        apiCallDetailed(appId, url) {
            calls.push(url);
            return resolveRoute(url);
        },
        apiCall(appId, url) {
            calls.push(url);
            return resolveRoute(url).then((result) => (result.ok ? result.data : null));
        },
    };
    return vm.createContext(sandbox);
}

function bootRetail(routes, calls) {
    const document = mini.createDocument();
    ["stock-tbody", "branches-tbody", "promos-tbody", "suppliers-tbody",
        "top-products-list", "branch-performance", "stock-alerts", "pricing-grid",
        "retail-stock-scope", "retail-branch-filter"].forEach((id) => {
        const tag = id.endsWith("tbody") ? "tbody" : id === "retail-branch-filter" ? "select" : "div";
        element(document, tag, id);
    });
    const context = sandboxFor(document, routes, calls);
    vm.runInContext(src("js/gb-states.js"), context, { filename: "js/gb-states.js" });
    vm.runInContext(src("retail/retail-metrics.js"), context, { filename: "retail/retail-metrics.js" });
    vm.runInContext(src("retail/retail-states.js"), context, { filename: "retail/retail-states.js" });
    vm.runInContext(src("retail/retail-dashboard.js"), context, { filename: "retail/retail-dashboard.js" });
    vm.runInContext(src("retail/retail.js"), context, { filename: "retail/retail.js" });
    return { document, app: context.window._retail, context };
}

function bootKyc(routes, calls) {
    const document = mini.createDocument();
    ["verifications-grid", "kyc-signatures-tbody", "kyc-certificates-grid",
        "kyc-review-detail"].forEach((id) => {
        element(document, id === "kyc-signatures-tbody" ? "tbody" : "div", id);
    });
    const context = sandboxFor(document, routes, calls);
    vm.runInContext(src("js/gb-states.js"), context, { filename: "js/gb-states.js" });
    vm.runInContext(src("kyc/kyc.js"), context, { filename: "kyc/kyc.js" });
    return { document, app: context.window._kyc, context };
}

/* ------------------------------------------------------------ one contract */

function blocks(host) {
    return host.querySelectorAll(STATE_BLOCK);
}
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
    assert(host.querySelectorAll(selector).length === expected,
        "expected " + expected + " " + selector + " rows");
}

/* ---------------------------------------------------------------- retail */

const DENIED_TEXT = "Branch access was denied. The filter stays empty instead of showing every branch.";
const RETAIL_EMPTY = "No stock entries for this branch and period.";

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
    assert(stock.querySelector(".retail-empty") === null,
        "the filtered state fell back to a legacy .retail-empty node");

    clearFilters.click();
    assert(app.state.currentBranch === "all", "clearing the filter did not reset the branch scope");
    loading(stock);
    await flush();
    empty(stock, RETAIL_EMPTY);
    assert(stockCalls() === beforeFiltered + 1, "clearing the filter did not issue exactly one stock request");

    const deniedCalls = () => calls.filter((url) => url.indexOf("/api/retail/stock") === 0).length;
    const beforeDenied = deniedCalls();
    routes.set("/api/retail/stock", () => ({ ok: false, status: 403, data: null, error: "HTTP 403" }));
    await app.loadStock();
    await flush();
    const retry = denied(stock, DENIED_TEXT);
    assert(deniedCalls() === beforeDenied + 1, "the denied request was not issued once");

    routes.set("/api/retail/stock", () => ({ ok: true, status: 200, data: [] }));
    retry.click();
    loading(stock);
    await flush();
    empty(stock, RETAIL_EMPTY);
    assert(deniedCalls() === beforeDenied + 2, "retry did not issue the original stock request again");
});

test("#4091 reports known low and unverified stock for the current inventory scope", async function () {
    const routes = new Map();
    const b1 = { id: "b1", name: "Branch One" };
    const b2 = { id: "b2", name: "Branch Two" };
    routes.set("/api/retail/branches", { ok: true, status: 200, data: [b1, b2] });
    routes.set("/api/retail/stock", { ok: true, status: 200, data: [
        { sku: "A", branch_id: b1.id, available: null, min: 5 },
    ] });
    const boot = bootRetail(routes, []);
    await flush();
    const app = boot.app;
    const dashboard = boot.document.getElementById("stock-alerts");
    const stock = boot.document.getElementById("stock-tbody");
    const metrics = boot.context.GBRetailMetrics;
    assert(dashboard.textContent.includes("No SKUs could be assessed"), "all unknown stock must be explicit");
    assert(!dashboard.textContent.includes("All stock OK"), "unknown stock must not show success");
    assert(metrics.statValues(app.state)["stat-low-stock"] === "—", "no comparable readings produce no count");
    const warning = dashboard.querySelector("[data-retail-stock-link]");
    assert(warning.getAttribute("data-retail-stock-link") === "A" &&
        warning.getAttribute("data-retail-stock-branch") === b1.id, "unknown warning identifies SKU and branch");
    assert(stock.textContent.includes("Verify reading"), "the inventory row uses the same classifier");

    routes.set("/api/retail/stock", { ok: true, status: 200, data: [
        { sku: "A", branch_id: b1.id, available: 9, min: 5 },
        { sku: "B", branch_id: b2.id, available: 0, min: 5 },
        { sku: "A", branch_id: b2.id, available: " ", min: 5 },
    ] });
    await app.loadStock();
    const links = dashboard.querySelectorAll("[data-retail-stock-link]");
    assert(links.length === 2, "only low and unverified rows link to inventory");
    assert(dashboard.textContent.includes("Known low stock: 1") &&
        dashboard.textContent.includes("Need verification: 1"), "both totals are visible");
    assert(links[0].getAttribute("data-retail-stock-link") === "B" &&
        links[1].getAttribute("data-retail-stock-branch") === b2.id, "links use the correct branch for duplicate SKUs");

    const stale = deferred();
    routes.set("/api/retail/stock?branch_id=b2&period=today", () => stale.promise);
    app.filterBranch(b2.id);
    app.filterBranch(b1.id);
    await flush();
    stale.release({ ok: true, status: 200, data: [
        { sku: "A", branch_id: b2.id, min: 5 },
    ] });
    await flush();
    assert(dashboard.textContent.includes("All stock OK"), "only the new branch's healthy readings are shown");
    assert(!dashboard.querySelector("[data-retail-stock-link]"), "late warnings from the other branch stay hidden");
});

/* --------------------------------------------------------------- pricing */

const PRICING_EMPTY = "No Pricing Rules";
const PRICING_DESC = "Configure price tiers and branch-specific pricing";

test("retail pricing empty state uses gbStates instead of the legacy .retail-empty node", async function () {
    const calls = [];
    const routes = new Map();
    const boot = bootRetail(routes, calls);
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
    assert(grid.querySelector(".retail-empty") === null,
        "legacy .retail-empty node is still rendered in the pricing panel");
    assert(grid.querySelector("h3") === null,
        "legacy hardcoded pricing heading is still rendered in the pricing panel");

    app.state.branches = [{
        id: "b1", code: "B1", name: "Branch One",
        pricing_rules: [{ name: "Downtown retail margin", margin: 25, min_margin: 10, markup: 1.3 }],
    }];
    app.renderPricing();
    rows(grid, ".retail-card", 1);
    assert(grid.querySelector(".retail-empty") === null,
        "legacy .retail-empty node survived a pricing data render");
    assert(grid.querySelector(".retail-card h4").textContent.trim() === "Downtown retail margin",
        "pricing card lost its rule name");
});

/* ------------------------------------------------------------------- kyc */

const KYC_DENIED = "KYC data unavailable";
const KYC_EMPTY = "No Verifications";

test("kyc paints loading, empty and denied through gbStates", async function () {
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

    const deniedCalls = () => calls.filter((url) => url.indexOf("/api/kyc/verifications") === 0).length;
    const beforeDenied = deniedCalls();
    routes.set("/api/kyc/verifications", () => ({ ok: false, status: 403, data: null, error: "HTTP 403" }));
    await app.loadVerifications();
    await flush();
    const retry = denied(grid, KYC_DENIED);
    assert(deniedCalls() === beforeDenied + 1, "the denied request was not issued once");

    routes.set("/api/kyc/verifications", () => ({ ok: true, status: 200, data: [] }));
    retry.click();
    loading(grid);
    await flush();
    empty(grid, KYC_EMPTY);
    assert(deniedCalls() === beforeDenied + 2, "retry did not issue the original verification request again");
});

test("kyc signatures and certificates use the same empty contract", async function () {
    const calls = [];
    const routes = new Map();
    const boot = bootKyc(routes, calls);
    const app = boot.app;
    const signatures = boot.document.getElementById("kyc-signatures-tbody");
    const certificates = boot.document.getElementById("kyc-certificates-grid");

    await app.loadSignatures();
    await flush();
    empty(signatures, "No documents awaiting signature");

    await app.loadCertificates();
    await flush();
    empty(certificates, "No digital certificates found");
});

test("shared filtered state copy exists in all ten locale catalogs", async function () {
    const langs = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const keys = ["gb-state-filtered-title", "gb-state-filtered-desc", "gb-state-clear-filters"];
    langs.forEach((lang) => {
        const catalog = fs.readFileSync(
            path.join(SUITE, "..", "..", "..", "botlib", "locales", lang, "common.ftl"), "utf8");
        keys.forEach((key) => {
            assert(catalog.indexOf(key + " = ") !== -1,
                lang + "/common.ftl is missing " + key);
        });
    });
});

(async function main() {
    for (const pending of pendingTests) await pending;
    console.log("issue #3674 shared states offline: " + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
})();
