#!/usr/bin/env node
"use strict";

/*
 * #4099 — Campaigns rolling contact frequency preview, offline.
 *
 * Loads the shipped audience + frequency modules into a vm sandbox and drives
 * the preview API with synthetic responses. Nothing is sent, reserved or
 * written: the only API the panel may call is the list preview.
 *
 * Run: node botui/ui/suite/tests/issue_4099_frequency_preview_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");
const { deferred, flush, t } = require("../../../tests/lib/offline_utils.js");
const SUITE = path.resolve(__dirname, "..");
const src = (relative) => fs.readFileSync(path.join(SUITE, relative), "utf8");

/* The shipped modules use `append(...nodes)`; the shared mini DOM only ships
   `appendChild`. Add the browser shape for this offline test. */
if (typeof mini.MiniNode.prototype.append !== "function") {
    mini.MiniNode.prototype.append = function append(...nodes) {
        nodes.forEach((node) => this.appendChild(node));
    };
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

const AT = "2026-12-15T09:00:00.000Z";
const NEXT = "2026-12-22T09:00:00.000Z";

function appliedPreview() {
    return {
        preview: {
            matched_count: 4,
            suppressed_count: 1,
            first_matches: [
                { id: "c1", name: "Ana", email: "ana@example.com", status: "customer" },
                { id: "c2", name: "Bea", email: "bea@example.com", status: "customer" },
            ],
            frequency: {
                policy_id: "rolling:2/7d",
                limit: 2,
                window_days: 7,
                scheduled_at: AT,
                eligible_count: 2,
                held_count: 1,
                suppressed_count: 1,
                next_eligible_at: NEXT,
                held: [{
                    id: "c1", name: "Ana", email: "ana@example.com", exposure: 2,
                    limit: 2, reason: "frequency-limit", next_eligible_at: NEXT,
                }],
            },
        },
    };
}

function bootPreview() {
    const document = mini.createDocument();
    const form = document.createElement("form");
    form.setAttribute("id", "campaign-form");
    document.body.appendChild(form);
    const editor = document.createElement("div");
    editor.className = "studio-editor-area";
    form.appendChild(editor);
    const name = document.createElement("input");
    name.setAttribute("id", "campaign-name");
    name.value = "Winter launch";
    form.appendChild(name);
    const budget = document.createElement("input");
    budget.setAttribute("id", "campaign-budget");
    budget.value = "";
    form.appendChild(budget);
    const subject = document.createElement("input");
    subject.setAttribute("id", "campaign-subject");
    subject.value = "Winter offer";
    form.appendChild(subject);
    const schedule = document.createElement("input");
    schedule.setAttribute("id", "campaign-schedule");
    schedule.value = "2026-12-15T09:00";
    form.appendChild(schedule);
    const channel = document.createElement("select");
    channel.setAttribute("id", "campaign-channel");
    const email = document.createElement("option");
    email.value = "email";
    channel.appendChild(email);
    const multi = document.createElement("option");
    multi.value = "multi";
    channel.appendChild(multi);
    channel.value = "email";
    form.appendChild(channel);

    const rosterPreview = () => ({
        preview: { matched_count: 4, suppressed_count: 1, first_matches: [] },
    });
    const state = {
        previews: [],
        network: [],
        preview: async (id, body) => (body && body.frequency ? appliedPreview() : rosterPreview()),
    };
    const sandbox = {
        document, Date, Intl, Math, JSON, Promise,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 0; }, clearTimeout() {}, setInterval() { return 0; }, clearInterval() {},
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        campaignsT: t,
        fetch() { state.network.push("unexpected"); throw new Error("no network in this test"); },
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("js/campaigns/01_state.js"), context, { filename: "js/campaigns/01_state.js" });
    vm.runInContext(src("js/campaigns/05_actions.js"), context, { filename: "js/campaigns/05_actions.js" });
    vm.runInContext(src("js/campaigns/08_audience.js"), context, { filename: "js/campaigns/08_audience.js" });
    vm.runInContext(src("js/campaigns/13_frequency.js"), context, { filename: "js/campaigns/13_frequency.js" });

    const cs = sandbox.CampStudio;
    cs.editor = { getContent() { return "Body copy"; } };
    cs.preview = { plainText(value) { return String(value || "").replace(/<[^>]*>/g, " "); } };
    cs.monitor = { load() {} };
    cs.api.lists = async () => [{ id: "list-1", name: "VIP list", member_count: 4 }];
    cs.api.previewList = (id, body) => {
        state.previews.push({ id, body: body || {} });
        return state.preview(id, body || {});
    };

    const audience = cs.audience;
    const frequency = cs.frequency;
    audience.mount();
    const helpers = {
        cs, audience, frequency, state, document, form, schedule, channel,
        setPreview(fn) { state.preview = fn; },
        lastBody() { return state.previews[state.previews.length - 1].body; },
        async selectList(id) {
            const select = document.getElementById("campaign-audience-list");
            select.value = id || "list-1";
            audience.selected = select.value;
            audience.refresh();
            await flush(30);
        },
        enable(limit, days) {
            const checkbox = document.getElementById("campaign-frequency-enabled");
            if (limit !== undefined) document.getElementById("campaign-frequency-limit").value = String(limit);
            if (days !== undefined) document.getElementById("campaign-frequency-window").value = String(days);
            checkbox.checked = true;
            checkbox.dispatchEvent({ type: "change", target: checkbox });
        },
        change(id, value) {
            const input = document.getElementById(id);
            input.value = value;
            input.dispatchEvent({ type: "change", target: input });
        },
    };
    return helpers;
}

