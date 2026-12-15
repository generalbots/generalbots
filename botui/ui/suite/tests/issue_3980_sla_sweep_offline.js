#!/usr/bin/env node
"use strict";

/*
 * #3980 — Approvals · "Run SLA sweep" must run on the server clock.
 *
 * The toolbar used to call api.slaSweep({ at: <now + 30 days> }). The server
 * passes that timestamp to store.check_sla_at, which marks reminder_sent and
 * escalation_sent, so a plain sweep consumed reminders for requests that were
 * still on time. This regression asserts:
 *  - the toolbar sends no client timestamp (empty body, server time);
 *  - pending, result and failure states are localized and announced;
 *  - a second activation while pending sends no second sweep;
 *  - the "Simulate SLA breach" preview stays read-only and explicitly labelled;
 *  - a synthetic store mirrors before-due / due / repeated-due: a future
 *    preview leaves the flags and updated_at untouched, and the next real due
 *    reminder still happens exactly once.
 *
 * Run: node botui/ui/suite/tests/issue_3980_sla_sweep_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");
const { appRoot, deferred, element, flush, t } = require("../../../tests/lib/offline_utils.js");
const SUITE = path.resolve(__dirname, "..");

const src = (relative) => fs.readFileSync(path.join(SUITE, relative), "utf8");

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

function approvalFixture() {
    return {
        id: "appr-1", doc_id: "DOC-9", title: "Supplier contract", owner: "owner@example.com",
        status: "in_review", current_step: 0, version_hash: "abc123hash",
        route: [{ id: "reviewers", title: "Parallel reviewers", kind: "review", mode: "parallel",
            approvers: ["reviewer@example.com"], groups: [], sla_secs: 3600, escalate_to: null, quorum: 0 }],
        decisions: [],
    };
}

function bootApprovals() {
    const document = mini.createDocument();
    const root = appRoot(document, "approvals");
    const status = document.createElement("div");
    [["id", "apprStatus"], ["class", "gb-appr-status"], ["role", "status"],
        ["aria-live", "polite"], ["aria-atomic", "true"]].forEach(([k, v]) => status.setAttribute(k, v));
    root.appendChild(status);
    ["apprList", "apprDetail", "apprTrail", "apprActions", "apprRoute", "apprRevision"]
        .forEach((id) => element(document, "div", id));

    const sweepBtn = document.createElement("button");
    sweepBtn.setAttribute("id", "apprSlaSweep");
    sweepBtn.setAttribute("type", "button");
    root.appendChild(sweepBtn);

    const timers = new Map();
    let timerSeq = 0;
    const sandbox = {
        document, Intl, Date, Math, JSON, Promise,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout(fn) { timerSeq += 1; timers.set(timerSeq, fn); return timerSeq; },
        clearTimeout(key) { timers.delete(key); },
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        fetch() { return Promise.reject(new Error("approvals tests stub the api")); },
        CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
        dispatchEvent() { return true; },
        gbT: t,
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    ["01_state.js", "02_api.js", "03_render.js", "04_events.js", "04b_sla.js"].forEach((file) => {
        vm.runInContext(src("approvals/modules/" + file), context, { filename: "approvals/" + file });
    });

    const A = sandbox.GBApprovals;
    const record = approvalFixture();
    A.state.records = [record];
    A.state.selectedId = record.id;
    A.state.record = record;
    A.state.listState = "ready";
    A.render.renderAll();
    A.events.bind();
    return {
        A, document, status, record, sweepBtn,
        setValue(id, value) { const el = document.getElementById(id); if (el) el.value = value; },
        action(name) { return document.querySelector('#apprActions [data-action="' + name + '"]'); },
        clickSweep() { sweepBtn.click(); },
    };
}

/* -------------------------------------------------- toolbar / server clock */

