#!/usr/bin/env node
"use strict";

/*
 * #3363 audit — campaign and approval failure paths, offline:
 *  row 6 campaigns/campaigns-recovery.js + campaigns.html:37 — failed/denied
 *  list load paints the app-root state and a working retry; publish fan-out is
 *  guarded by a publish-pending flag so concurrent calls send once, and every
 *  publish carries a client-generated idempotency key that a retry reuses so
 *  the server replays the prior result instead of fanning out twice.
 *  row 8 approvals/modules/04_events.js:178,236-255 + 02_api.js:33 — a denied
 *  decide/sign keeps the record pending, restores the typed draft and shows
 *  inline feedback; a second click while pending sends no second decision.
 *
 * Run: node botui/ui/suite/tests/issue_3363_campaigns_approvals_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");
const { bootCampaigns, campaignFixture } = require("../../../tests/lib/campaigns_harness.js");
const {
    appRoot, deferred, element, escapeHtml, flush, t,
} = require("../../../tests/lib/offline_utils.js");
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

/* ------------------------------------------------------------- campaigns */

async function campaignFailedLoadShowsRetry() {
    const h = bootCampaigns();
    h.setList(async () => { throw Object.assign(new Error("Failed to list campaigns: 503"), { status: 503 }); });
    await h.cs.monitor.load();

    assert.strictEqual(h.root.getAttribute("data-gb-state"), "error", "campaigns: failed load marks the app root as error");
    assert(/Campaigns are unavailable right now\. Nothing was sent\./.test(h.body.textContent), "campaigns: the failure says nothing was sent");
    assert(!/Loading campaigns/.test(h.body.textContent), "campaigns: the stale loading row is replaced");
    const retry = h.body.querySelectorAll("button");
    assert.strictEqual(retry.length, 1, "campaigns: exactly one retry button is offered");
    assert.strictEqual(retry[0].textContent, "Try again", "campaigns: the retry button is labelled");
    assert.strictEqual(h.state.listCalls, 1, "campaigns: the failure took one list request");

    retry[0].click();
    await flush(40);
    assert.strictEqual(h.state.listCalls, 2, "campaigns: Try again really re-runs the list load");
    assert.strictEqual(h.root.getAttribute("data-gb-state"), "error", "campaigns: the retried load is still unavailable");
    assert.strictEqual(h.body.querySelectorAll("button").length, 1, "campaigns: the retry path stays available");
}

async function campaignDeniedLoadAndRetrySucceeds() {
    const h = bootCampaigns();
    h.setList(async () => { throw Object.assign(new Error("Forbidden"), { status: 403 }); });
    await h.cs.monitor.load();
    assert.strictEqual(h.root.getAttribute("data-gb-state"), "permission", "campaigns: a denied load gets the permission state");
    assert(/permission to perform this action/.test(h.body.textContent), "campaigns: the permission message is inline");

    h.setList(async () => campaignFixture());
    h.body.querySelectorAll("button")[0].click();
    await flush(40);
    assert.strictEqual(h.root.getAttribute("data-gb-state"), null, "campaigns: a successful retry clears the state marker");
    assert(/Spring launch/.test(h.body.textContent), "campaigns: the retried load renders the campaign row");
    assert(!/Try again/.test(h.body.textContent), "campaigns: the retry button is gone after recovery");
}

async function campaignParallelLoadIsDeduped() {
    const h = bootCampaigns();
    const gate = deferred();
    h.setList(() => gate.promise);
    const first = h.cs.monitor.load();
    const second = h.cs.monitor.load();
    assert.strictEqual(first, second, "campaigns: a second load reuses the in-flight promise");
    await flush(2);
    assert.strictEqual(h.state.listCalls, 1, "campaigns: the in-flight guard issues one list request");
    const again = h.cs.monitor.load();
    assert.strictEqual(again, first, "campaigns: further loads still share the open promise");
    await flush(2);
    assert.strictEqual(h.state.listCalls, 1, "campaigns: a third call adds no list request");
    gate.resolve(campaignFixture());
    await first;
    await flush(20);
    assert.strictEqual(h.state.listCalls, 1, "campaigns: no second list request after settling");
    assert(/Spring launch/.test(h.body.textContent), "campaigns: the deduped load still renders the row");
}

