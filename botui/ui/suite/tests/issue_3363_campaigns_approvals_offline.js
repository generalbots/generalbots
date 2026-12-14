#!/usr/bin/env node
"use strict";

/*
 * #3363 audit — two rows exercised offline against the real suite modules:
 *
 * Row 6 (Campaigns failed service):
 *   campaigns/campaigns-recovery.js:3,61-88,130-155 · campaigns/campaigns.html:37
 *   - a failed list load paints data-gb-state="error" (or "permission" for
 *     401/403) inside the app root and replaces the stale loading row with an
 *     inline message plus a "Try again" button that really re-runs the load;
 *   - Publish is guarded by a publish-pending flag: concurrent calls make one
 *     request only, the button is disabled/aria-busy for the duration, and a
 *     retry is allowed only after the first attempt settles.
 *
 * Row 8 (Approvals denied sign/approve):
 *   approvals/modules/04_events.js:178,236-255 · approvals/modules/02_api.js:33
 *   - a 401/403 decide/sign keeps the record in its pending status, restores
 *     the typed reason/comment draft after the re-render and shows an inline
 *     "Not authorized … still pending" status; a second click while the first
 *     request is open never sends a second decision.
 *
 * Run: node botui/ui/suite/tests/issue_3363_campaigns_approvals_offline.js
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
    for (let i = 0; i < (rounds || 20); i += 1) chain = chain.then(() => undefined);
    return chain;
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}
function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}
function deferred() {
    const box = {};
    box.promise = new Promise((resolve, reject) => { box.resolve = resolve; box.reject = reject; });
    return box;
}
function element(document, tag, id) {
    const node = document.createElement(tag || "div");
    if (id) node.setAttribute("id", id);
    document.body.appendChild(node);
    return node;
}
function appRoot(document, app) {
    const node = document.createElement("div");
    node.setAttribute("data-gb-app", app);
    document.body.appendChild(node);
    return node;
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

/* ------------------------------------------------------------- campaigns */

function campaignFixture() {
    return [{
        id: "c1", name: "Spring launch", campaign_type: "email", status: "draft",
        created_at: "2026-12-01T10:00:00Z", metrics: { sent: 3, approval: { state: "none" } },
    }];
}

