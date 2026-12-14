#!/usr/bin/env node
"use strict";

/*
 * #3361 audit — two rows exercised offline in a tiny DOM:
 *
 * Row 5 (banking order retry):
 *   banking/modules/03_platforms_reconcile.js and
 *   banking/modules/06_reconcile_compare.js
 *   - a rejected manual match keeps both sides selected and painted, so the
 *     user can retry instead of re-selecting the pair;
 *   - a failed platform order fetch paints the panel in the "unavailable"
 *     state, keeps the dismiss control and the platform trigger for a retry,
 *     and reopening the panel really issues a second fetch;
 *   - the retry posts the same bank/platform pair (the server's idempotency
 *     key: UNIQUE (branch_id, bank_id, platform_id) + ON CONFLICT DO NOTHING),
 *     so a retry can never record the match twice.
 *
 * Row 7 (retail pricing after a branch switch):
 *   retail/retail.js — filterBranch() calls renderPricing(); the pricing grid
 *   must show only the selected branch's scoped pricing_rules (real DOM
 *   content, not just the presence of functions).
 *
 * Run: node botui/ui/suite/tests/issue_3361_banking_retail_offline.js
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
function fmtBRL(value) {
    const n = Number(value);
    return Number.isFinite(n) ? "R$ " + n.toFixed(2) : "—";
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

/* ---------------------------------------------------------------- banking */

function bootBanking(options) {
    const with06 = !!(options && options.with06);
    const document = mini.createDocument();
    ["bank-list", "plat-list", "bank-unmatched-count", "plat-unmatched-count",
        "reconcile-compare", "reconcile-compare-grid", "reconcile-compare-empty",
        "banking-platform-orders", "platforms-grid"].forEach((id) => element(document, "div", id));
    const confirm = element(document, "button", "reconcile-confirm");
    const reject = element(document, "button", "reconcile-reject");
    const status = element(document, "div", "reconcile-compare-status");

    const toasts = [];
    let handler = async () => ({ ok: true, status: 200, json: async () => ({}) });
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 0; },
        clearTimeout() {},
        Intl,
        Date,
        Math,
        JSON,
        Promise,
        fetch(url, request) { return handler(url, request || {}); },
        localStorage: { getItem() { return null; }, setItem() {} },
        __GB_SESSION__: { role: "admin" },
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;

    const context = vm.createContext(sandbox);
    vm.runInContext(src("banking/modules/01_core.js"), context, { filename: "banking/01_core.js" });
    const app = sandbox.BankingApp;
    app.esc = esc;
    app.fmtBRL = fmtBRL;
    app.toast = (message) => { toasts.push(String(message)); };
    vm.runInContext(src("banking/modules/03_platforms_reconcile.js"), context, { filename: "banking/03_platforms_reconcile.js" });
    if (with06) vm.runInContext(src("banking/modules/06_reconcile_compare.js"), context, { filename: "banking/06_reconcile_compare.js" });

    return {
        app,
        document,
        confirm,
        reject,
        status,
        toasts,
        setFetch(fn) { handler = fn; },
    };
}

function pairRows() {
    return [
        { id: "b1", description: "Bank line 1", amount: 100, date: "2026-12-01", platform: "Bank" },
        { id: "p1", order_id: "ORD-9001", description: "Order 9001", amount: 100, date: "2026-12-01", platform: "Shopify" },
    ];
}

async function row5RejectedMatch03() {
    const h = bootBanking({ with06: false });
    const app = h.app;
    app.state.reconcilePairs = pairRows();
    app.state.selectedBank = "b1";
    app.state.selectedPlat = "p1";
    let renders = 0;
    const original = app.renderReconcile;
    app.renderReconcile = function () { renders += 1; return original.apply(this, arguments); };
    h.setFetch(async () => ({ ok: false, status: 409, json: async () => ({ error: "duplicate match" }) }));

    await app.manualMatch();

    assert.strictEqual(app.state.selectedBank, "b1", "03: the rejected match keeps the bank side selected");
    assert.strictEqual(app.state.selectedPlat, "p1", "03: the rejected match keeps the platform side selected");
    assert(renders > 0, "03: the rejected match repaints the lists so the pair stays visible");
    assert(h.toasts.some((message) => /Match failed/i.test(message)), "03: the rejection is reported, got " + JSON.stringify(h.toasts));
    const selected = h.document.getElementById("bank-list").querySelector(".reconcile-item.selected");
    assert(selected && selected.getAttribute("data-id") === "b1", "03: the bank row is still painted as selected after rejection");
}