async function policyAndDateTravelWithThePreview() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);

    const body = h.lastBody();
    assert.strictEqual(body.frequency.limit, 2, "request: the cap is sent");
    assert.strictEqual(body.frequency.window_days, 7, "request: the rolling window is sent");
    assert.strictEqual(JSON.stringify(body.frequency.channels), JSON.stringify(["email"]),
        "request: the selected channel scopes the counter");
    assert.strictEqual(JSON.stringify(body.frequency.delivery_types), JSON.stringify(["sent", "delivered"]),
        "request: only qualifying delivery types consume a slot");
    assert.strictEqual(body.frequency.policy_id, "rolling:2/7d", "request: the policy id names its bounds");
    assert.strictEqual(body.scheduled_at, new Date("2026-12-15T09:00").toISOString(),
        "request: the proposed send time is the window anchor");
    assert.deepStrictEqual(h.state.network, [], "preview: no network call other than the preview");
    assert.strictEqual(h.state.previews.length, 2, "preview: enabling the limit recalculates once");
}

async function mutuallyExclusiveCountsAndNextEligibility() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);

    assert.strictEqual(h.document.getElementById("campaign-audience-count").textContent, "2",
        "counts: eligible excludes the held contact and the suppressed match");
    assert.strictEqual(h.document.getElementById("campaign-audience-excluded").textContent, "1",
        "counts: suppressed matches stay separate");
    assert.strictEqual(h.document.getElementById("campaign-frequency-eligible").textContent, "2",
        "counts: frequency panel shows the same eligible number");
    assert.strictEqual(h.document.getElementById("campaign-frequency-held").textContent, "1",
        "counts: one contact is held by the frequency limit");
    assert.strictEqual(h.document.getElementById("campaign-frequency-suppressed").textContent, "1",
        "counts: consent exclusions are reported once");
    assert.strictEqual(h.frequency.state, "ready", "state: the preview is ready");
    const audienceLine = h.document.getElementById("campaign-audience-status").textContent;
    assert(/2 eligible, 1 held by the frequency limit, 1 suppressed/.test(audienceLine),
        "status: the audience line names all three mutually exclusive counts, got " + audienceLine);

    const held = h.document.getElementById("campaign-frequency-held-list");
    assert(/Ana/.test(held.textContent), "held list: names the contact held by frequency");
    assert(/2 of 2/.test(held.textContent), "held list: shows the exposure against the cap");
    const time = held.querySelector("time");
    assert(time, "held list: renders a machine-readable eligibility time");
    assert.strictEqual(time.getAttribute("datetime"), NEXT, "held list: next eligibility uses the server instant");
    assert.strictEqual(h.audience.validate().ok, true, "validation: a current preview allows scheduling");
}