function bootCampaigns(options) {
    const document = mini.createDocument();
    const root = appRoot(document, "campaigns");
    const body = document.createElement("tbody");
    body.setAttribute("id", "studio-monitor-body");
    body.innerHTML = '<tr><td colspan="11">Loading campaigns…</td></tr>';
    root.appendChild(body);
    const totals = document.createElement("div");
    totals.setAttribute("id", "studio-monitor-totals");
    root.appendChild(totals);

    const status = element(document, "p", "campaigns-status");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    const dialog = element(document, "div", "studio-publish-dialog");
    dialog.style.display = "flex";
    const publishStatus = element(document, "div", "studio-publish-status");
    publishStatus.style.display = "none";
    const publishBtn = element(document, "button", "studio-publish-btn");
    const listSel = document.createElement("select");
    listSel.setAttribute("id", "studio-publish-list");
    listSel.value = "list-1";
    root.appendChild(listSel);
    const channel = document.createElement("input");
    channel.setAttribute("data-publish-channel", "email");
    channel.checked = true;
    root.appendChild(channel);
    const ack = document.createElement("input");
    ack.setAttribute("id", "studio-publish-live-ack");
    ack.checked = true;
    root.appendChild(ack);

    const state = { warns: [], posts: [], listCalls: 0, publishCalls: 0 };
    const sandbox = {
        document,
        console: {
            log() {}, info() {},
            warn(message) { state.warns.push(String(message)); },
            error() {},
        },
        Intl, Date, Math, JSON, Promise,
        setTimeout() { return 0; },
        clearTimeout() {},
        setInterval() { return 0; },
        clearInterval() {},
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        escapeHtml,
        gbT: t,
    };
    sandbox.window = sandbox;
    sandbox.fetch = (url, init) => handlers.fetch(url, init || {});
    const handlers = {
        list: async () => campaignFixture(),
        instagram: async () => ({ campaigns: [] }),
        recipients: async () => ({ recipients: 5, excluded: 0 }),
        fetch: async (url) => {
            if (/\/api\/instagram\/campaigns$/.test(url)) return { ok: true, json: async () => ({ campaigns: [] }) };
            return { ok: true, json: async () => ({}) };
        },
    };
    const context = vm.createContext(sandbox);
    vm.runInContext(src("js/campaigns/01_state.js"), context, { filename: "js/campaigns/01_state.js" });
    vm.runInContext(src("js/campaigns/04_monitor.js"), context, { filename: "js/campaigns/04_monitor.js" });
    vm.runInContext(src("js/campaigns/05_actions.js"), context, { filename: "js/campaigns/05_actions.js" });

    const cs = sandbox.CampStudio;
    cs.api.list = function () {
        state.listCalls += 1;
        return handlers.list();
    };
    cs.api.listInstagram = function () { return handlers.instagram(); };
    cs.api.recipients = function () { return handlers.recipients(); };

    const harness = {
        cs, root, body, status, dialog, publishStatus, publishBtn,
        state, handlers, document, sandbox,
        setList(fn) { handlers.list = fn; },
        setInstagram(fn) { handlers.instagram = fn; },
        setFetch(fn) { handlers.fetch = fn; },
    };
    if (options && options.beforeRecovery) options.beforeRecovery(harness);
    vm.runInContext(src("campaigns/campaigns-recovery.js"), context, {
        filename: "campaigns/campaigns-recovery.js",
    });
    return harness;
}

async function campaignFailedLoadShowsRetry() {
    const h = bootCampaigns();
    h.setList(async () => {
        throw Object.assign(new Error("Failed to list campaigns: 503"), { status: 503 });
    });

    await h.cs.monitor.load();

    assert.strictEqual(h.root.getAttribute("data-gb-state"), "error",
        "campaigns: a failed list load marks the app root as error");
    assert(/Campaigns are unavailable right now\. Nothing was sent\./.test(h.body.textContent),
        "campaigns: the failure message says nothing was sent, got " + h.body.textContent);
    assert(!/Loading campaigns/.test(h.body.textContent),
        "campaigns: the stale loading row is replaced by the failure row");
    const retry = h.body.querySelectorAll("button");
    assert.strictEqual(retry.length, 1, "campaigns: exactly one retry button is offered");
    assert.strictEqual(retry[0].textContent, "Try again", "campaigns: the retry button is labelled");
    assert.strictEqual(h.state.listCalls, 1, "campaigns: the failure took one list request");

    retry[0].click();
    await flush(40);
    assert.strictEqual(h.state.listCalls, 2, "campaigns: pressing Try again really re-runs the list load");
    assert.strictEqual(h.root.getAttribute("data-gb-state"), "error",
        "campaigns: the retried load is still unavailable");
    assert(h.body.querySelectorAll("button").length === 1, "campaigns: the retry path stays available");
}

async function campaignDeniedLoadAndRetrySucceeds() {
    const h = bootCampaigns();
    h.setList(async () => {
        throw Object.assign(new Error("Forbidden"), { status: 403 });
    });
    await h.cs.monitor.load();
    assert.strictEqual(h.root.getAttribute("data-gb-state"), "permission",
        "campaigns: a denied list load gets its own permission state");
    assert(/permission to perform this action/.test(h.body.textContent),
        "campaigns: the permission message is inline, got " + h.body.textContent);

    h.setList(async () => campaignFixture());
    h.body.querySelectorAll("button")[0].click();
    await flush(40);
    assert.strictEqual(h.root.getAttribute("data-gb-state"), null,
        "campaigns: a successful retry clears the error/permission state marker");
    assert(/Spring launch/.test(h.body.textContent), "campaigns: the retried load renders the campaign row");
    assert(!/Try again/.test(h.body.textContent), "campaigns: the retry button is gone after recovery");
}

