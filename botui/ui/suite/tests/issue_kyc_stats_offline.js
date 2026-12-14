#!/usr/bin/env node
"use strict";

/*
 * KYC stats must update the ids that actually exist in kyc/kyc.html:29-32
 * (`kyc-stat-pending`, `kyc-stat-verified`, `stat-failed`, `stat-total`) and
 * keep FAILED/TOTAL in agreement with the rendered verification cards.
 * The old `updateStats()` wrote `kyc-stat-failed`/`kyc-stat-total`, which the
 * page does not have, so FAILED and TOTAL stayed 0 while five cards rendered.
 *
 * The shipped kyc.js + kyc-review-model.js + kyc-review.js run against the
 * tiny offline DOM (botui/tests/lib/mini_dom.js); no server or network.
 *
 * Run: node botui/ui/suite/tests/issue_kyc_stats_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const PAGE_IDS = ["kyc-stat-pending", "kyc-stat-verified", "stat-failed", "stat-total"];
const LEGACY_IDS = ["kyc-stat-failed", "kyc-stat-total"];

const src = (relative) => fs.readFileSync(path.join(SUITE, relative), "utf8");

function t(key, fallback) {
    return fallback === undefined || fallback === null ? String(key || "") : String(fallback);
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

function mount(document, tag, id) {
    const node = document.createElement(tag);
    if (id) node.setAttribute("id", id);
    document.body.appendChild(node);
    return node;
}

function boot(options) {
    const settings = options || {};
    const document = createDocument();
    const stats = {};
    PAGE_IDS.concat(settings.withLegacyIds ? LEGACY_IDS : []).forEach((id) => {
        stats[id] = mount(document, "span", id);
        stats[id].textContent = "0";
    });
    mount(document, "div", "verifications-grid");
    mount(document, "div", "kyc-review-detail");

    const route = { rows: settings.rows || [], ok: settings.ok !== false };
    const calls = [];
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout,
        clearTimeout,
        Date,
        Math,
        JSON,
        Promise,
        Intl,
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
        showModal() {},
        hideModal() {},
        apiCallDetailed(appId, url) {
            calls.push(url);
            if (url !== "/api/kyc/verifications") return Promise.resolve({ ok: true, status: 200, data: [] });
            return Promise.resolve(route.ok
                ? { ok: true, status: 200, data: route.rows }
                : { ok: false, status: 503, data: null, error: "HTTP 503" });
        },
        apiCall(appId, url) {
            return this.apiCallDetailed(appId, url).then((result) => (result.ok ? result.data : null));
        },
        // Mirrors js/gb-app-kit.js:246-252 — only ids present in the DOM update.
        setStatValues(map) {
            Object.keys(map).forEach((id) => {
                const el = document.getElementById(id);
                if (el) el.textContent = String(map[id] == null ? "" : map[id]);
            });
        },
    };
    const context = vm.createContext(sandbox);
    vm.runInContext(src("kyc/kyc-review-model.js"), context, { filename: "kyc/kyc-review-model.js" });
    vm.runInContext(src("kyc/kyc-review.js"), context, { filename: "kyc/kyc-review.js" });
    vm.runInContext(src("kyc/kyc.js"), context, { filename: "kyc/kyc.js" });
    assert(sandbox._kyc, "kyc.js publishes _kyc");
    return { document, app: sandbox._kyc, stats, route, calls };
}

function cards(document) {
    return document.querySelectorAll("#verifications-grid .kyc-card").length;
}

function badges(document, bucket) {
    return document.querySelectorAll("#verifications-grid .kyc-badge." + bucket).length;
}

function text(el) {
    return String(el.textContent || "").trim();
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

function assertCardsMatchStats(booted) {
    const document = booted.document;
    const expected = {
        pending: badges(document, "pending"),
        verified: badges(document, "verified"),
        failed: badges(document, "failed"),
    };
    assert.strictEqual(text(booted.stats["kyc-stat-pending"]), String(expected.pending),
        "PENDING " + text(booted.stats["kyc-stat-pending"]) + " != " + expected.pending + " pending cards");
    assert.strictEqual(text(booted.stats["kyc-stat-verified"]), String(expected.verified),
        "VERIFIED " + text(booted.stats["kyc-stat-verified"]) + " != " + expected.verified + " verified cards");
    assert.strictEqual(text(booted.stats["stat-failed"]), String(expected.failed),
        "FAILED " + text(booted.stats["stat-failed"]) + " != " + expected.failed + " failed cards");
    const total = Number(text(booted.stats["stat-total"]));
    assert.strictEqual(total, cards(document), "TOTAL " + total + " != " + cards(document) + " cards");
    assert(total >= expected.pending + expected.verified + expected.failed,
        "TOTAL " + total + " is below its parts " + JSON.stringify(expected));
}

/* ------------------------------------------------------------- live defect */

