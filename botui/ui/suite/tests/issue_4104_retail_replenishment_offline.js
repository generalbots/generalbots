#!/usr/bin/env node
"use strict";

/*
 * #4104 — Retail replenishment per branch and SKU, exercised offline.
 *
 * Fixture (issue steps): 18 on hand, 5 reserved, 13 available, 3 confirmed
 * inbound inside the horizon, demand 4 per selling day, lead 5, review 2,
 * safety 4, case 6 => target 32, usable 16, shortfall 16, proposal 18.
 *
 * Run: node botui/ui/suite/tests/issue_4104_retail_replenishment_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODEL = "retail/retail-replenishment-model.js";
const UI = "retail/retail-replenishment.js";

function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}
function bootModel() {
    const sandbox = { console: { log() {}, warn() {}, error() {} }, Date, Math, JSON, Number, String, Array, Object, Intl };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    const context = vm.createContext(sandbox);
    vm.runInContext(src(MODEL), context, { filename: MODEL });
    return sandbox.GBRetailReplenishmentModel;
}
function sales(dates, units) {
    return dates.map((date, index) => ({ date, units: Array.isArray(units) ? units[index] : units }));
}
function days(count, start) {
    const first = Date.parse(start || "2025-12-20T00:00:00Z");
    return Array.from({ length: count }, (_, index) => new Date(first + index * 86400000).toISOString().slice(0, 10));
}
function fixture(extra) {
    return Object.assign({
        row: { sku: "SKU-1", product: "Widget", branch_id: "b1", branch_name: "Downtown", on_hand: 18, reserved: 5, available: 13 },
        now: "2026-01-01",
        assumptions: { leadDays: 5, reviewDays: 2, safety: 4, caseSize: 6 },
        sales: sales(days(7), 4),
        arrivals: [
            { date: "2026-01-03", quantity: 3, status: "confirmed" },
            { date: "2026-01-20", quantity: 10, status: "confirmed" },
            { date: "2026-01-03", quantity: 5, status: "pending" },
        ],
    }, extra || {});
}

const results = { pass: 0, fail: 0 };
function test(name, fn) {
    try {
        fn();
        results.pass += 1;
        console.log("[PASS] " + name);
    } catch (error) {
        results.fail += 1;
        console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
    }
}

test("fixture arithmetic: target 32, usable 16, shortfall 16, proposal 18", () => {
    const model = bootModel();
    const plan = model.calculate(fixture());
    assert.strictEqual(plan.readOnly, true, "the planner is read-only");
    assert.strictEqual(plan.available, 13, "available is on hand minus reserved");
    assert.strictEqual(plan.demandPerDay, 4, "the sample yields 4 units per selling day");
    assert.strictEqual(plan.demand.measuredDays, 7, "all seven selling days are measured");
    assert.strictEqual(plan.target, 32, "target = 4 × (5 + 2) + 4");
    assert.strictEqual(plan.dueInbound, 3, "only the confirmed in-horizon delivery counts");
    assert.strictEqual(plan.usableSupply, 16, "usable = available + due inbound");
    assert.strictEqual(plan.shortfall, 16, "shortfall = 32 − 16");
    assert.strictEqual(plan.suggested, 18, "16 rounds up to the next case of six");
    assert.strictEqual(plan.horizonEnd, "2026-01-08", "lead plus review ends on the eighth");
    assert.strictEqual(plan.countedArrivals.length, 1, "exactly one dated delivery counts");
    assert.strictEqual(plan.countedArrivals[0].date, "2026-01-03", "the counted delivery keeps its date");
    assert.strictEqual(plan.excludedArrivals.map((entry) => entry.reason).sort().join(","), "late,unconfirmed",
        "late and unconfirmed deliveries are excluded with a reason");
    assert.strictEqual(plan.stockoutDate, "2026-01-05", "projected stockout follows the counted arrival");
    assert.strictEqual(plan.interimShortage, true, "stock runs out before the horizon ends");
});

test("late arrivals and identical SKU names stay scoped to their branch and variant", () => {
    const model = bootModel();
    const stock = [
        { sku: "W", product: "Widget", branch_id: "b1", branch_name: "Downtown", available: 13 },
        { sku: "W", product: "Widget", branch_id: "b2", branch_name: "Airport", available: 30 },
        { sku: "W", product: "Widget", branch_id: "b1", branch_name: "Downtown", variant: "Large", unit: "box", available: 13 },
    ];
    const arrivals = [
        { sku: "W", branch_id: "b1", date: "2026-01-03", quantity: 3, status: "confirmed" },
        { sku: "W", branch_id: "b2", date: "2026-01-03", quantity: 9, status: "confirmed" },
        { sku: "W", branch_id: "b1", date: "2026-01-20", quantity: 100, status: "confirmed" },
    ];
    const branchSales = (branch, units) => days(7).map((date) => ({ sku: "W", branch_id: branch, date, units }));
    const plans = model.planAll({
        stock, arrivals, now: "2026-01-01",
        assumptions: { leadDays: 5, reviewDays: 2, safety: 4, caseSize: 6 },
        sales: branchSales("b1", 4).concat(branchSales("b2", 6)),
    });
    assert.strictEqual(plans.length, 3, "one plan per branch, SKU and variant");
    const byBranch = (branch, variant) => plans.find((plan) => plan.branch === branch && plan.variant === (variant || ""));
    const downtown = byBranch("b1");
    const airport = byBranch("b2");
    assert.strictEqual(downtown.dueInbound, 3, "Downtown counts only its own confirmed delivery");
    assert.strictEqual(airport.dueInbound, 9, "Airport counts only its own confirmed delivery");
    assert.strictEqual(downtown.excludedArrivals.filter((entry) => entry.reason === "late").length, 1,
        "the late Downtown delivery is excluded");
    assert.strictEqual(airport.excludedArrivals.length, 0, "Airport is not polluted by the other branch");
    assert.notStrictEqual(model.planKey(downtown), model.planKey(airport), "identical SKU names keep distinct branch keys");
    assert.notStrictEqual(model.planKey(downtown), model.planKey(byBranch("b1", "Large")),
        "variants stay distinct inside one branch");
    assert.strictEqual(model.planAll({ stock, branch: "b2", now: "2026-01-01", sales: branchSales("b2", 6) }).length, 1,
        "the branch filter narrows the planning list");
});

test("demand states: confirmed zero, unmeasured, insufficient, spike and manual", () => {
    const model = bootModel();
    const zero = model.calculate(fixture({ sales: sales(days(7), 0) }));
    assert.strictEqual(zero.demand.state, "zero", "a measured run of zeros is confirmed zero demand");
    assert.strictEqual(zero.demand.confidence, "confirmed", "zero demand carries its own confidence");
    assert.strictEqual(zero.target, 4, "zero demand still targets the safety stock");
    assert.strictEqual(zero.suggested, 0, "usable stock above safety proposes nothing");

    const unmeasured = model.calculate(fixture({ sales: [] }));
    assert.strictEqual(unmeasured.demand.state, "unmeasured", "no sample is an unmeasured period");
    assert.strictEqual(unmeasured.demandPerDay, null, "no fabricated demand rate");
    assert.strictEqual(unmeasured.target, null, "no target without demand");
    assert.strictEqual(unmeasured.shortfall, null, "no shortfall without a target");
    assert.strictEqual(unmeasured.suggested, null, "no purchase proposal without demand");

    const short = model.calculate(fixture({ sales: sales(days(2), 5) }));
    assert.strictEqual(short.demand.state, "insufficient", "two days are insufficient history");
    assert.strictEqual(short.demand.confidence, "low", "insufficient history is low confidence");
    assert.strictEqual(short.demandPerDay, 5, "the small sample still shows its rate");
    assert.strictEqual(short.target, 39, "5 × 7 + 4 = 39");

    const spiky = model.calculate(fixture({
        assumptions: { leadDays: 5, reviewDays: 2, safety: 4, caseSize: 6, minHistoryDays: 3 },
        windowDays: 4,
        sales: sales(days(4), [3, 4, 3, 20]),
    }));
    assert.strictEqual(spiky.demand.spikes.length, 1, "the promotional spike is flagged");
    assert.strictEqual(spiky.demand.spikes[0].units, 20, "the spike keeps its value");
    assert(Math.abs(spiky.demandPerDay - 10 / 3) < 1e-9, "the estimate excludes the spike: (3+4+3)/3");
    assert.strictEqual(spiky.demand.sampleAverage, 7.5, "the raw sample average stays visible");
    assert.strictEqual(spiky.demand.confidence, "medium", "a spiky sample is only medium confidence");

    const manual = model.calculate(fixture({ sales: [], manualDemand: true, demandPerDay: 4 }));
    assert.strictEqual(manual.demand.state, "manual", "a manual estimate is labelled as such");
    assert.strictEqual(manual.demand.confidence, "manual", "manual confidence is explicit");
    assert.strictEqual(manual.target, 32, "the manual 4/day reproduces the target");
    assert.strictEqual(manual.suggested, 18, "the manual estimate reproduces the proposal");
});

test("interim shortage and late deliveries are reported, not hidden", () => {
    const model = bootModel();
    const tight = model.calculate(fixture({ arrivals: [] }));
    assert.strictEqual(tight.stockoutDate, "2026-01-04", "13 units cover three full days at 4/day");
    assert.strictEqual(tight.interimShortage, true, "an empty inbound list leaves an interim shortage");

    const covered = model.calculate(fixture({ row: { sku: "SKU-1", branch_id: "b1", available: 100 } }));
    assert(covered.stockoutDate !== null, "a large balance still projects a stockout eventually");
    assert.strictEqual(covered.interimShortage, false, "a stockout beyond the horizon is not an interim shortage");

    const lateOnly = model.calculate(fixture({
        arrivals: [{ date: "2026-02-01", quantity: 50, status: "confirmed" }],
    }));
    assert.strictEqual(lateOnly.dueInbound, 0, "a delivery after the horizon is not usable supply");
    assert.strictEqual(lateOnly.excludedArrivals[0].reason, "late", "the late delivery says why it is excluded");
    assert.strictEqual(lateOnly.suggested, 24, "the proposal covers the gap without the late delivery");
});

test("the panel renders a reviewable plan without changing stock", () => {
    const document = mini.createDocument();
    ["retail-tabs", "retail-content"].forEach((name) => {
        const node = document.createElement("div");
        node.className = name;
        document.body.appendChild(node);
    });
    const stock = [
        {
            sku: "W", product: "Widget", branch_id: "b1", branch_name: "Downtown",
            on_hand: 18, reserved: 5, available: 13,
            sales: sales(days(7), 4),
            arrivals: [{ date: "2026-01-03", quantity: 3, status: "confirmed" }],
        },
        {
            sku: "W", product: "Widget", branch_id: "b2", branch_name: "Airport",
            on_hand: 30, reserved: 0, available: 30,
            sales: sales(days(7), 6),
        },
    ];
    const state = { stock, currentBranch: "all", arrivals: [], sales: [], stockSnapshotAt: "2026-01-01" };
    const sandbox = {
        document, console: { log() {}, warn() {}, error() {} },
        Date, Math, JSON, Number, String, Array, Object, Intl,
        gbT: t, _retail: { state },
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(src(MODEL), context, { filename: MODEL });
    const before = JSON.stringify(state.stock);
    vm.runInContext(src(UI), context, { filename: UI });
    const app = sandbox.GBRetailReplenishment;
    assert(app, "the panel API is exposed");
    assert(document.getElementById("retail-tab-replenishment"), "the Replenishment tab is created");
    const panel = document.getElementById("panel-replenishment");
    assert(panel && panel.hidden === true, "the panel starts hidden behind its tab");
    const body = document.getElementById("retail-replenish-tbody");
    assert.strictEqual(body.querySelectorAll("tr").length, 2, "both branches appear in the list");
    assert(/Widget \(W\)/.test(body.textContent), "the SKU subject is visible");
    assert(/2026-01-05/.test(body.textContent), "the projected stockout date is visible");
    assert(/Measured from 7 selling days/.test(body.textContent), "the sales sample is explained");
    assert(/32/.test(body.textContent) && /16/.test(body.textContent), "target and usable supply are shown");
    assert(document.getElementById("retail-replenish-details").textContent.indexOf("Counted arrivals") !== -1,
        "the dated delivery that counts is listed");
    assert(/Planning only/.test(document.getElementById("retail-replenish-note").textContent),
        "the read-only note is announced");
    assert.strictEqual(JSON.stringify(state.stock), before, "rendering never mutates the stock snapshot");

    state.currentBranch = "b2";
    app.render();
    assert.strictEqual(body.querySelectorAll("tr").length, 1, "the branch filter narrows the planning list");
    assert(/Airport/.test(body.textContent), "only the selected branch remains");
    assert(!/Downtown/.test(body.textContent), "the other branch is not rendered");
});

test("retail.html loads the model before the panel", () => {
    const html = src("retail/retail.html");
    const modelAt = html.indexOf("/suite/retail/retail-replenishment-model.js");
    const panelAt = html.indexOf("/suite/retail/retail-replenishment.js");
    assert(modelAt !== -1, "the model is included in the Retail app");
    assert(panelAt !== -1, "the panel is included in the Retail app");
    assert(modelAt < panelAt, "the model must load before the panel");
});

test("all ten locale catalogs carry the same replenishment keys", () => {
    const root = path.resolve(SUITE, "../../..");
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const keysFor = (locale) => {
        const text = fs.readFileSync(path.join(root, "botlib/locales", locale, "apps.ftl"), "utf8");
        return new Set(text.match(/^retail-replenish-[a-z0-9-]+(?=\s*=)/gm) || []);
    };
    const expected = keysFor("en");
    assert(expected.size >= 40, "the English catalog carries the replenishment keys, got " + expected.size);
    locales.forEach((locale) => {
        assert.deepStrictEqual(Array.from(keysFor(locale)).sort(), Array.from(expected).sort(),
            locale + " must define exactly the same replenishment keys as English");
    });
});

console.log("\n" + results.pass + " passed, " + results.fail + " failed");
if (results.fail) process.exitCode = 1;