async function channelAndDateChangesRecalculate() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);

    h.channel.value = "multi";
    h.cs.events.emit("channel-changed", "multi");
    await flush(30);
    assert.strictEqual(JSON.stringify(h.lastBody().frequency.channels), JSON.stringify([]),
        "channel: multi means the counter is shared across every channel");

    h.schedule.value = "2026-12-18T14:30";
    h.schedule.dispatchEvent({ type: "change", target: h.schedule });
    await flush(30);
    assert.strictEqual(h.lastBody().scheduled_at, new Date("2026-12-18T14:30").toISOString(),
        "date: moving the send date re-anchors the rolling window");
}

async function missingFrequencyIsAStaleBlockedState() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);

    h.setPreview(async () => ({
        preview: { matched_count: 4, suppressed_count: 1, first_matches: [] },
    }));
    h.audience.refresh();
    await flush(30);

    assert.strictEqual(h.frequency.state, "stale", "stale: a response without frequency counts is stale");
    assert(/Frequency counts could not be calculated/.test(
        h.document.getElementById("campaign-frequency-status").textContent),
        "stale: the panel explains why the count is missing");
    assert(/Frequency eligibility is out of date/.test(
        h.document.getElementById("campaign-validation").textContent),
        "stale: scheduling is blocked with the frequency reason");
    assert.strictEqual(h.audience.validate().ok, false, "stale: validation refuses to schedule");
}

async function failedPreviewBlocksInsteadOfGuessing() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);

    h.setPreview(async () => { throw Object.assign(new Error("boom"), { status: 503 }); });
    h.audience.refresh();
    await flush(30);

    assert.strictEqual(h.audience.previewState, "unavailable", "error: the audience becomes unavailable");
    assert.strictEqual(h.document.getElementById("campaign-audience-count").textContent, "—",
        "error: no guessed eligible count is painted");
    assert.strictEqual(h.document.getElementById("campaign-frequency-held").textContent, "—",
        "error: no guessed held count is painted");
    assert(/could not be calculated/.test(
        h.document.getElementById("campaign-frequency-status").textContent),
        "error: the frequency panel reports the failure");
    assert.strictEqual(h.audience.validate().ok, false, "error: scheduling stays blocked");
}

async function disablingTheLimitRestoresTheRosterCount() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);
    assert.strictEqual(h.document.getElementById("campaign-audience-count").textContent, "2",
        "disable: the limited count is shown first");

    const checkbox = h.document.getElementById("campaign-frequency-enabled");
    checkbox.checked = false;
    checkbox.dispatchEvent({ type: "change", target: checkbox });
    await flush(30);

    assert.strictEqual(h.lastBody().frequency, undefined, "disable: the request no longer asks for a limit");
    assert.strictEqual(h.document.getElementById("campaign-audience-count").textContent, "4",
        "disable: the roster matched count returns");
    assert.strictEqual(h.document.getElementById("campaign-frequency-held").textContent, "—",
        "disable: the held counter is cleared");
    assert.strictEqual(h.document.getElementById("campaign-frequency-fields").disabled, true,
        "disable: the policy inputs are disabled");
}

async function storedPolicyIsRestoredWithTheCampaign() {
    const h = bootPreview();
    await flush(30);
    h.audience.openFromCampaign({
        id: "c1",
        metrics: { list_id: "list-1", frequency: { limit: 3, window_days: 14 } },
    });
    await flush(30);

    const body = h.lastBody();
    assert.strictEqual(h.frequency.enabled(), true, "restore: the saved policy turns the limit back on");
    assert.strictEqual(body.frequency.limit, 3, "restore: the saved cap is sent");
    assert.strictEqual(body.frequency.window_days, 14, "restore: the saved window is sent");
    assert.strictEqual(h.document.getElementById("campaign-frequency-limit").value, "3",
        "restore: the cap input matches the saved policy");
}