test("5 cards with 1 pending and 4 approved fill FAILED and TOTAL", async () => {
    const booted = boot({
        rows: [
            { id: "c1", kind: "Identity check", status: "approved" },
            { id: "c2", kind: "Identity check", status: "approved" },
            { id: "c3", kind: "Identity check", status: "approved" },
            { id: "c4", kind: "Identity check", status: "approved" },
            { id: "c5", kind: "Identity check", status: "pending" },
        ],
    });
    await flush();

    PAGE_IDS.forEach((id) => assert(booted.stats[id], "kyc.html id " + id + " resolves"));
    assert.strictEqual(cards(booted.document), 5, "five verification cards render");
    assert.strictEqual(text(booted.stats["kyc-stat-pending"]), "1", "PENDING shows the pending card");
    assert.strictEqual(text(booted.stats["kyc-stat-verified"]), "4", "VERIFIED shows the approved cards");
    assert.strictEqual(text(booted.stats["stat-failed"]), "0", "FAILED is the visible zero");
    assert.strictEqual(text(booted.stats["stat-total"]), "5",
        "TOTAL shows five cards instead of staying at the kyc.html placeholder 0");
    assertCardsMatchStats(booted);
});

test("FAILED counts rejected and expired exactly like the cards", async () => {
    const booted = boot({
        rows: [
            { id: "r1", kind: "Identity check", status: "approved" },
            { id: "r2", kind: "Identity check", status: "approved" },
            { id: "r3", kind: "Identity check", status: "pending" },
            { id: "r4", kind: "Identity check", status: "rejected" },
            { id: "r5", kind: "Identity check", status: "expired" },
        ],
    });
    await flush();

    assert.strictEqual(text(booted.stats["stat-failed"]), "2", "FAILED counts rejected + expired");
    assert.strictEqual(text(booted.stats["stat-total"]), "5", "TOTAL counts every card once");
    assert.strictEqual(badges(booted.document, "failed"), 2, "the cards paint two failed badges");
    assertCardsMatchStats(booted);
});

test("unknown or missing statuses still count once and never shrink TOTAL", async () => {
    const booted = boot({
        rows: [
            { id: "u1", kind: "Identity check", status: "approved" },
            { id: "u2", kind: "Identity check", status: "submitted" },
            { id: "u3", kind: "Identity check" },
        ],
    });
    await flush();

    assert.strictEqual(text(booted.stats["kyc-stat-pending"]), "2", "unknown statuses stay pending");
    assert.strictEqual(text(booted.stats["stat-total"]), "3", "TOTAL includes every rendered card");
    assertCardsMatchStats(booted);
});

test("both stat id sets resolve and agree", async () => {
    const booted = boot({
        rows: [
            { id: "d1", kind: "Identity check", status: "rejected" },
            { id: "d2", kind: "Identity check", status: "approved" },
        ],
        withLegacyIds: true,
    });
    await flush();

    LEGACY_IDS.forEach((id) => assert(booted.stats[id], "defensive id " + id + " resolves"));
    assert.strictEqual(text(booted.stats["kyc-stat-failed"]), text(booted.stats["stat-failed"]),
        "kyc-stat-failed and stat-failed agree");
    assert.strictEqual(text(booted.stats["kyc-stat-total"]), text(booted.stats["stat-total"]),
        "kyc-stat-total and stat-total agree");
    assertCardsMatchStats(booted);
});

test("a denied reload clears the stats instead of leaving stale counts", async () => {
    const booted = boot({
        rows: [{ id: "s1", kind: "Identity check", status: "approved" }],
    });
    await flush();
    assert.strictEqual(text(booted.stats["stat-total"]), "1", "the first load counts one card");

    booted.route.ok = false;
    await booted.app.loadVerifications();
    await flush();

    PAGE_IDS.forEach((id) => assert.strictEqual(text(booted.stats[id]), "0",
        id + " resets to 0 when the list is denied"));
});

(async function main() {
    for (const pending of pendingTests) await pending;
    console.log("kyc stats offline: " + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
})();
