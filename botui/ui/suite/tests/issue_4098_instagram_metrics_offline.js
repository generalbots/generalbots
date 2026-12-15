#!/usr/bin/env node
"use strict";

/*
 * #4098 — Campaign Monitor must report measured activity only.
 *
 * An Instagram post carries no delivery counters until the platform reports
 * them. The adapter used to substitute `{ sent: 1 }` for the whole metrics
 * object, so a draft looked like one delivered send. These offline checks pin
 * the rule: only a non-negative integer is a measurement, an absent/null/malformed
 * count is rendered as "not measured", and the aggregate strip sums measured
 * rows only while saying the totals are partial.
 *
 * Run: node botui/ui/suite/tests/issue_4098_instagram_metrics_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { bootCampaigns } = require("../../../tests/lib/campaigns_harness.js");
const { flush } = require("../../../tests/lib/offline_utils.js");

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

const SENT = 3;
const DELIVERED = 4;
const OPENED = 5;
const CLICKED = 6;
const REPLIED = 7;

function post(id, status, metrics, createdAt) {
    const row = { id, title: id + " post", status, created_at: createdAt || "2026-12-01T10:00:00Z" };
    if (metrics !== undefined) row.metrics = metrics;
    return row;
}

function row(h, id) {
    const found = h.body.querySelector('tr[data-id="' + encodeURIComponent(id) + '"]');
    assert(found, "monitor row " + id + " is rendered");
    return found;
}

function cell(h, id, index) {
    return row(h, id).cells[index];
}

function totals(h) {
    return h.document.getElementById("studio-monitor-totals").textContent;
}

async function loadInstagram(h, campaigns) {
    h.setList(async () => []);
    h.setInstagram(async () => ({ campaigns }));
    await h.cs.monitor.load();
    await flush(20);
}

/* ------------------------------------------------------- missing metrics */

async function missingMetricsNeverBecomeASend() {
    const h = bootCampaigns();
    await loadInstagram(h, [
        post("draft", "draft", undefined, "2026-12-04T10:00:00Z"),
        post("scheduled", "scheduled", null, "2026-12-03T10:00:00Z"),
        post("blank", "published", {}, "2026-12-02T10:00:00Z"),
        post("zero", "published", {
            sent: 0, delivered: 0, opened: 0, clicked: 0, replied: 0, failed: 0,
        }, "2026-12-01T10:00:00Z"),
    ]);

    for (const id of ["draft", "scheduled", "blank"]) {
        assert.strictEqual(cell(h, id, SENT).textContent, "—",
            id + ": an absent sent count is shown as not measured");
        assert.strictEqual(cell(h, id, SENT).getAttribute("data-measured"), "false",
            id + ": the cell is marked unmeasured");
        assert.strictEqual(cell(h, id, SENT).getAttribute("title"), "Not measured",
            id + ": the cell explains why the count is missing");
        assert.strictEqual(cell(h, id, SENT).getAttribute("aria-label"), "Not measured",
            id + ": a screen reader hears the same explanation");
        assert.notStrictEqual(cell(h, id, SENT).textContent, "1",
            id + ": no implicit single send is fabricated");
    }
    assert.strictEqual(cell(h, "zero", SENT).textContent, "0",
        "a genuine measured zero stays zero");
    assert.strictEqual(cell(h, "zero", SENT).getAttribute("data-measured"), "true",
        "a measured zero is not confused with missing telemetry");

    assert(/^4 campaigns/.test(totals(h)), "the strip counts every visible campaign, got " + totals(h));
    assert(/0 Sent/.test(totals(h)), "the measured zero is added, got " + totals(h));
    assert(/3 unmeasured/.test(totals(h)), "the three unmeasured campaigns are named, got " + totals(h));
    assert(/totals are partial/.test(totals(h)), "the strip declares the totals incomplete, got " + totals(h));
    assert(!/1 Sent/.test(totals(h)), "the aggregate never invents one send, got " + totals(h));
}