async function row5RejectedMatch06AndIdempotentRetry() {
    const h = bootBanking({ with06: true });
    const app = h.app;
    app.state.reconcilePairs = pairRows();
    app.state.selectedBank = "b1";
    app.state.selectedPlat = "p1";
    app.api = async () => ({ items: app.state.reconcilePairs });

    const bodies = [];
    const recorded = new Set();
    let attempts = 0;
    let phase = "lost";
    h.setFetch(async (url, request) => {
        if (/\/api\/banking\/reconcile\/match$/.test(url)) {
            const body = JSON.parse(request.body);
            bodies.push(body);
            attempts += 1;
            // Server contract: UNIQUE (branch_id, bank_id, platform_id) +
            // ON CONFLICT DO NOTHING, so the pair is the idempotency key.
            // First attempt persists but the response is lost (503); the UI
            // must keep the pair so the retry can hit the same key.
            recorded.add(body.bank_id + ":" + body.platform_id);
            if (phase === "lost") {
                phase = "retry";
                return { ok: false, status: 503, json: async () => ({ error: "response lost" }) };
            }
            return { ok: true, json: async () => ({ success: true }) };
        }
        if (/\/api\/banking\/reconcile\/matches$/.test(url)) {
            const items = Array.from(recorded).map((key) => {
                const parts = key.split(":");
                return { bank_id: parts[0], platform_id: parts[1] };
            });
            return { ok: true, json: async () => ({ items }) };
        }
        return { ok: true, json: async () => ({}) };
    });

    app.renderCompare();
    const grid = h.document.getElementById("reconcile-compare-grid");
    assert(/Bank line 1/.test(grid.textContent) && /Order 9001/.test(grid.textContent),
        "06: the pair is painted before the decision");

    await app.manualMatch();
    assert.strictEqual(app.state.selectedBank, "b1", "06: a rejected match keeps the bank side selected");
    assert.strictEqual(app.state.selectedPlat, "p1", "06: a rejected match keeps the platform side selected");
    assert.strictEqual(h.status.getAttribute("data-kind"), "error", "06: the rejection is shown as an error");
    assert(/could not be confirmed/i.test(h.status.textContent), "06: the rejection message is visible");
    assert.strictEqual(h.confirm.disabled, false, "06: confirm is enabled again so the pair can be retried");
    assert(/Bank line 1/.test(grid.textContent) && /Order 9001/.test(grid.textContent),
        "06: the rejected pair remains visible in the comparison grid");
    assert.strictEqual(bodies.length, 1, "06: the rejection sent one match request");

    await app.manualMatch();
    assert.strictEqual(bodies.length, 2, "06: the retry sends a second match request");
    assert.strictEqual(attempts, 2, "06: two attempts reached the server for the same pair");
    assert.deepStrictEqual(bodies[0], bodies[1], "06: retry reuses the same bank/platform idempotency key");
    assert.strictEqual(new Set(bodies.map((body) => body.bank_id + ":" + body.platform_id)).size, 1,
        "06: every attempt names the same pair");
    assert.strictEqual(recorded.size, 1, "06: retrying after a lost response records one match, not a duplicate");
    assert.strictEqual(app.state.selectedBank, null, "06: a confirmed match clears the selection");
    assert.strictEqual(app.state.selectedPlat, null, "06: a confirmed match clears the platform selection");
    assert.strictEqual(h.status.getAttribute("data-kind"), "success", "06: the confirmation is announced");
    assert(/still present after reload/i.test(h.status.textContent), "06: the confirmation is honest about persistence");
}

async function row5FailedOrderFetchAndRetry() {
    const h = bootBanking({ with06: true });
    const app = h.app;
    app.state.platforms = [{
        id: "p1", name: "Shopify", status: "synced", last_sync: "2026-12-10 09:00",
        order_count: 1, revenue: 42, pending_orders: 1, orders_supported: true,
    }];
    app.state.transactions = [];
    app.state.platformOrders = {};
    app.renderPlatforms();
    const platformGrid = h.document.getElementById("platforms-grid");
    assert(/View platform orders/i.test(platformGrid.textContent),
        "06: the platform card keeps its order trigger while the panel is unavailable");

    let calls = 0;
    let mode = "fail";
    h.setFetch(async (url) => {
        if (/\/api\/banking\/platforms\/p1\/orders$/.test(url)) {
            calls += 1;
            if (mode === "fail") return { ok: false, status: 502, json: async () => ({}) };
            return {
                ok: true,
                json: async () => ({
                    items: [{
                        id: "o1", order_id: "ORD-1", platform_id: "p1", amount: 42,
                        currency: "BRL", date: "2026-12-10", status: "paid",
                    }],
                }),
            };
        }
        return { ok: true, json: async () => ({}) };
    });

    const panel = h.document.getElementById("banking-platform-orders");
    await app.openPlatformOrders("p1");
    assert.strictEqual(panel.hidden, false, "order failure: the panel opens");
    assert.strictEqual(panel.getAttribute("data-state"), "unavailable", "order failure: the panel reports unavailable");
    assert.strictEqual(panel.getAttribute("aria-busy"), "false", "order failure: the loading state is cleared");
    assert(/does not expose a scoped order view/i.test(panel.textContent), "order failure: the reason is shown");
    assert(panel.querySelector("[data-orders-close]"), "order failure: the dismiss control is still offered");
    assert.strictEqual(calls, 1, "order failure: one fetch was attempted");

    app.closePlatformOrders();
    assert.strictEqual(panel.hidden, true, "order failure: dismissing the panel returns to the platform card");
    mode = "ok";
    await app.openPlatformOrders("p1");
    assert.strictEqual(calls, 2, "order retry: reopening the panel really retries the fetch");
    assert.strictEqual(panel.getAttribute("data-state"), "ready", "order retry: the retried fetch reaches the ready state");
    assert(/ORD-1/.test(panel.textContent), "order retry: the scoped order is rendered");
    assert.strictEqual(panel.querySelectorAll(".banking-orders-item").length, 1, "order retry: one scoped order row");
}