async function campaignInstagramFailureKeepsList() {
    const h = bootCampaigns();
    h.setList(async () => campaignFixture());
    h.setInstagram(async () => { throw new Error("instagram down"); });
    await h.cs.monitor.load();
    await flush(10);

    assert.strictEqual(h.root.getAttribute("data-gb-state"), null, "campaigns: an Instagram-only failure paints no service error");
    assert(/Spring launch/.test(h.body.textContent), "campaigns: the campaign list stays on screen");
    assert(!/Loading campaigns/.test(h.body.textContent), "campaigns: the loading row is cleared");
    assert(h.state.warns.some((m) => /Instagram feed unavailable/.test(m)), "campaigns: the partial failure is announced");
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
    assert.strictEqual(h.state.posts.length, 1, "publish: a double tap while pending sends one request");
    const sent = h.state.posts[0].body;
    assert.strictEqual(sent.list_id, "list-1", "publish: the single fan-out names the list");
    assert.deepStrictEqual(sent.channels, ["email"], "publish: the single fan-out names the channel pair");
    assert.strictEqual(typeof sent.idempotency_key, "string", "publish: the fan-out carries an idempotency key");
    assert(sent.idempotency_key.length > 0, "publish: the idempotency key is not empty");
    assert.strictEqual(h.publishBtn.disabled, true, "publish: the button is disabled while pending");
    assert.strictEqual(h.publishBtn.getAttribute("aria-busy"), "true", "publish: the pending state is announced");
    assert.strictEqual(h.publishStatus.style.display, "block", "publish: the inline status is visible");
    assert.strictEqual(h.publishStatus.textContent, "Publishing…", "publish: the pending status is shown");

    gate.resolve({ ok: true, json: async () => ({ channels: { email: { sent: 2, failed: 0, skipped: 0 } } }) });
    await Promise.all([first, second]);
    await flush(20);
    assert.strictEqual(h.state.posts.length, 1, "publish: settling still leaves one POST");
    assert.strictEqual(h.publishBtn.disabled, false, "publish: the button is enabled after settling");
    assert.strictEqual(h.publishBtn.getAttribute("aria-busy"), "false", "publish: the pending flag is cleared");
    assert.strictEqual(h.dialog.style.display, "none", "publish: the dialog closes only after the send");
    assert(/Published: 2 sent/.test(h.status.textContent), "publish: the single send reports its totals, got " + h.status.textContent);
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
    assert.strictEqual(h.publishStatus.textContent, "Publish failed: network", "publish: the rejection is reported inline");
    assert.strictEqual(h.publishBtn.disabled, false, "publish: a rejection re-enables the retry path");
    await h.cs.actions.doPublish().catch(() => undefined);
    assert.strictEqual(h.state.publishCalls, 2, "publish: a retry after settling is a single new attempt");
}

async function campaignPublishFailureResponseIsReported() {
    const h = bootCampaigns();
    h.setList(async () => campaignFixture());
    let posts = 0;
    h.setFetch(async (url) => {
        if (/\/publish$/.test(url)) {
            posts += 1;
            return { ok: false, status: 502, json: async () => ({ error: "provider down" }) };
        }
        return { ok: true, json: async () => ({ campaigns: [] }) };
    });
    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(posts, 1, "publish: a failed response sends one POST");
    assert(/Publish failed: provider down\. Nothing was sent\./.test(h.publishStatus.textContent), "publish: the provider failure is honest");
    assert.strictEqual(h.publishBtn.disabled, false, "publish: a failed response re-enables publish");
}

async function campaignPublishRetryReusesIdempotencyKey() {
    const h = bootCampaigns();
    let attempt = 0;
    h.setFetch(async (url, init) => {
        if (/\/publish$/.test(url)) {
            h.state.posts.push({ url, body: JSON.parse(init.body) });
            attempt += 1;
            if (attempt === 1) {
                return { ok: false, status: 502, json: async () => ({ error: "provider down" }) };
            }
            return { ok: true, json: async () => ({ channels: { email: { sent: 1, failed: 0, skipped: 0 } } }) };
        }
        return { ok: true, json: async () => ({ campaigns: [] }) };
    });

    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(h.state.posts.length, 1, "publish retry: the failed attempt sends one POST");
    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(h.state.posts.length, 2, "publish retry: the retry sends a second POST");
    assert.strictEqual(h.state.posts[1].body.idempotency_key, h.state.posts[0].body.idempotency_key,
        "publish retry: the retry reuses the same idempotency key");
    assert.deepStrictEqual(h.state.posts[1].body.channels, h.state.posts[0].body.channels,
        "publish retry: the retry names the same channels");
    assert(/Published: 1 sent/.test(h.status.textContent), "publish retry: the retry reports the send");
    assert.strictEqual(h.cs.state.publishIdempotencyKey, null, "publish retry: a completed publish releases the key");
}