async function campaignParallelLoadIsDeduped() {
    const h = bootCampaigns();
    const gate = deferred();
    h.setList(() => gate.promise);

    const first = h.cs.monitor.load();
    const second = h.cs.monitor.load();
    assert.strictEqual(first, second, "campaigns: a second load while one is open reuses the in-flight promise");
    await flush(2);
    assert.strictEqual(h.state.listCalls, 1, "campaigns: the in-flight guard issues one list request");
    const again = h.cs.monitor.load();
    assert.strictEqual(again, first, "campaigns: further loads still share the open promise");
    await flush(2);
    assert.strictEqual(h.state.listCalls, 1, "campaigns: a third call adds no list request");

    gate.resolve(campaignFixture());
    await first;
    await flush(20);
    assert.strictEqual(h.state.listCalls, 1, "campaigns: no second list request was issued after settling");
    assert(/Spring launch/.test(h.body.textContent), "campaigns: the deduped load still renders the row");
}

async function campaignInstagramFailureKeepsList() {
    const h = bootCampaigns();
    h.setList(async () => campaignFixture());
    h.setInstagram(async () => { throw new Error("instagram down"); });

    await h.cs.monitor.load();
    await flush(10);

    assert.strictEqual(h.root.getAttribute("data-gb-state"), null,
        "campaigns: an Instagram-only failure does not paint the service error state");
    assert(/Spring launch/.test(h.body.textContent),
        "campaigns: the successful campaign list stays on screen when the Instagram feed fails");
    assert(!/Loading campaigns/.test(h.body.textContent), "campaigns: the loading row is cleared");
    assert(h.state.warns.some((message) => /Instagram feed unavailable/.test(message)),
        "campaigns: the partial failure is announced, got " + JSON.stringify(h.state.warns));
}

async function campaignPublishPendingSingleSubmit() {
    const h = bootCampaigns();
    h.setList(async () => campaignFixture());
    const gate = deferred();
    h.setFetch((url, init) => {
        if (/\/publish$/.test(url)) {
            h.state.posts.push({ url, body: JSON.parse(init.body) });
            return gate.promise;
        }
        return Promise.resolve({ ok: true, json: async () => ({ campaigns: [] }) });
    });

    const first = h.cs.actions.doPublish();
    const second = h.cs.actions.doPublish();
    assert.strictEqual(h.state.posts.length, 1,
        "publish: a double tap while pending sends only one request");
    assert.deepStrictEqual(h.state.posts[0].body, { list_id: "list-1", channels: ["email"] },
        "publish: the single fan-out names the same list and channel pair");

    assert.strictEqual(h.publishBtn.disabled, true, "publish: the button is disabled while pending");
    assert.strictEqual(h.publishBtn.getAttribute("aria-busy"), "true",
        "publish: the button advertises the pending state");
    assert.strictEqual(h.publishStatus.style.display, "block", "publish: the inline status is visible");
    assert.strictEqual(h.publishStatus.textContent, "Publishing…", "publish: the pending status is announced");

    gate.resolve({ ok: true, json: async () => ({ channels: { email: { sent: 2, failed: 0, skipped: 0 } } }) });
    await Promise.all([first, second]);
    await flush(20);

    assert.strictEqual(h.state.posts.length, 1, "publish: settling the request still leaves one POST");
    assert.strictEqual(h.publishBtn.disabled, false, "publish: the button is enabled after settling");
    assert.strictEqual(h.publishBtn.getAttribute("aria-busy"), "false", "publish: the pending flag is cleared");
    assert.strictEqual(h.dialog.style.display, "none", "publish: the dialog closes only after the send");
    assert(/Published: 2 sent/.test(h.status.textContent),
        "publish: the single send reports its totals, got " + h.status.textContent);
}