async function malformedCountsAreNotMeasurements() {
    const h = bootCampaigns();
    await loadInstagram(h, [post("weird", "published", {
        sent: -1, delivered: 1.5, opened: "3", clicked: true, replied: null, failed: NaN,
    })]);

    for (const index of [SENT, DELIVERED, OPENED, CLICKED, REPLIED]) {
        assert.strictEqual(cell(h, "weird", index).textContent, "—",
            "column " + index + " rejects a non-count value");
        assert.strictEqual(cell(h, "weird", index).getAttribute("data-measured"), "false",
            "column " + index + " is marked unmeasured");
    }
    assert(/^1 campaigns/.test(totals(h)), "the malformed row is still counted as a campaign, got " + totals(h));
    assert(/— Sent/.test(totals(h)), "a row with no measured sent count shows no sent subtotal, got " + totals(h));
    assert(/1 unmeasured/.test(totals(h)), "the row is declared unmeasured, got " + totals(h));
}

/* ------------------------------------------------------- measured subtotal */

async function knownSubtotalIsIncomplete() {
    const h = bootCampaigns();
    h.setList(async () => [{
        id: "email", name: "Email blast", campaign_type: "email", status: "published",
        created_at: "2026-12-02T10:00:00Z", metrics: { sent: 7 },
    }]);
    h.setInstagram(async () => ({ campaigns: [
        post("ig", "draft", undefined, "2026-12-01T10:00:00Z"),
    ] }));
    await h.cs.monitor.load();
    await flush(20);

    assert(/^2 campaigns/.test(totals(h)), "both channels are in the aggregate, got " + totals(h));
    assert(/7 Sent/.test(totals(h)), "the known subtotal is seven, got " + totals(h));
    assert(!/8 Sent/.test(totals(h)), "the unknown row adds no phantom send, got " + totals(h));
    assert(/1 unmeasured/.test(totals(h)), "the known subtotal is visibly incomplete, got " + totals(h));
    assert.strictEqual(cell(h, "ig", SENT).textContent, "—", "the Instagram row has no sent count");
    assert.strictEqual(cell(h, "email", SENT).textContent, "7", "the measured row keeps its count");
}

/* ---------------------------------------------------------- filter reload */

async function filtersAndReloadReuseMeasuredCounts() {
    const h = bootCampaigns();
    h.setList(async () => [
        { id: "email-1", name: "First", campaign_type: "email", status: "published",
            created_at: "2026-12-02T10:00:00Z", metrics: { sent: 7 } },
        { id: "email-2", name: "Second", campaign_type: "email", status: "published",
            created_at: "2026-12-02T09:00:00Z", metrics: { sent: 2 } },
    ]);
    h.setInstagram(async () => ({ campaigns: [
        post("ig-zero", "published", { sent: 0 }, "2026-12-01T10:00:00Z"),
        post("ig-missing", "draft", undefined, "2026-12-01T09:00:00Z"),
    ] }));

    ["all", "email", "instagram"].forEach(function (name) {
        const chip = h.document.createElement("button");
        chip.setAttribute("data-monitor-filter", name);
        h.root.appendChild(chip);
    });
    h.cs.monitor.bindFilters();
    await h.cs.monitor.load();
    await flush(20);

    assert(/^4 campaigns/.test(totals(h)), "all channels are aggregated, got " + totals(h));
    assert(/9 Sent/.test(totals(h)), "measured sends across both channels are summed, got " + totals(h));

    h.root.querySelector('[data-monitor-filter="instagram"]').click();
    assert.strictEqual(h.cs.state.monitorFilter, "instagram", "the Instagram filter is active");
    assert.strictEqual(h.body.querySelectorAll("tr").length, 2, "only Instagram rows remain");
    assert(!/First/.test(h.body.textContent), "the email rows are filtered out");
    assert(/0 Sent/.test(totals(h)), "a measured zero survives the filter, got " + totals(h));
    assert(/1 unmeasured/.test(totals(h)), "the filtered totals still flag the missing row, got " + totals(h));

    h.root.querySelector('[data-monitor-filter="email"]').click();
    assert(/2 campaigns/.test(totals(h)), "the email filter recounts two rows, got " + totals(h));
    assert(/9 Sent/.test(totals(h)), "the email filter keeps the measured subtotal, got " + totals(h));
    assert(!/unmeasured/.test(totals(h)), "fully measured rows add no partial note, got " + totals(h));

    h.root.querySelector('[data-monitor-filter="all"]').click();
    h.setList(async () => [{
        id: "email-3", name: "Third", campaign_type: "email", status: "published",
        created_at: "2026-12-03T10:00:00Z", metrics: { sent: 5 },
    }]);
    h.setInstagram(async () => ({ campaigns: [] }));
    await h.cs.monitor.load();
    await flush(20);
    assert(/^1 campaigns/.test(totals(h)), "a reload replaces the campaign list, got " + totals(h));
    assert(/5 Sent/.test(totals(h)), "a reload recomputes from fresh rows, got " + totals(h));
    assert(!/9 Sent/.test(totals(h)), "no stale subtotal survives the reload, got " + totals(h));
}