async function sweepSendsNoClientTimestamp() {
    const h = bootApprovals();
    const calls = [];
    h.A.api.slaSweep = function (input) { calls.push(input); return Promise.resolve({ events: [] }); };
    h.A.api.listApprovals = function () { return Promise.resolve({ approvals: [] }); };

    h.clickSweep();
    await flush(40);

    assert.strictEqual(calls.length, 1, "sweep: one request is sent");
    assert.strictEqual(JSON.stringify(calls[0]), "{}",
        "sweep: the body is empty so the server uses its own clock, got " + JSON.stringify(calls[0]));
    assert(!Object.prototype.hasOwnProperty.call(calls[0], "at"), "sweep: no simulated timestamp is supplied");
    assert(!/\d{4}-\d{2}-\d{2}T/.test(JSON.stringify(calls[0])), "sweep: the request carries no date at all");
}

/* ------------------------------------------------- pending / result / failure */

async function sweepPendingIsLocalizedAndSingle() {
    const h = bootApprovals();
    const gate = deferred();
    const calls = [];
    h.A.api.slaSweep = function (input) { calls.push(input); return gate.promise; };
    h.A.api.listApprovals = function () { return Promise.resolve({ approvals: [] }); };

    h.clickSweep();
    assert.strictEqual(calls.length, 1, "pending: the first click sends one sweep");
    assert.strictEqual(h.sweepBtn.disabled, true, "pending: the toolbar button is disabled");
    assert.strictEqual(h.sweepBtn.getAttribute("aria-busy"), "true", "pending: the button announces the busy state");
    assert.strictEqual(h.status.textContent, "Running SLA sweep…", "pending: the status is localized, got " + h.status.textContent);
    assert.strictEqual(h.status.getAttribute("role"), "status", "pending: feedback stays a live status region");
    assert.strictEqual(h.status.getAttribute("aria-live"), "polite", "pending: feedback is announced politely");

    h.clickSweep();
    h.clickSweep();
    assert.strictEqual(calls.length, 1, "pending: repeated activation while pending sends no second sweep");

    gate.resolve({ events: [{ kind: "reminder" }, { kind: "escalation" }, { kind: "reminder" }] });
    await flush(60);

    assert.strictEqual(h.sweepBtn.disabled, false, "result: the button is enabled again");
    assert.strictEqual(h.sweepBtn.getAttribute("aria-busy"), null, "result: the busy flag is cleared");
    assert.strictEqual(h.status.textContent,
        "SLA sweep finished: 2 reminder(s) and 1 escalation(s) sent.",
        "result: reminders and escalations are reported separately, got " + h.status.textContent);
    assert(!h.status.classList.contains("gb-appr-error"), "result: a completed sweep is not painted as an error");
}

async function sweepFailureIsLocalizedAndRetryable() {
    const h = bootApprovals();
    h.A.api.slaSweep = function () { return Promise.reject(new Error("boom")); };
    h.A.api.listApprovals = function () { return Promise.resolve({ approvals: [] }); };

    h.clickSweep();
    await flush(40);

    assert.strictEqual(h.status.textContent, "SLA sweep failed: boom",
        "failure: the failure state is localized, got " + h.status.textContent);
    assert(h.status.classList.contains("gb-appr-error"), "failure: the failure is painted as an error");
    assert.strictEqual(h.sweepBtn.disabled, false, "failure: the toolbar button is available again");
    assert.strictEqual(h.sweepBtn.getAttribute("aria-busy"), null, "failure: the busy flag is cleared");
}

/* ----------------------------------------------------- read-only simulation */