async function campaignPublishRejectionSurfacesAndRetries() {
    const h = bootCampaigns({
        beforeRecovery(harness) {
            harness.cs.actions.doPublish = function () {
                harness.state.publishCalls += 1;
                return Promise.reject(new Error("network"));
            };
        },
    });

    const first = h.cs.actions.doPublish();
    const second = h.cs.actions.doPublish();
    assert.strictEqual(h.state.publishCalls, 1, "publish: only one rejected publish runs at a time");
    await first.catch(() => undefined);
    await second.catch(() => undefined);
    await flush(10);

    assert.strictEqual(h.publishStatus.style.display, "block", "publish: a rejected publish keeps the status visible");
    assert.strictEqual(h.publishStatus.textContent, "Publish failed: network",
        "publish: the rejection is reported inline");
    assert.strictEqual(h.publishBtn.disabled, false, "publish: a rejection re-enables the retry path");

    const retry = h.cs.actions.doPublish();
    await retry.catch(() => undefined);
    assert.strictEqual(h.state.publishCalls, 2, "publish: a retry after settling is a single new attempt");
}

async function campaignPublishFailureResponseAndSequentialRetry() {
    const h = bootCampaigns();
    h.setList(async () => campaignFixture());
    let posts = 0;
    h.setFetch(async (url) => {
        if (/\/publish$/.test(url)) {
            posts += 1;
            if (posts === 1) return { ok: false, status: 502, json: async () => ({ error: "provider down" }) };
            return { ok: true, json: async () => ({ channels: { email: { sent: 1, failed: 0, skipped: 0 } } }) };
        }
        return { ok: true, json: async () => ({ campaigns: [] }) };
    });

    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(posts, 1, "publish: a failed response sends one POST");
    assert(/Publish failed: provider down\. Nothing was sent\./.test(h.publishStatus.textContent),
        "publish: the provider failure is honest, got " + h.publishStatus.textContent);
    assert.strictEqual(h.publishBtn.disabled, false, "publish: a failed response re-enables publish");

    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(posts, 2, "publish: the retry after a settled failure is a second sequential POST");
}

/* -------------------------------------------------------------- approvals */

function approvalFixture() {
    return {
        id: "appr-1", doc_id: "DOC-9", title: "Supplier contract", owner: "owner@example.com",
        status: "in_review", current_step: 0, version_hash: "abc123hash",
        route: [{
            id: "reviewers", title: "Parallel reviewers", kind: "review", mode: "parallel",
            approvers: ["reviewer@example.com"], groups: [], sla_secs: 3600, escalate_to: null, quorum: 0,
        }],
        decisions: [],
    };
}

function bootApprovals() {
    const document = mini.createDocument();
    const root = appRoot(document, "approvals");
    const status = document.createElement("div");
    status.setAttribute("id", "apprStatus");
    status.setAttribute("class", "gb-appr-status");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("aria-atomic", "true");
    root.appendChild(status);
    ["apprList", "apprDetail", "apprTrail", "apprActions", "apprRoute", "apprRevision"]
        .forEach((id) => element(document, "div", id));

    const timers = new Map();
    let timerId = 0;
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        Intl, Date, Math, JSON, Promise,
        setTimeout(fn) { timerId += 1; timers.set(timerId, fn); return timerId; },
        clearTimeout(id) { timers.delete(id); },
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        fetch() { return Promise.reject(new Error("approvals tests stub the api")); },
        gbT: t,
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("approvals/modules/01_state.js"), context, { filename: "approvals/01_state.js" });
    vm.runInContext(src("approvals/modules/02_api.js"), context, { filename: "approvals/02_api.js" });
    vm.runInContext(src("approvals/modules/03_render.js"), context, { filename: "approvals/03_render.js" });
    vm.runInContext(src("approvals/modules/04_events.js"), context, { filename: "approvals/04_events.js" });

    const A = sandbox.GBApprovals;
    const record = approvalFixture();
    A.state.records = [record];
    A.state.selectedId = record.id;
    A.state.record = record;
    A.state.listState = "ready";
    A.render.renderAll();
    A.events.bind();

    return {
        A, document, status, record, timers,
        setValue(id, value) { const el = document.getElementById(id); if (el) el.value = value; },
        action(name) { return document.querySelector('#apprActions [data-action="' + name + '"]'); },
        refreshRecord() {
            A.state.records = [record];
            A.state.selectedId = record.id;
            A.state.record = record;
            A.state.listState = "ready";
            A.render.renderAll();
        },
    };
}

