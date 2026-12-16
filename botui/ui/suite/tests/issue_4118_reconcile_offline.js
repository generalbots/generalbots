#!/usr/bin/env node
"use strict";

/*
 * #4118 — reconcile a recovery attempt with the original sync and show the
 * remaining exceptions.
 *
 * Runs the shipped reconciliation model, actions and view over a Node stub
 * DOM. The fixture is the issue scenario: 100 items, four skipped, six
 * failed, one recovery attempt that repairs four of the six, one replayed
 * success and two still unresolved. Asserts the 94/4/2 report, a separate
 * destination verification, distinct skips and missing items, a 250-item
 * aggregate across pages, two accounts on one provider, all ten catalogs and
 * the no-recovery-on-inspection rule.
 *
 * Offline only: no server, browser, network or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4118_reconcile_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = path.join(ROOT, "botui/ui/suite/integrations/modules");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = ["title", "attempts", "count", "filter", "filter-all", "filter-failing",
    "filter-recovered", "filter-unverified", "summary", "missing", "verification",
    "verification-unavailable", "verify", "verifying", "item", "revision", "initial",
    "last", "remaining", "open", "back", "reason", "no-reason", "unverified",
    "unavailable", "verified-at", "action-retry", "action-verify", "action-none",
    "action-skipped", "action-conflict", "action-planned", "action-previous", "empty"];

const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const readModule = (name) => fs.readFileSync(path.join(MODULES, name), "utf8");
let passed = 0;

function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}

function makeNode(tag) {
    const node = {
        nodeType: 1,
        tagName: String(tag || "div").toUpperCase(),
        children: [],
        slots: {},
        attrs: {},
        className: "",
        textContent: "",
        hidden: false,
        disabled: false,
        selected: false,
        tabIndex: 0,
        scope: "",
        focused: false,
        appendChild(child) { node.children.push(child); return child; },
        setAttribute(name, value) { node.attrs[name] = String(value); },
        getAttribute(name) {
            return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
        },
        querySelector(selector) { return node.slots[selector] || null; },
        focus() { node.focused = true; }
    };
    Object.defineProperty(node, "innerHTML", {
        get() { return ""; },
        set() { node.children = []; }
    });
    return node;
}

const document = {
    createElement: (tag) => makeNode(tag)
};
const root = makeNode("div");
const region = makeNode("div");
root.slots["[data-jobs-detail]"] = region;
root.state = { jobs: null };

const catalog = {
    text(value, fallback) {
        if (value === undefined || value === null || value === "") {
            return fallback === undefined ? "" : fallback;
        }
        return String(value);
    },
    getState(stateRoot) { return stateRoot.state; },
    filesT(key, fallback, params) {
        let text = String(fallback == null ? key : fallback);
        Object.keys(params || {}).forEach((name) => {
            text = text
                .split("{" + name + "}").join(String(params[name]))
                .split("{ " + name + " }").join(String(params[name]))
                .split("{ $" + name + " }").join(String(params[name]));
        });
        return text;
    },
    filesFormatDate(value) { return value ? String(value) : ""; },
    filesFormatBytes() { return "0 B"; },
    safeUrl(value) { return value || ""; },
    titleCase(value) { return String(value || ""); }
};

catalog.jobsRenderDetail = function (stateRoot) {
    const detail = stateRoot.querySelector("[data-jobs-detail]");
    detail.innerHTML = "";
    if (!stateRoot.state.jobs || !stateRoot.state.jobs.selectedId) {
        detail.hidden = true;
        return;
    }
    detail.hidden = false;
    const panel = makeNode("div");
    panel.className = "integrations-jobs-detail-panel";
    detail.appendChild(panel);
};

const sandbox = {
    console,
    document,
    window: { GBIntegrationsCatalog: catalog }
};
vm.createContext(sandbox);
[
    "11_jobs_state.js",
    "11h_jobs_reconcile.js",
    "11j_jobs_reconcile_actions.js",
    "11i_jobs_reconcile_view.js"
].forEach((name) => {
    vm.runInContext(readModule(name), sandbox, { filename: name });
});

const jobs = catalog;

function entry(id, status, revision, reason) {
    return {
        remote_id: id,
        name: id + ".txt",
        status: status,
        remote_version: revision || "v1",
        reason: reason || ""
    };
}

function rawJob(id, createdAt, total, report, account, counters) {
    const job = {
        job_id: id,
        provider: "gdrive",
        direction: "import",
        account_id: account || "",
        source: "folder-1",
        destination: "bucket-a/docs",
        status: "partial",
        total_items: total,
        created_at: createdAt,
        updated_at: createdAt,
        report: report
    };
    if (counters) {
        job.imported_items = counters[0];
        job.skipped_items = counters[1];
        job.failed_items = counters[2];
    }
    return job;
}

function normalized(raw) {
    return jobs.jobsEntry(raw);
}

const originalReport = [];
for (let i = 0; i < 90; i += 1) originalReport.push(entry("item-" + i, "imported"));
for (let i = 90; i < 94; i += 1) originalReport.push(entry("item-" + i, "skipped", "v1", "already there"));
for (let i = 94; i < 100; i += 1) originalReport.push(entry("item-" + i, "failed", "v1", "quota"));

const recoveryReport = [];
for (let i = 94; i < 98; i += 1) recoveryReport.push(entry("item-" + i, "imported"));
recoveryReport.push(entry("item-94", "imported")); // replayed success
for (let i = 98; i < 100; i += 1) recoveryReport.push(entry("item-" + i, "failed", "v1", "revoked"));

const original = normalized(rawJob("job-original", "2026-01-01T00:00:00Z", 100, originalReport,
    "", [90, 4, 6]));
const recovery = normalized(rawJob("job-recovery", "2026-01-02T00:00:00Z", 6, recoveryReport,
    "", [4, 0, 2]));
const fixture = [original, recovery];

const recon = jobs.jobsReconcile(fixture);
check(recon.totals.attempts === 2, "both attempts are counted");
check(recon.totals.items === 100, "original denominator stays 100");
check(recon.totals.imported === 94, "90 imported plus 4 recovered = 94 imported");
check(recon.totals.skipped === 4, "four skipped items stay skipped");
check(recon.totals.unresolved === 2, "two retry records remain unresolved");
check(recon.totals.recovered === 4, "four failures were recovered");
check(recon.totals.missing === 0, "every original item has a report row");
check(recon.totals.revisions === 100, "a replayed success does not add a row");
check(recon.rows.length === 100, "the six retry records never increase the row set");
const recoveredRow = recon.rows.find((row) => row.identity === "item-94");
check(recoveredRow.initialOutcome === "failed", "recovered row remembers the initial failure");
check(recoveredRow.lastOutcome === "imported", "recovered row carries the recovery outcome");
check(recoveredRow.attemptIds.length === 2, "both attempts are linked to the recovered item");

const failing = jobs.jobsReconcileRows(recon, "failing");
const recovered = jobs.jobsReconcileRows(recon, "recovered");
const unverified = jobs.jobsReconcileRows(recon, "unverified");
check(failing.length === 2, "the still-failing filter shows exactly two items");
check(recovered.length === 4, "the recovered filter shows exactly four items");
check(unverified.length === 94, "known imported outcomes are unverified until observed");

const failedAfterImport = jobs.jobsReconcile([original, recovery,
    normalized(rawJob("job-later", "2026-01-03T00:00:00Z", 1,
        [entry("item-0", "failed", "v1", "later failure")]))]);
check(failedAfterImport.totals.imported === 93, "a later failure removes one import");
check(failedAfterImport.totals.unresolved === 3, "a later failure is explainable as unresolved");
const laterRow = failedAfterImport.rows.find((row) => row.identity === "item-0");
check(laterRow.initialOutcome === "imported" && laterRow.lastOutcome === "failed",
    "the row keeps both the initial outcome and the later failure");

const revised = jobs.jobsReconcile([original, recovery,
    normalized(rawJob("job-revision", "2026-01-03T00:00:00Z", 1,
        [entry("item-50", "imported", "v2")]))]);
check(revised.totals.items === 100, "a revised source item keeps the denominator");
check(revised.totals.revisions === 101, "a revised source item adds one revision row");
check(revised.totals.imported === 94, "revision rows collapse to one outcome per item");
const revisionRows = revised.rows.filter((row) => row.identity === "item-50");
check(revisionRows.length === 2, "both revisions remain visible");
check(revised.rows.filter((row) => row.identity === "item-50").some((row) => row.isLatest),
    "the newest revision is the latest outcome");
check(revised.rows.find((row) => row.identity === "item-50" && !row.isLatest).remaining === "previous",
    "an earlier revision is marked as superseded, not as a retry");

const missingReport = originalReport.filter((row) => row.remote_id !== "item-90" && row.remote_id !== "item-91");
const missing = jobs.jobsReconcile([normalized(rawJob("job-missing", "2026-01-01T00:00:00Z", 100, missingReport))]);
check(missing.totals.missing === 2, "missing items are counted separately");
check(missing.totals.skipped === 2, "skips stay distinct from missing items");

const verifiedAt = {};
recon.rows.filter((row) => row.lastOutcome === "imported").forEach((row) => {
    verifiedAt[row.identity] = "2026-01-04T10:00:00Z";
});
const verified = jobs.jobsReconcile(fixture, { verification: { status: "ready", at: verifiedAt } });
check(verified.totals.verified === 94, "a fresh observation verifies 94 imports");
check(verified.totals.unverified === 0, "no imported item stays unverified after verification");
check(verified.rows.find((row) => row.identity === "item-0").verifiedAt === "2026-01-04T10:00:00Z",
    "the verification timestamp is carried on the row");
check(jobs.jobsReconcileRows(verified, "unverified").length === 0,
    "a verified reconciliation clears the unverified filter");
check(jobs.jobsOutcome("created") === "imported" && jobs.jobsOutcome("unknown") === "failed",
    "unknown statuses stay unresolved instead of counting as imports");

const unavailable = jobs.jobsReconcile(fixture, { verification: { status: "unavailable", at: {} } });
check(unavailable.totals.verified === 0 && unavailable.totals.unverified === 94,
    "a failed verification leaves every import unverified");
check(unavailable.rows.find((row) => row.identity === "item-0").verification === "unavailable",
    "the unavailable state is explicit on the row");

const bigReport = [];
for (let i = 0; i < 200; i += 1) bigReport.push(entry("big-" + i, "imported"));
for (let i = 200; i < 225; i += 1) bigReport.push(entry("big-" + i, "skipped"));
for (let i = 225; i < 250; i += 1) bigReport.push(entry("big-" + i, "failed"));
const bigRecovery = [];
for (let i = 225; i < 250; i += 1) bigRecovery.push(entry("big-" + i, "imported"));
const big = jobs.jobsReconcilePages([
    { transfers: [normalized(rawJob("big-original", "2026-02-01T00:00:00Z", 250, bigReport,
        "", [200, 25, 25]))] },
    { transfers: [normalized(rawJob("big-recovery", "2026-02-02T00:00:00Z", 25, bigRecovery,
        "", [25, 0, 0]))] }
]);
check(big.totals.items === 250, "more than 200 items aggregate without a report cap");
check(big.totals.imported === 225 && big.totals.skipped === 25 && big.totals.unresolved === 0,
    "the 250-item aggregate totals hold");
check(big.totals.missing === 0, "the counter-backed remainder is not reported as missing");

const capped = jobs.jobsReconcile([normalized(rawJob("big-capped", "2026-02-01T00:00:00Z", 250,
    bigReport, "", [200, 25, 25]))]);
check(capped.totals.items === 250 && capped.totals.imported === 200 &&
    capped.totals.skipped === 25 && capped.totals.unresolved === 25,
    "counters cover the items the 200-entry report cannot list");
check(capped.totals.missing === 0, "a capped report with matching counters reports no missing item");

const accountA = normalized(rawJob("account-a", "2026-03-01T00:00:00Z", 1,
    [entry("shared", "failed")], "account-a"));
const accountB = normalized(rawJob("account-b", "2026-03-02T00:00:00Z", 1,
    [entry("shared", "imported")], "account-b"));
check(jobs.jobsScopeKey(accountA) !== jobs.jobsScopeKey(accountB),
    "two accounts on one provider keep separate scopes");
const accountJobs = { items: [accountA, accountB], detail: accountA };
check(jobs.jobsAttempts(accountJobs, accountA).length === 1,
    "attempts never mix two accounts on the same provider");

/* ---- rendered view ---- */
root.state.jobs = jobs.jobsInit(root.state);
root.state.jobs.items = fixture;
root.state.jobs.selectedId = original.id;
root.state.jobs.detail = original;
jobs.jobsRenderDetail(root);
const section = region.children[region.children.length - 1];
const summary = section.children.find((child) =>
    child.className === "integrations-jobs-report-summary");