async function aLatePreviewCannotOverwriteTheNewestPlan() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);

    const first = deferred();
    h.setPreview(() => first.promise);
    h.document.getElementById("campaign-frequency-limit").value = "1";
    h.frequency.changed();
    await flush(5);

    const second = appliedPreview();
    second.preview.frequency.eligible_count = 1;
    second.preview.frequency.held_count = 2;
    second.preview.frequency.held = [
        { id: "c1", name: "Ana", exposure: 2, limit: 1, next_eligible_at: NEXT },
        { id: "c2", name: "Bea", exposure: 1, limit: 1, next_eligible_at: NEXT },
    ];
    h.state.preview = async () => second;
    h.audience.refresh();
    await flush(30);

    first.resolve(appliedPreview());
    await flush(30);

    assert.strictEqual(h.document.getElementById("campaign-frequency-eligible").textContent, "1",
        "concurrency: the newest plan's eligible count wins");
    assert.strictEqual(h.document.getElementById("campaign-frequency-held").textContent, "2",
        "concurrency: the late response cannot restore the old held count");
}

async function saveKeepsThePolicyAndExclusiveSummary() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);

    let created = null;
    h.cs.api.create = async (payload) => { created = payload; return { id: "c9" }; };
    await h.cs.actions.save();

    assert(created, "save: the draft reaches the campaign API");
    assert.strictEqual(created.metrics.frequency.limit, 2, "save: the rolling cap travels with the plan");
    assert.strictEqual(created.metrics.frequency.window_days, 7, "save: the window travels with the plan");
    assert.strictEqual(created.metrics.audience.eligible, 2,
        "save: the stored summary is the eligible count, not the roster");
    assert.strictEqual(created.metrics.audience.held, 1, "save: the stored summary keeps the held count");
    assert.strictEqual(created.metrics.audience.excluded, 1, "save: consent exclusions stay separate");
    assert.deepStrictEqual(h.state.network, [], "save: editing the plan sends no message");
}

async function aRetryKeepsTheSameCounts() {
    const h = bootPreview();
    await flush(30);
    await h.selectList();
    h.enable(2, 7);
    await flush(30);
    const first = h.document.getElementById("campaign-frequency-held").textContent;

    h.audience.refresh();
    await flush(30);

    assert.strictEqual(h.document.getElementById("campaign-frequency-held").textContent, first,
        "retry: refreshing the preview keeps one held contact, not two");
    assert.strictEqual(h.state.previews.length, 3, "retry: the preview itself issues no delivery");
    assert.deepStrictEqual(h.state.network, [], "retry: nothing is sent while previewing");
}

async function main() {
    await test("preview carries policy, channel and proposed send date", policyAndDateTravelWithThePreview);
    await test("counts are mutually exclusive and next eligibility is shown", mutuallyExclusiveCountsAndNextEligibility);
    await test("channel and date changes re-anchor the rolling window", channelAndDateChangesRecalculate);
    await test("missing frequency counts are a stale, blocked state", missingFrequencyIsAStaleBlockedState);
    await test("a failed preview blocks scheduling instead of guessing", failedPreviewBlocksInsteadOfGuessing);
    await test("disabling the limit restores the roster count", disablingTheLimitRestoresTheRosterCount);
    await test("a stored policy is restored with the campaign", storedPolicyIsRestoredWithTheCampaign);
    await test("saving keeps the policy and the exclusive summary", saveKeepsThePolicyAndExclusiveSummary);
    await test("a late preview cannot overwrite the newest plan", aLatePreviewCannotOverwriteTheNewestPlan);
    await test("a retry keeps one held contact and sends nothing", aRetryKeepsTheSameCounts);
    console.log("\n" + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
