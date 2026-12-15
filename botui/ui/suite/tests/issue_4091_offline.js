#!/usr/bin/env node
"use strict";

/*
 * #4091 — a missing inventory reading must never look like a passed check.
 *
 * One classifier drives the low-stock KPI, the dashboard alert list and the
 * link to the affected inventory row. The states are: unloaded, empty,
 * unmeasurable, mixed, partial, low and healthy. Only a nonempty, fully
 * checked set may claim "All stock OK".
 *
 * Run: node botui/ui/suite/tests/issue_4091_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");

function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => undefined);
    return chain;
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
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

const results = { pass: 0, fail: 0 };
async function test(name, fn) {
    try {
        await fn();
        results.pass += 1;
        console.log("[PASS] " + name);
    } catch (error) {
        results.fail += 1;
        console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
    }
}

function element(document, tag, id) {
    const node = document.createElement(tag || "div");
    node.setAttribute("id", id);
    document.body.appendChild(node);
    return node;
}

function metricsModule() {
    const document = mini.createDocument();
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 0; },
        clearTimeout() {},
        Promise, Date, Math, JSON, Number,
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("retail/retail-metrics.js"), context, { filename: "retail/retail-metrics.js" });
    return sandbox.GBRetailMetrics;
}

function bootRetail() {
    const document = mini.createDocument();
    ["stat-revenue", "stat-orders", "stat-low-stock", "stat-promos",
        "stock-alerts", "top-products-list", "branch-performance",
        "stock-tbody", "pricing-grid", "retail-stock-scope"].forEach((id) => element(document, "div", id));
    element(document, "select", "retail-branch-filter");
    element(document, "select", "retail-period-filter");

    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 0; },
        clearTimeout() {},
        setInterval() { return 0; },
        clearInterval() {},
        Promise, Date, Math, JSON, Intl, Number, String, Object, Array, RegExp,
        GBAppLifecycle: { begin() {} },
        gbT: t,
        GBAppKit: {
            escapeHtml: esc,
            showFeedback() {},
            switchTab() {},
            setStatValues(values) {
                Object.keys(values).forEach((id) => {
                    const node = document.getElementById(id);
                    if (node) node.textContent = String(values[id]);
                });
            },
            apiCallDetailed() { return Promise.resolve({ ok: false, status: 0, data: null }); },
        },
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    ["js/gb-states.js", "retail/retail-states.js", "retail/retail-metrics.js",
        "retail/retail-dashboard.js", "retail/retail.js"].forEach((file) => {
        vm.runInContext(src(file), context, { filename: file });
    });
    return { retail: sandbox._retail, document, metrics: sandbox.GBRetailMetrics };
}

function alertText(h) {
    return h.document.getElementById("stock-alerts").textContent;
}
function alertLinks(h) {
    return h.document.getElementById("stock-alerts").querySelectorAll("[data-retail-stock-link]");
}
function statText(h, id) {
    return h.document.getElementById(id).textContent;
}

function ready(h, stock, branch) {
    const state = h.retail.state;
    state.branches = [
        { id: "b1", code: "B1", name: "Downtown" },
        { id: "b2", code: "B2", name: "Airport" },
    ];
    state.currentBranch = branch || "all";
    state.branchDenied = false;
    state.stockError = false;
    state.stockLoaded = true;
    state.stock = stock;
    h.retail.updateStats();
    h.retail.renderDashboard();
}

/* ----------------------------------------------------------- classifier */

function classifyEveryShape() {
    const M = metricsModule();
    const cases = [
        [null, "unknown", "null available"],
        [undefined, "unknown", "absent available"],
        ["", "unknown", "blank available"],
        ["not a number", "unknown", "invalid available"],
        [{ available: 4 }, "unknown", "missing min"],
        [{ min: 5 }, "unknown", "missing available"],
        [{ available: 0, min: 5 }, "low", "a valid zero is a real reading against five"],
        [{ available: "0", min: "5" }, "low", "numeric strings count"],
        [{ available: 5, min: 5 }, "low", "equality with the threshold is low"],
        [{ available: 6, min: 5 }, "ok", "above the threshold is healthy"],
    ];
    cases.forEach((entry) => {
        const row = entry[0];
        const value = row && typeof row === "object" ? row.available : row;
        const minimum = row && typeof row === "object" ? row.min : (row === null ? null : 5);
        assert.strictEqual(M.classify(row && typeof row === "object" ? row : { available: value, min: minimum }),
            entry[1], entry[2]);
    });
    assert.strictEqual(M.classify({ available: 0, min: 5 }), "low", "zero available against five is low");
}