check(summary.textContent === "94 imported · 4 skipped · 2 unresolved",
    "the view reports 94 imported, four skipped and two unresolved");
check(summary.attrs.role === "status" && summary.attrs["aria-live"] === "polite",
    "the reconciled total is a polite live status");
check(section.children.some((child) => child.className === "integrations-jobs-report-scroll"),
    "the reconciliation renders a table region");
const table = section.children.find((child) =>
    child.className === "integrations-jobs-report-scroll").children[0];
check(table.children[0].children[0].children.every((th) => th.scope === "col"),
    "every reconciliation column header is scoped");
check(table.attrs["aria-label"] === "Reconciliation across attempts",
    "the reconciliation table has an accessible name");
check(table.children[1].children.length === 100,
    "the all-outcomes view paints one row per item and revision");
const filter = section.children.find((child) =>
    child.className === "integrations-jobs-controls").children[1].children[1];
check(filter.attrs["data-jobs-reconcile-filter"] === "",
    "the outcome filter is wired to the events module");
check(filter.children.length === 4, "failing, recovered and unverified filters are offered");

const failingRow = recon.rows.findIndex((row) => row.identity === "item-98");
jobs.jobsReconcileOpen(root, failingRow);
const reopened = region.children[region.children.length - 1];
const opened = reopened.children.find((child) => child.className === "integrations-jobs-reconcile-detail");
check(!!opened && opened.attrs.role === "region", "a row opens one inspectable item");
check(opened.attrs.id === "integrations-jobs-reconcile-detail",
    "the opened item is the target of the row button");