async function breachPreviewIsReadOnlyAndLabeled() {
    const h = bootApprovals();
    const calls = [];
    let sweeps = 0;
    h.A.api.checkSla = function (id, input) {
        calls.push({ id, input });
        return Promise.resolve({ events: [{ kind: "reminder" }, { kind: "escalation" }] });
    };
    h.A.api.slaSweep = function () { sweeps += 1; return Promise.resolve({ events: [] }); };

    const before = Date.now();
    const button = h.action("breach");
    assert(button, "preview: the simulate-breach button is rendered");
    button.click();
    await flush(40);

    assert.strictEqual(calls.length, 1, "preview: one read-only check is sent");
    assert.strictEqual(sweeps, 0, "preview: the preview never triggers the operational sweep");
    const at = Date.parse(calls[0].input.at);
    const days = (at - before) / (24 * 60 * 60 * 1000);
    assert(days > 29.9 && days < 30.1, "preview: the timestamp is the explicit +30 day simulation, got " + days + " days");
    assert.strictEqual(h.status.textContent,
        "Read-only simulation: 1 reminder(s) and 1 escalation(s) would be due. Nothing was marked as sent.",
        "preview: the status says it is read-only, got " + h.status.textContent);
    assert(!h.status.classList.contains("gb-appr-error"), "preview: a preview is not painted as an error");
}

/* ------------------------------------------------- synthetic store coverage */

async function syntheticStoreBeforeDueDueRepeated() {
    const HOUR = 60 * 60 * 1000;
    const start = Date.UTC(2026, 0, 10, 9, 0, 0);
    const due = start + 24 * HOUR;
    const record = { due_at: due, reminder_sent: false, escalation_sent: false, updated_at: 0 };

    // Mirrors engine::check_sla: events exist only after the step deadline.
    function dueEvents(now) {
        const found = [];
        if (now > record.due_at && !record.reminder_sent) found.push("reminder");
        if (now >= record.due_at + 2 * HOUR && !record.escalation_sent) found.push("escalation");
        return found;
    }
    // Mirrors engine::check_sla: pure, never marks anything.
    function preview(now) { return dueEvents(now); }
    // Mirrors store::check_sla_at: mark each kind once and stamp updated_at.
    function sweep(now) {
        const found = dueEvents(now);
        if (found.includes("reminder")) record.reminder_sent = true;
        if (found.includes("escalation")) record.escalation_sent = true;
        if (found.length) record.updated_at = now;
        return found;
    }

    assert.deepStrictEqual(preview(start), [], "store: nothing is due before the deadline");
    assert.deepStrictEqual(sweep(start), [], "store: a sweep before the deadline emits nothing");
    assert.strictEqual(record.reminder_sent, false, "store: before-due sweep leaves the reminder flag");
    assert.strictEqual(record.updated_at, 0, "store: before-due sweep leaves updated_at");

    assert.deepStrictEqual(preview(start + 30 * 24 * HOUR), ["reminder", "escalation"],
        "store: the +30 day preview would see both events");
    assert.strictEqual(record.reminder_sent, false, "store: preview leaves the reminder flag");
    assert.strictEqual(record.escalation_sent, false, "store: preview leaves the escalation flag");
    assert.strictEqual(record.updated_at, 0, "store: preview leaves updated_at");

    assert.deepStrictEqual(sweep(due + 1), ["reminder"], "store: the first real due sweep emits the reminder");
    assert.strictEqual(record.reminder_sent, true, "store: the due reminder is marked");
    assert.strictEqual(record.escalation_sent, false, "store: the escalation is still not due");
    assert.strictEqual(record.updated_at, due + 1, "store: only a real due sweep stamps updated_at");
    assert.deepStrictEqual(sweep(due + 1), [], "store: a repeated due sweep emits nothing");

    assert.deepStrictEqual(sweep(due + 2 * HOUR + 1), ["escalation"], "store: the escalation fires once at its offset");
    assert.deepStrictEqual(sweep(due + 2 * HOUR + 1), [], "store: a repeated escalation sweep emits nothing");
}

async function main() {
    await test("toolbar sends no simulated timestamp", sweepSendsNoClientTimestamp);
    await test("pending/result states are localized and single-activation", sweepPendingIsLocalizedAndSingle);
    await test("failure state is localized and re-enables the toolbar", sweepFailureIsLocalizedAndRetryable);
    await test("simulate-breach preview is read-only and explicitly labelled", breachPreviewIsReadOnlyAndLabeled);
    await test("synthetic store: before-due, due and repeated-due stay once", syntheticStoreBeforeDueDueRepeated);
    console.log("\n" + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