function deniedError(message) {
    return Object.assign(new Error(message || "Forbidden"), { status: 403 });
}

async function approvalDeniedApproveKeepsPendingAndDraft() {
    const h = bootApprovals();
    const gate = deferred();
    const calls = [];
    h.A.api.decide = function (id, input) { calls.push({ id, input }); return gate.promise; };

    h.setValue("apprActor", "reviewer@example.com");
    h.setValue("apprReason", "Needs legal sign-off");
    h.setValue("apprComment", "Please re-check clause 4.");
    const button = h.action("approve");
    button.click();

    assert.strictEqual(calls.length, 1, "approve denied: one decision request is sent");
    assert.strictEqual(button.disabled, true, "approve denied: the button is locked during the request");
    assert.strictEqual(button.getAttribute("aria-busy"), "true", "approve denied: the pending state is announced");

    h.action("approve").click();
    assert.strictEqual(calls.length, 1, "approve denied: a second click while pending sends no second decision");

    gate.reject(deniedError("Forbidden"));
    await flush(30);

    assert.strictEqual(h.A.state.record.status, "in_review", "approve denied: the record stays pending");
    assert.strictEqual(h.A.state.records[0].status, "in_review", "approve denied: the list entry stays pending");
    assert.strictEqual(h.record.decisions.length, 0, "approve denied: no signed decision was recorded");

    assert(/Not authorized: Forbidden\. The approval is still pending — nothing was changed\./
        .test(h.status.textContent), "approve denied: inline feedback says it is still pending, got " + h.status.textContent);
    assert(h.status.classList.contains("gb-appr-error"), "approve denied: the feedback is painted as an error");
    assert.strictEqual(h.status.getAttribute("role"), "status", "approve denied: feedback is a live status region");
    assert.strictEqual(h.status.getAttribute("aria-live"), "polite", "approve denied: feedback is announced politely");

    assert.strictEqual(h.document.getElementById("apprReason").value, "Needs legal sign-off",
        "approve denied: the typed reason draft is restored after the re-render");
    assert.strictEqual(h.document.getElementById("apprComment").value, "Please re-check clause 4.",
        "approve denied: the typed comment draft is restored after the re-render");
    assert.strictEqual(h.action("approve").disabled, false, "approve denied: approve is available again");
    assert.strictEqual(h.action("sign").disabled, false, "approve denied: sign is still available");
    assert(/No decisions recorded yet/.test(h.document.getElementById("apprTrail").textContent),
        "approve denied: the trail still shows no decision");

    const sent = calls[0].input;
    assert.strictEqual(calls[0].id, h.record.id, "approve denied: the decision names the record");
    assert.strictEqual(sent.decision, "approve", "approve denied: the request carried the approve decision");
    assert.strictEqual(sent.reason, "Needs legal sign-off", "approve denied: the typed reason was sent");
    assert.strictEqual(sent.comment, "Please re-check clause 4.", "approve denied: the typed comment was sent");
    assert.strictEqual(sent.version_hash, h.record.version_hash, "approve denied: the request carried the version hash");
}