function assessmentStates() {
    const M = metricsModule();
    assert.strictEqual(M.stockAssessment([], false).state, "unloaded", "no successful load yet");
    assert.strictEqual(M.stockAssessment([], true).state, "empty", "a successful empty list");
    assert.strictEqual(M.stockAssessment([{ available: null, min: 5 }], true).state, "unmeasurable",
        "no row could be assessed");
    assert.strictEqual(M.stockAssessment([{ available: 6, min: 5 }], true).state, "healthy",
        "a fully checked healthy set");
    const mixed = M.stockAssessment([
        { available: 6, min: 5 },
        { available: 2, min: 5 },
        { available: null, min: 5 },
    ], true);
    assert.strictEqual(mixed.state, "mixed", "one healthy, one low and one unknown");
    assert.strictEqual(mixed.low, 1, "the known low count is kept");
    assert.strictEqual(mixed.unknown, 1, "the unverified count is kept");
    assert.strictEqual(mixed.ok, 1, "the healthy count is kept");
    const partial = M.stockAssessment([{ available: 6, min: 5 }, { available: "", min: 5 }], true);
    assert.strictEqual(partial.state, "partial", "healthy rows plus an unverified row");
}

function kpiNeverClaimsAGreenZero() {
    const M = metricsModule();
    const unmeasured = M.statValues({
        stockLoaded: true, stock: [{ sku: "A-1", available: null, min: 5 }],
    });
    assert.strictEqual(unmeasured["stat-low-stock"], "—", "nothing assessed must not read 0");
    const mixed = M.statValues({
        stockLoaded: true,
        stock: [{ available: 2, min: 5 }, { available: null, min: 5 }],
    });
    assert.strictEqual(mixed["stat-low-stock"], "1", "a mixed set still reports its known low count");
    const healthy = M.statValues({ stockLoaded: true, stock: [{ available: 6, min: 5 }] });
    assert.strictEqual(healthy["stat-low-stock"], "0", "a fully checked healthy set may read 0");
    const empty = M.statValues({ stockLoaded: true, stock: [] });
    assert.strictEqual(empty["stat-low-stock"], "0", "a successful empty list is a real zero");
    const unloaded = M.statValues({ stock: [] });
    assert.strictEqual(unloaded["stat-low-stock"], "—", "an unloaded list is unavailable");
}

/* -------------------------------------------------------------- dashboard */

async function unmeasurableRowIsReportedWithLink() {
    const h = bootRetail();
    await flush();
    ready(h, [{ sku: "A-1", product: "Widget", available: null, min: 5, branch_id: "b1" }], "b1");

    assert.strictEqual(statText(h, "stat-low-stock"), "—", "the KPI must not claim zero");
    const text = alertText(h);
    assert(!/All stock OK/.test(text), "the alert must not give a green light: " + text);
    assert(/No stock reading could be assessed/.test(text), "the unassessed set is reported: " + text);
    assert(/Reading missing/.test(text), "the missing reading is named: " + text);
    const links = alertLinks(h);
    assert.strictEqual(links.length, 1, "the affected row is linked");
    assert.strictEqual(links[0].getAttribute("data-retail-stock-link"), "A-1", "the link targets the SKU");
    assert.strictEqual(links[0].getAttribute("data-retail-stock-branch"), "b1", "the link keeps the branch");
    assert(/Widget \(A-1\)/.test(text) && /b1/.test(text), "the exception includes SKU and branch: " + text);

    // A corrected reading refreshes the same row into a real success.
    ready(h, [{ sku: "A-1", product: "Widget", available: 6, min: 5, branch_id: "b1" }], "b1");
    assert.strictEqual(statText(h, "stat-low-stock"), "0", "the corrected reading is measured");
    assert(/All stock OK/.test(alertText(h)), "the corrected reading clears the warning");
}

async function loadFailureKeepsRetry() {
    const h = bootRetail();
    await flush();
    const state = h.retail.state;
    state.branches = [{ id: "b1", code: "B1", name: "Downtown" }];
    state.currentBranch = "b1";
    state.branchDenied = false;
    state.stockLoaded = false;
    state.stockError = true;
    state.stock = [];
    h.retail.updateStats();
    h.retail.renderDashboard();
    const text = alertText(h);
    assert(!/All stock OK/.test(text), "a load failure is not a green light");
    assert(/Try again/.test(text), "the load failure keeps its retry control: " + text);
}

async function mixedSetShowsBothCounts() {
    const h = bootRetail();
    await flush();
    ready(h, [
        { sku: "B-2", product: "Gadget", available: 9, min: 1, branch_id: "b1" },
        { sku: "A-1", product: "Widget", available: 2, min: 5, branch_id: "b1" },
        { sku: "U-3", product: "Sprocket", available: null, min: 5, branch_id: "b1" },
    ], "b1");

    assert.strictEqual(statText(h, "stat-low-stock"), "1", "the known low count stays visible");
    const text = alertText(h);
    assert(/1 low · 1 unverified/.test(text), "both counts are shown: " + text);
    assert(!/All stock OK/.test(text), "a mixed set cannot claim all healthy");
    const links = alertLinks(h);
    assert.strictEqual(links.length, 2, "one low link and one unverified link");
    assert.strictEqual(links[0].getAttribute("data-retail-stock-link"), "A-1", "the low row is linked first");
    assert.strictEqual(links[1].getAttribute("data-retail-stock-link"), "U-3", "the unverified row is linked");
    assert(!/B-2/.test(text), "the healthy row is not an exception: " + text);
}

