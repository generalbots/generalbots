#!/usr/bin/env node
"use strict";

/*
 * #3531 — offline contract for the guided KYC verification review.
 *
 * The review must:
 *   1. group cases by state and age;
 *   2. show one checklist whose items carry a state, a guidance line and the
 *      document/risk facts the reviewer has to confirm;
 *   3. require every checklist item to be confirmed before Approve is enabled;
 *   4. show evidence references only to roles allowed to review evidence and
 *      show an explicit restricted notice to every other role;
 *   5. ship every string in the ten locale catalogs.
 *
 * Run: node botui/ui/suite/tests/issue_3531_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function node() {
    return {
        hidden: false, innerHTML: "", textContent: "", value: "", checked: false,
        listeners: {}, addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
        focus() {}, querySelector() { return null; }, querySelectorAll() { return []; }
    };
}

function boot(role) {
    const nodes = { "verifications-grid": node(), "kyc-review-detail": node() };
    const document = {
        readyState: "loading",
        hidden: false,
        addEventListener() {},
        getElementById(id) { return nodes[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; }
    };
    const sandbox = {
        console, Date, Number, String, Object, Array, JSON, setTimeout,
        document,
        __GB_SESSION__: role ? { role } : {},
        __rows: [],
        gbT(key, fallback, params) {
            let text = fallback === undefined ? key : String(fallback);
            Object.keys(params || {}).forEach((name) => {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        }
    };
    sandbox.window = sandbox;
    sandbox._kyc = {
        getVerifications() { return sandbox.__rows; },
        apiCall() { return Promise.resolve([]); },
        showFeedback() {}
    };
    vm.createContext(sandbox);
    vm.runInContext(read("botui/ui/suite/kyc/kyc-review-model.js"), sandbox,
        { filename: "kyc-review-model.js" });
    vm.runInContext(read("botui/ui/suite/kyc/kyc-review.js"), sandbox,
        { filename: "kyc-review.js" });
    assert(sandbox.GBKycReviewModel, "kyc-review-model.js publishes GBKycReviewModel");
    assert(sandbox.GBKycReview, "kyc-review.js publishes GBKycReview");
    return { sandbox, model: sandbox.GBKycReviewModel, review: sandbox.GBKycReview, nodes };
}

function show(booted, rows) {
    booted.sandbox.__rows = rows;
    booted.review.select(rows[0] && rows[0].id);
    return booted;
}

const CASE_ID = "11111111-1111-1111-1111-111111111111";
function row(extra) {
    return Object.assign({
        id: CASE_ID,
        kind: "Identity check",
        status: "pending",
        created_at: new Date().toISOString(),
        documents: ["Passport scan.pdf", "Utility bill.pdf"],
        reasons: ["missing-tax-id", "pending-documents"],
        risk_score: 65,
        risk_level: "high"
    }, extra || {});
}

const checks = [];
function check(name, run) { checks.push({ name, run }); }

check("queue groups cases by state and age", () => {
    const { review, model } = boot("reviewer");
    assert.strictEqual(review.statusKey("rejected"), "failed");
    assert.strictEqual(review.statusKey("approved"), "verified");
    assert.strictEqual(model.ageBucket(new Date().toISOString()), "new");
    assert.strictEqual(model.ageBucket(new Date(Date.now() - 48 * 3600000).toISOString()), "day");
    assert.strictEqual(model.ageBucket(new Date(Date.now() - 120 * 3600000).toISOString()), "week");
    assert.strictEqual(model.ageBucket(new Date(Date.now() - 240 * 3600000).toISOString()), "old");
    assert.strictEqual(review.groupCase(row()), "pending:new");
});

check("a liveness-required case keeps the challenge in the checklist", () => {
    const { review } = boot("reviewer");
    const items = review.checksFor(row({ status: "liveness_required" }), true);
    const live = items.filter((item) => item.key === "liveness")[0];
    assert(live, "the liveness step is present");
    assert.strictEqual(live.state, "attention", "an outstanding challenge needs attention");
    assert(/liveness challenge/i.test(live.hint), "the required action is explained");
});

check("the checklist carries identity, evidence, risk and decision guidance", () => {
    const { review } = boot("reviewer");
    const items = review.checksFor(row(), true);
    assert.strictEqual(items.length, 6, "identity + 2 documents + 2 risks + decision");
    const identity = items[0];
    assert.strictEqual(identity.key, "identity");
    assert.strictEqual(identity.state, "attention", "a missing tax id needs attention");
    assert(/legal name and tax id/i.test(identity.hint), "identity guidance is explicit");
    assert.strictEqual(items[1].key, "document-1");
    assert.strictEqual(items[1].label, "Passport scan.pdf");
    assert.strictEqual(items[1].state, "pending");
    assert(/belongs to this customer/i.test(items[1].hint), "document guidance is explicit");
    assert.strictEqual(items[3].state, "attention");
    assert(/risk signal/i.test(items[3].hint), "risk guidance is explicit");
    assert.strictEqual(items[5].key, "decision");
    assert.strictEqual(items[5].state, "pending");
});

check("an evidence-restricted role never receives document labels", () => {
    const { review } = boot("viewer");
    const items = review.checksFor(row(), false);
    assert.strictEqual(items[1].label, "Evidence item 1", "the label is neutral");
    assert(!JSON.stringify(items).includes("Passport scan.pdf"),
        "the document name is not in the restricted checklist");
    assert(/restricted/i.test(items[1].hint), "the restriction is explained");
});

check("evidence references stay opaque and scoped to the case", () => {
    const { review } = boot("reviewer");
    const evidence = review.evidenceFor(row());
    assert.strictEqual(evidence.allowed, true);
    assert.strictEqual(evidence.count, 2);
    assert.strictEqual(evidence.items[0].reference,
        "restricted://kyc/case/" + CASE_ID + "/1");
    assert.strictEqual(evidence.items[1].reference,
        "restricted://kyc/case/" + CASE_ID + "/2");
});

check("rendering shows the checklist, evidence and a disabled Approve", () => {
    const booted = boot("reviewer");
    show(booted, [row()]);
    const { nodes } = booted;
    const grid = nodes["verifications-grid"].innerHTML;
    const detail = nodes["kyc-review-detail"].innerHTML;
    assert(grid.includes('data-kyc-select="' + CASE_ID + '"'), "the case is selectable");
    assert(detail.includes('data-kyc-evidence="available"'), "evidence is available");
    assert(detail.includes("restricted://kyc/case/" + CASE_ID + "/1"), "reference is shown");
    assert(detail.includes("Passport scan.pdf"), "the permitted reviewer sees the label");
    assert(detail.includes('data-kyc-check="identity"'), "the checklist is interactive");
    assert(detail.includes('data-kyc-detail-action="approve" disabled'),
        "Approve waits for the checklist");
    assert(/0 of 6 checks confirmed/.test(detail), "progress starts at zero");
});

check("every required item must be confirmed before Approve is enabled", () => {
    const booted = boot("reviewer");
    const { review } = booted;
    const caseRow = row();
    show(booted, [caseRow]);
    assert.strictEqual(review.isReady(caseRow), false);
    review.checksFor(caseRow, true).forEach((item) => review.setCheck(CASE_ID, item.key, true));
    assert.strictEqual(review.isReady(caseRow), true);
    show(booted, [caseRow]);
    const detail = booted.nodes["kyc-review-detail"].innerHTML;
    assert(detail.includes('data-kyc-detail-action="approve">'), "Approve is enabled");
    assert(/6 of 6 checks confirmed/.test(detail), "progress reports every check");
    assert(!detail.includes("kyc-checklist-required"), "the required note is gone");
});

check("a view-only role gets a restricted, read-only detail", () => {
    const booted = boot("viewer");
    show(booted, [row()]);
    const detail = booted.nodes["kyc-review-detail"].innerHTML;
    assert(detail.includes('data-kyc-evidence="restricted"'), "evidence is restricted");
    assert(/Evidence previews and decision actions are hidden/.test(detail),
        "the restriction is stated");
    assert(!detail.includes("Passport scan.pdf"), "no document label leaks");
    assert(!detail.includes('data-kyc-detail-action="approve"'), "no decision action");
    assert(!detail.includes('data-kyc-check="'), "the checklist is not interactive");
    assert(/cannot record a decision/.test(detail), "the read-only rule is explained");
});

check("an auditor may read evidence but may not decide", () => {
    const booted = boot("auditor");
    show(booted, [row()]);
    const detail = booted.nodes["kyc-review-detail"].innerHTML;
    assert(detail.includes('data-kyc-evidence="available"'), "the auditor sees references");
    assert(detail.includes("Passport scan.pdf"), "the auditor sees the labels");
    assert(!detail.includes('data-kyc-detail-action="approve"'), "the auditor cannot decide");
    assert.strictEqual(booted.review.canDecide(), false);
});

check("a terminal case shows the closed checklist with no decision controls", () => {
    const booted = boot("reviewer");
    const closed = row({ status: "approved" });
    show(booted, [closed]);
    const detail = booted.nodes["kyc-review-detail"].innerHTML;
    assert(!detail.includes('data-kyc-check="'), "a closed case has no confirmations");
    assert(!detail.includes('data-kyc-detail-action="approve"'), "no reopen action");
    assert(!detail.includes('data-kyc-detail-action="reject"'), "no second decision");
    assert(detail.includes('data-step-state="verified"'), "the documents are verified");
});

check("the page loads the model, the review and then the app", () => {
    const html = read("botui/ui/suite/kyc/kyc.html");
    const model = html.indexOf("/suite/kyc/kyc-review-model.js");
    const review = html.indexOf("/suite/kyc/kyc-review.js");
    const app = html.indexOf("/suite/kyc/kyc.js");
    assert(model !== -1 && review !== -1 && app !== -1, "all three scripts are loaded");
    assert(model < review && review < app, "load order is model, review, app");
    assert(html.includes("/suite/kyc/kyc.css?v=4"), "the stylesheet is versioned");
});

check("the stylesheet covers attention, the gate and the evidence list", () => {
    const css = read("botui/ui/suite/kyc/kyc.css");
    for (const selector of [
        '.kyc-checklist-step[data-step-state="attention"]',
        ".kyc-review-required", ".kyc-review-readonly",
        ".kyc-checklist-check", ".kyc-evidence-reference",
        '[data-kyc-evidence="restricted"]'
    ]) {
        assert(css.includes(selector), "CSS owns " + selector);
    }
});

check("every locale carries the new checklist and evidence strings", () => {
    const keys = [
        "kyc-review-guide", "kyc-review-guide-hint", "kyc-review-progress",
        "kyc-check-identity", "kyc-check-identity-hint", "kyc-check-identity-ok",
        "kyc-check-documents", "kyc-check-documents-hint",
        "kyc-check-documents-missing", "kyc-check-document-restricted",
        "kyc-check-risk", "kyc-check-risk-hint", "kyc-check-risk-none",
        "kyc-check-decision", "kyc-check-decision-done", "kyc-check-decision-hint",
        "kyc-check-liveness", "kyc-check-liveness-hint", "kyc-check-liveness-done",
        "kyc-checklist-required", "kyc-checklist-readonly",
        "kyc-evidence-title", "kyc-evidence-item",
        "kyc-step-attention", "kyc-step-failed"
    ];
    for (const locale of LOCALES) {
        const catalog = read("botlib/locales/" + locale + "/ui-app-workflows.ftl");
        for (const key of keys) {
            assert(catalog.includes(key + " ="), locale + " carries " + key);
        }
    }
});

check("the user guide describes the guided review and restricted evidence", () => {
    const page = read("botbook/src/07-user-interface/apps/kyc.md");
    assert(/Guided review/i.test(page), "the guide names the review checklist");
    assert(/restricted evidence/i.test(page), "the guide names the restriction");
});

(async () => {
    for (const item of checks) await item.run();
    console.log(`issue #3531 offline: PASS (${checks.length} checks)`);
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