async function approvalDeniedSignKeepsPendingAndDraft() {
    const h = bootApprovals();
    const gate = deferred();
    const calls = [];
    h.A.api.sign = function (id, input) { calls.push({ id, input }); return gate.promise; };

    h.setValue("apprActor", "signer@example.com");
    h.setValue("apprReason", "Reviewed with counsel");
    h.setValue("apprComment", "Signed copy requested.");
    h.action("sign").click();
    assert.strictEqual(calls.length, 1, "sign denied: one signature request is sent");
    h.action("sign").click();
    assert.strictEqual(calls.length, 1, "sign denied: a second click while pending sends no second signature");

    gate.reject(deniedError("Forbidden"));
    await flush(30);

    assert.strictEqual(h.A.state.record.status, "in_review", "sign denied: the record stays pending");
    assert.strictEqual(h.record.decisions.length, 0, "sign denied: no signature was recorded");
    assert(/Not authorized: Forbidden\. The approval is still pending — nothing was changed\./
        .test(h.status.textContent), "sign denied: inline feedback says it is still pending, got " + h.status.textContent);
    assert(h.status.classList.contains("gb-appr-error"), "sign denied: the feedback is painted as an error");
    assert.strictEqual(h.document.getElementById("apprReason").value, "Reviewed with counsel",
        "sign denied: the typed reason draft is restored");
    assert.strictEqual(h.document.getElementById("apprComment").value, "Signed copy requested.",
        "sign denied: the typed comment draft is restored");
    assert.strictEqual(h.action("sign").disabled, false, "sign denied: sign is available again");
    assert.strictEqual(h.action("approve").disabled, false, "sign denied: approve is still available");

    assert.strictEqual(calls[0].input.actor, "signer@example.com", "sign denied: the actor was sent");
    assert.strictEqual(calls[0].input.comment, "Signed copy requested.", "sign denied: the typed comment was sent");
}

async function approvalDeniedDiffersFromTransientFailure() {
    const h = bootApprovals();
    h.A.api.decide = function () {
        return Promise.reject(Object.assign(new Error("boom"), { status: 500 }));
    };
    h.setValue("apprReason", "Escalation note");
    h.action("approve").click();
    await flush(30);

    assert.strictEqual(h.A.state.record.status, "in_review", "500: the record stays pending");
    assert.strictEqual(h.status.textContent, "Decision failed: boom",
        "500: a transient failure gets the generic decision error, not the denial message");
    assert(!/Not authorized/.test(h.status.textContent), "500: a 500 is not reported as a denial");
    assert.strictEqual(h.document.getElementById("apprReason").value, "Escalation note",
        "500: the typed draft is preserved on a transient failure");
}

async function main() {
    await test("row 6 · failed campaigns list shows an error row and a working retry", campaignFailedLoadShowsRetry);
    await test("row 6 · denied campaigns list gets permission state and recovers on retry", campaignDeniedLoadAndRetrySucceeds);
    await test("row 6 · parallel campaign loads reuse one in-flight request", campaignParallelLoadIsDeduped);
    await test("row 6 · Instagram-only failure keeps the campaign list visible", campaignInstagramFailureKeepsList);
    await test("row 6 · publish pending guard sends exactly one fan-out", campaignPublishPendingSingleSubmit);
    await test("row 6 · rejected publish surfaces inline and retries after settling", campaignPublishRejectionSurfacesAndRetries);
    await test("row 6 · failed publish response is reported and retried sequentially", campaignPublishFailureResponseAndSequentialRetry);
    await test("row 8 · denied approve keeps record pending, restores draft, shows feedback", approvalDeniedApproveKeepsPendingAndDraft);
    await test("row 8 · denied sign keeps record pending, restores draft, shows feedback", approvalDeniedSignKeepsPendingAndDraft);
    await test("row 8 · a denied decision is distinguishable from a transient failure", approvalDeniedDiffersFromTransientFailure);
    console.log("\n" + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