/* ------------------------------------------------------ empty / unavailable */

async function emptyAndUnavailableSourcesStayHonest() {
    const h = bootCampaigns();
    await loadInstagram(h, []);

    assert(/No campaigns yet/.test(h.body.textContent), "the empty list keeps its empty state");
    assert.strictEqual(totals(h), "", "the empty list shows no aggregate");
    assert(!/—|\d+ Sent/.test(totals(h)), "the empty aggregate measures nothing");

    h.setInstagram(async () => { throw new Error("instagram down"); });
    await h.cs.monitor.load();
    await flush(20);

    assert(/No campaigns yet/.test(h.body.textContent), "an unavailable Instagram feed keeps the list surface");
    assert.strictEqual(totals(h), "", "an unavailable source still shows no invented totals");
    assert(h.state.warns.some((message) => /Instagram feed unavailable/.test(message)),
        "the partial failure is announced");
}

/* ------------------------------------------------- Instagram adapter */

function instagramApi(response) {
    const source = fs.readFileSync(path.join(__dirname, "../js/campaigns/01_state.js"), "utf8");
    const sandbox = {
        fetch: async () => response,
        console: { log() {}, error() {} },
        localStorage: { getItem() { return null; } },
        sessionStorage: { getItem() { return null; } },
    };
    sandbox.window = sandbox;
    vm.runInNewContext(source, sandbox, { filename: "js/campaigns/01_state.js" });
    return sandbox.window.CampStudio.api;
}

async function unavailableInstagramSourceIsNotAnEmptyList() {
    const failed = instagramApi({ ok: false, status: 503, json: async () => ({}) });
    await assert.rejects(failed.listInstagram(), /Instagram campaigns unavailable/,
        "a failed feed rejects so the monitor can keep the campaign list and warn");

    const malformed = instagramApi({ ok: true, json: async () => ({ unexpected: true }) });
    await assert.rejects(malformed.listInstagram(), /Invalid Instagram campaign list/,
        "an unexpected payload is not mistaken for an empty feed");

    const payload = { campaigns: [post("draft", "draft", undefined)] };
    const loaded = instagramApi({ ok: true, json: async () => payload });
    const result = await loaded.listInstagram();
    assert.deepStrictEqual(result.campaigns, payload.campaigns,
        "a successful feed returns the records untouched for the monitor to normalize");
}

async function main() {
    await test("#4098 · draft/scheduled/published posts without metrics add no send", missingMetricsNeverBecomeASend);
    await test("#4098 · negative, fractional, string, boolean and null counts are not measurements", malformedCountsAreNotMeasurements);
    await test("#4098 · one measured record with seven sends plus one unknown subtotals seven and reads partial", knownSubtotalIsIncomplete);
    await test("#4098 · filters and reload reuse the measured counts without stale subtotals", filtersAndReloadReuseMeasuredCounts);
    await test("#4098 · empty lists and unavailable feeds stay honest", emptyAndUnavailableSourcesStayHonest);
    await test("#4098 · an unavailable Instagram feed rejects instead of becoming an empty list", unavailableInstagramSourceIsNotAnEmptyList);
    console.log("\n" + results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