async function campaignPublishSameKeyReplaysAndNewKeyPublishes() {
    const h = bootCampaigns();
    // A tiny model of the server-side ledger: a key it has already accepted is
    // replayed, and only a fresh key performs another fan-out.
    const accepted = new Map();
    let served = 0;
    let loseFirstResponse = true;
    h.setFetch(async (url, init) => {
        if (!/\/publish$/.test(url)) return { ok: true, json: async () => ({ campaigns: [] }) };
        const body = JSON.parse(init.body);
        h.state.posts.push({ url, body });
        if (!accepted.has(body.idempotency_key)) {
            served += 1;
            accepted.set(body.idempotency_key, {
                ok: true,
                json: async () => ({ channels: { email: { sent: 1, failed: 0, skipped: 0 } }, deduped: false }),
            });
            if (loseFirstResponse) {
                loseFirstResponse = false;
                throw new Error("connection reset after send");
            }
        }
        return accepted.get(body.idempotency_key);
    });

    // The server published, but the client never saw the response.
    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(h.state.posts.length, 1, "idempotency: the first attempt sends one POST");
    assert.strictEqual(served, 1, "idempotency: the server performed one publish");
    assert(/connection reset/.test(h.publishStatus.textContent), "idempotency: the lost response is reported");

    // Same intent: the reused key makes the server replay the prior result.
    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(h.state.posts.length, 2, "idempotency: the retry sends its own POST");
    assert.strictEqual(h.state.posts[1].body.idempotency_key, h.state.posts[0].body.idempotency_key,
        "idempotency: a retry reuses the same key");
    assert.strictEqual(served, 1, "idempotency: the same key does not fan out twice");
    assert(/Published: 1 sent/.test(h.status.textContent), "idempotency: the retry shows the prior result");

    // A deliberate second publish is a new intent: new key, new fan-out.
    await h.cs.actions.doPublish();
    await flush(20);
    assert.strictEqual(h.state.posts.length, 3, "idempotency: a new intent sends a third POST");
    assert.notStrictEqual(h.state.posts[2].body.idempotency_key, h.state.posts[1].body.idempotency_key,
        "idempotency: a new publish intent gets a new key");
    assert.strictEqual(served, 2, "idempotency: two keys mean two publishes");
}
/* -------------------------------------------------------------- approvals */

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
        A, document, status, record,
        setValue(id, value) { const el = document.getElementById(id); if (el) el.value = value; },
        action(name) { return document.querySelector('#apprActions [data-action="' + name + '"]'); },
    };
}

const deniedError = (message) => Object.assign(new Error(message || "Forbidden"), { status: 403 });
const DENIED = /Not authorized: Forbidden\. The approval is still pending — nothing was changed\./;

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

    gate.reject(deniedError());
    await flush(30);
    assert.strictEqual(h.A.state.record.status, "in_review", "approve denied: the record stays pending");
    assert.strictEqual(h.A.state.records[0].status, "in_review", "approve denied: the list entry stays pending");
    assert.strictEqual(h.record.decisions.length, 0, "approve denied: no signed decision was recorded");
    assert(DENIED.test(h.status.textContent), "approve denied: inline feedback says it is still pending, got " + h.status.textContent);
    assert(h.status.classList.contains("gb-appr-error"), "approve denied: the feedback is painted as an error");
    assert.strictEqual(h.status.getAttribute("role"), "status", "approve denied: feedback is a live status region");
    assert.strictEqual(h.status.getAttribute("aria-live"), "polite", "approve denied: feedback is announced politely");
    assert.strictEqual(h.document.getElementById("apprReason").value, "Needs legal sign-off",
        "approve denied: the typed reason draft is restored after the re-render");
    assert.strictEqual(h.document.getElementById("apprComment").value, "Please re-check clause 4.",
        "approve denied: the typed comment draft is restored after the re-render");
    assert.strictEqual(h.action("approve").disabled, false, "approve denied: approve is available again");
    assert.strictEqual(h.action("sign").disabled, false, "approve denied: sign is still available");
    assert(/No decisions recorded yet/.test(h.document.getElementById("apprTrail").textContent), "approve denied: the trail still shows no decision");

    const sent = calls[0].input;
    assert.strictEqual(calls[0].id, h.record.id, "approve denied: the decision names the record");
    assert.strictEqual(sent.decision, "approve", "approve denied: the request carried the approve decision");
    assert.strictEqual(sent.reason, "Needs legal sign-off", "approve denied: the typed reason was sent");
    assert.strictEqual(sent.comment, "Please re-check clause 4.", "approve denied: the typed comment was sent");
    assert.strictEqual(sent.version_hash, h.record.version_hash, "approve denied: the version hash was sent");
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

    gate.reject(deniedError());
    await flush(30);
    assert.strictEqual(h.A.state.record.status, "in_review", "sign denied: the record stays pending");
    assert.strictEqual(h.record.decisions.length, 0, "sign denied: no signature was recorded");
    assert(DENIED.test(h.status.textContent), "sign denied: inline feedback says it is still pending, got " + h.status.textContent);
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
    h.A.api.decide = () => Promise.reject(Object.assign(new Error("boom"), { status: 500 }));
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
    await test("row 6 · failed publish response is reported inline", campaignPublishFailureResponseIsReported);
    await test("row 6 · a publish retry reuses the idempotency key", campaignPublishRetryReusesIdempotencyKey);
    await test("row 6 · same key replays, two keys publish twice", campaignPublishSameKeyReplaysAndNewKeyPublishes);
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