/* ----------------------------------------------------------------- retail */

function bootRetail() {
    const document = mini.createDocument();
    const grid = element(document, "div", "pricing-grid");
    grid.innerHTML = '<div class="retail-empty">stale pricing</div>';
    const note = element(document, "p", "retail-stock-scope");
    element(document, "select", "retail-branch-filter");
    element(document, "select", "retail-period-filter");

    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 0; },
        clearTimeout() {},
        setInterval() { return 0; },
        clearInterval() {},
        Promise,
        Date,
        Math,
        JSON,
        Intl,
        GBAppLifecycle: { begin() {} },
        gbT: t,
        GBAppKit: {
            escapeHtml: esc,
            showFeedback() {},
            switchTab() {},
            setStatValues() {},
            apiCallDetailed() { return Promise.resolve({ ok: false, status: 0, data: null }); },
        },
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("js/gb-states.js"), context, { filename: "js/gb-states.js" });
    vm.runInContext(src("retail/retail-states.js"), context, { filename: "retail/retail-states.js" });
    vm.runInContext(src("retail/retail-metrics.js"), context, { filename: "retail/retail-metrics.js" });
    vm.runInContext(src("retail/retail.js"), context, { filename: "retail/retail.js" });
    return { retail: sandbox._retail, document, grid, note };
}

function branchFixture() {
    return [
        {
            id: "b1", code: "B1", name: "Downtown", stock_value: 1000,
            pricing_rules: [{ name: "Downtown retail margin", margin: 25, min_margin: 10, markup: 1.3 }],
        },
        {
            id: "b2", code: "B2", name: "Airport", stock_value: 2000,
            pricing_rules: [{ name: "Airport duty free margin", margin: 40, min_margin: 15, markup: 1.7 }],
        },
        { id: "b3", code: "B3", name: "Outlet", stock_value: 500, pricing_rules: [] },
    ];
}

async function row7RetailPricingAfterBranchSwitch() {
    const h = bootRetail();
    await flush();
    h.retail.state.branches = branchFixture();

    h.retail.filterBranch("b1");
    assert.strictEqual(h.retail.state.currentBranch, "b1", "retail: the branch switch is recorded");
    assert(!/stale pricing/.test(h.grid.textContent), "retail: the old grid is replaced");
    assert(/Downtown retail margin/.test(h.grid.textContent), "retail: the selected branch's pricing rule is rendered");
    assert(!/Airport duty free margin/.test(h.grid.textContent), "retail: another branch's pricing rule is not rendered");
    assert.strictEqual(h.grid.querySelectorAll(".retail-card").length, 1, "retail: exactly one scoped pricing card");
    assert(/25%/.test(h.grid.textContent), "retail: the margin value is rendered, got " + h.grid.textContent);
    assert(/1.3×/.test(h.grid.textContent), "retail: the markup value is rendered");
    assert(/^Downtown/.test(h.note.textContent), "retail: the scope note names the selected branch");

    h.retail.filterBranch("b2");
    assert(/Airport duty free margin/.test(h.grid.textContent), "retail: switching branch re-renders the other rule");
    assert(!/Downtown retail margin/.test(h.grid.textContent), "retail: the previous branch's rule is gone");
    assert.strictEqual(h.grid.querySelectorAll(".retail-card").length, 1, "retail: still one scoped pricing card");

    h.retail.filterBranch("b3");
    assert(/No Pricing Rules/.test(h.grid.textContent), "retail: a branch with no rules renders the empty pricing state");
    assert.strictEqual(h.grid.querySelectorAll(".retail-card").length, 0, "retail: no stale cards remain");

    h.retail.filterBranch("all");
    assert(/Downtown retail margin/.test(h.grid.textContent), "retail: all branches include Downtown");
    assert(/Airport duty free margin/.test(h.grid.textContent), "retail: all branches include Airport");
    assert.strictEqual(h.grid.querySelectorAll(".retail-card").length, 2, "retail: two rules for all branches");
    await flush();
    assert.strictEqual(h.grid.querySelectorAll(".retail-card").length, 2,
        "retail: late stock/promo responses do not overwrite the pricing grid");
}

async function main() {
    await test("row 5 · 03 keeps a rejected pair selected and repaints the lists", row5RejectedMatch03);
    await test("row 5 · 06 rejects without losing selection and retries one idempotency key", row5RejectedMatch06AndIdempotentRetry);
    await test("row 5 · failed platform orders render unavailable and a retry can succeed", row5FailedOrderFetchAndRetry);
    await test("row 7 · filterBranch re-renders the pricing grid with the selected branch's rules", row7RetailPricingAfterBranchSwitch);
    console.log("\n" + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