async function partialSetReportsOnlyUnverified() {
    const h = bootRetail();
    await flush();
    ready(h, [
        { sku: "B-2", product: "Gadget", available: 9, min: 1, branch_id: "b1" },
        { sku: "U-3", product: "Sprocket", available: "not a number", min: 5, branch_id: "b1" },
    ], "b1");
    assert.strictEqual(statText(h, "stat-low-stock"), "—", "a partial set cannot claim zero low stock");
    assert(/Stock readings to verify: 1/.test(alertText(h)), "the unverified count is reported: " + alertText(h));
    assert(!/All stock OK/.test(alertText(h)), "a partial set is not a green light");
    assert.strictEqual(alertLinks(h).length, 1, "only the unverified row is linked");
    assert.strictEqual(alertLinks(h)[0].getAttribute("data-retail-stock-link"), "U-3", "the link targets the invalid row");
}

async function fullyHealthyListKeepsTheSuccessState() {
    const h = bootRetail();
    await flush();
    ready(h, [
        { sku: "B-2", product: "Gadget", available: 9, min: 1, branch_id: "b1" },
        { sku: "C-4", product: "Gizmo", available: 2, min: 1, branch_id: "b1" },
    ], "b1");

    assert.strictEqual(statText(h, "stat-low-stock"), "0", "a fully checked set reports zero low");
    assert(/All stock OK/.test(alertText(h)), "a nonempty fully checked set keeps its success state");
    assert.strictEqual(alertLinks(h).length, 0, "a healthy set has no exception links");
}

async function emptyListIsDistinctFromHealthy() {
    const h = bootRetail();
    await flush();
    ready(h, [], "b1");
    assert.strictEqual(statText(h, "stat-low-stock"), "0", "an empty success is a real zero");
    assert(/No stock entries/.test(alertText(h)), "an empty list explains itself instead of claiming OK");
    assert(!/All stock OK/.test(alertText(h)), "an empty list is not a green light");
}

async function unloadedListWaitsInsteadOfPassing() {
    const h = bootRetail();
    await flush();
    const state = h.retail.state;
    state.stock = [];
    state.stockLoaded = false;
    state.stockError = false;
    state.branchDenied = false;
    h.retail.updateStats();
    h.retail.renderDashboard();
    assert.strictEqual(statText(h, "stat-low-stock"), "—", "an unloaded list has no KPI value");
    assert(!/All stock OK/.test(alertText(h)), "an unloaded list cannot claim OK");
    assert(h.document.getElementById("stock-alerts").querySelector(".gb-states-loading"),
        "the alert region stays in its loading state");
}

async function branchSwitchDropsOnlyTheOtherBranchWarning() {
    const h = bootRetail();
    await flush();
    const stock = [
        { sku: "U-3", product: "Sprocket", available: null, min: 5, branch_id: "b1" },
        { sku: "L-9", product: "Bracket", available: 1, min: 5, branch_id: "b2" },
    ];
    ready(h, stock, "b1");
    assert.strictEqual(statText(h, "stat-low-stock"), "—", "branch b1 has only an unverified row");
    assert(!/Bracket/.test(alertText(h)), "the other branch warning is filtered out");
    assert(!/All stock OK/.test(alertText(h)), "the selected branch is unverified, not healthy");
    assert(/Sprocket \(U-3\)/.test(alertText(h)), "the selected branch's row is linked");

    ready(h, stock, "b2");
    assert.strictEqual(statText(h, "stat-low-stock"), "1", "branch b2 reports its real low count");
    assert(/Bracket \(L-9\)/.test(alertText(h)), "the selected branch's warning is shown");
    assert(!/Sprocket/.test(alertText(h)), "the previous branch's warning is gone");
    assert(!/All stock OK/.test(alertText(h)), "a real low row is not a green light");
}

async function main() {
    await test("classifier treats null, absent, blank and invalid readings as unknown", classifyEveryShape);
    await test("assessment distinguishes unloaded, empty, unmeasurable, mixed, partial and healthy", assessmentStates);
    await test("the KPI never reports a green zero for an unmeasurable set", kpiNeverClaimsAGreenZero);
    await test("a single unmeasurable row is reported and linked, not passed", unmeasurableRowIsReportedWithLink);
    await test("a mixed set shows the low count and the unverified count", mixedSetShowsBothCounts);
    await test("a partial set reports only the unverified reading", partialSetReportsOnlyUnverified);
    await test("a fully checked healthy list keeps the success state", fullyHealthyListKeepsTheSuccessState);
    await test("an empty successful list is distinct from a healthy one", emptyListIsDistinctFromHealthy);
    await test("an unloaded list waits instead of claiming OK", unloadedListWaitsInsteadOfPassing);
    await test("a load failure keeps its retry control", loadFailureKeepsRetry);
    await test("switching branches drops only the other branch's warning", branchSwitchDropsOnlyTheOtherBranchWarning);
    console.log("\n" + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