const openedTable = reopened.children.find((child) =>
    child.className === "integrations-jobs-report-scroll").children[0];
const openedButton = openedTable.children[1].children[failingRow].children[0].children[1];
check(openedButton.attrs["aria-expanded"] === "true" &&
    openedButton.attrs["aria-controls"] === "integrations-jobs-reconcile-detail",
    "the inspected row exposes its expanded state to assistive technology");
check(opened.children[0].children.some((def) => def.children[1].textContent === "revoked"),
    "the opened item shows the last reason");
check(opened.children[1].attrs["data-jobs-reconcile-back"] !== undefined,
    "the opened item offers a way back");
jobs.jobsReconcileBack(root);
check(!region.children[region.children.length - 1].children.some((child) =>
    child.className === "integrations-jobs-reconcile-detail"), "returning closes the item view");

jobs.jobsReconcileFilter(root, "failing");
const filtered = region.children[region.children.length - 1];
const filteredTable = filtered.children.find((child) =>
    child.className === "integrations-jobs-report-scroll").children[0];
check(filteredTable.children[1].children.length === 2, "the failing filter renders two rows");

/* ---- actions never recover or write while inspecting ---- */
let recoveryCalls = 0;
jobs.jobsControl = () => { recoveryCalls += 1; };
jobs.jobsFetch = () => { throw new Error("inspection must not call the network"); };
jobs.jobsDestinationVerifier = async () => { throw new Error("destination down"); };
(async () => {
    await jobs.jobsReconcileVerify(root);
    check(recoveryCalls === 0, "inspection never starts a recovery");
    check(root.state.jobs.reconcileVerification.status === "unavailable",
        "an unavailable verifier becomes an unverified state");
    check(jobs.jobsReconciliation(root).totals.unverified === 94,
        "the unverified total survives the failed verification");
    const verifiedView = region.children[region.children.length - 1];
    check(verifiedView.children.some((child) =>
        child.className === "integrations-jobs-report-note" &&
        child.textContent.indexOf("unavailable") !== -1),
        "a failed verification is visible as an unavailable state");
    check(jobs.jobsReconcileInstalled === true, "the existing detail renderer is extended once");

    /* ---- catalogs and wiring ---- */
    const english = read("botlib/locales/en/integrations.ftl");
    const portuguese = read("botlib/locales/pt-BR/integrations.ftl");
    LOCALES.forEach((locale) => {
        const catalogText = read("botlib/locales/" + locale + "/integrations.ftl");
        KEYS.forEach((suffix) => {
            check(catalogText.includes("integrations-jobs-reconcile-" + suffix + " = "),
                locale + " catalog has integrations-jobs-reconcile-" + suffix);
        });
    });
    check(english.includes("imported · { $skipped } skipped") &&
        portuguese.includes("não resolvidos"), "en and pt-BR carry localized long labels");
    const html = read("botui/ui/suite/integrations/integrations.html");
    check(html.indexOf("11h_jobs_reconcile.js") < html.indexOf("11j_jobs_reconcile_actions.js") &&
        html.indexOf("11j_jobs_reconcile_actions.js") < html.indexOf("11i_jobs_reconcile_view.js"),
        "the model, actions and view load in order");
    const events = readModule("11g_jobs_events.js");
    check(events.includes("jobs-reconcile-verify") && events.includes("data-jobs-reconcile-key") &&
        events.includes("data-jobs-reconcile-filter"),
        "the delegated handler covers verify, inspect and filter");
    const model = readModule("11h_jobs_reconcile.js");
    const actions = readModule("11j_jobs_reconcile_actions.js");
    check(!/fetch\s*\(|XMLHttpRequest/.test(model + actions),
        "the reconciliation code performs no network read on its own");
    check(!/jobsControl\s*\(/.test(model + actions),
        "the reconciliation code never triggers a retry");
    ["11h_jobs_reconcile.js", "11i_jobs_reconcile_view.js", "11j_jobs_reconcile_actions.js"]
        .forEach((name) => {
            check(readModule(name).split("\n").length < 450, name + " stays under 450 lines");
        });

    console.log("issue_4118_reconcile_offline: " + passed + " checks passed");
})().catch((error) => {
    console.error(error);
    process.exit(1);
});
