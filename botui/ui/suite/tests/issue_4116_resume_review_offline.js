#!/usr/bin/env node
"use strict";

/*
 * #4116 — Migration resume review: what resumes from each checkpoint and what
 * changed since the pause.
 *
 * Drives the shipped 07e2 module in a Node vm over a stub document. It paints
 * one row per surface with that surface's own checkpoint, accounts for exactly
 * the 100 paused rows, keeps three newly discovered rows separate, carries
 * both revisions in the confirmation and never writes while only reading.
 *
 * Run: node botui/ui/suite/tests/issue_4116_resume_review_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = path.join(ROOT, "botui/ui/suite/migration/modules");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const REVIEW_KEYS = [
    "migration-exec-review-resume",
    "migration-exec-review-checkpoint",
    "migration-exec-review-staged-retries",
    "migration-exec-review-retries-ready",
    "migration-exec-review-counts",
    "migration-exec-review-new",
    "migration-exec-review-loading",
    "migration-exec-review-ready",
    "migration-exec-review-stale",
    "migration-exec-review-unverified",
    "migration-exec-review-unavailable",
    "migration-exec-review-dry-run-stale",
];
const STALE = "The job or plan changed. Refresh the review.";

const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const readModule = (name) => fs.readFileSync(path.join(MODULES, name), "utf8");
const clone = (value) => JSON.parse(JSON.stringify(value));

function makeNode(doc, tag) {
    const node = {
        tagName: String(tag || "div").toUpperCase(),
        children: [], slots: {}, attrs: {}, className: "", textContent: "",
        hidden: false, disabled: false, focused: false,
        classList: { add() {} },
        appendChild(child) { node.children.push(child); return child; },
        replaceChildren() { node.children = []; },
        setAttribute(name, value) { node.attrs[name] = String(value); },
        getAttribute(name) {
            return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
        },
        querySelector(selector) { return node.slots[selector] || null; },
        focus() { node.focused = true; doc.activeElement = node; },
    };
    return node;
}

const doc = {
    documentElement: { lang: "en" },
    activeElement: null,
    registry: {},
    createElement(tag) { return makeNode(doc, tag); },
    querySelector(selector) { return doc.registry[selector] || null; },
    querySelectorAll() { return []; },
};

const panel = makeNode(doc, "section");
const heading = makeNode(doc, "h2");
const status = makeNode(doc, "p");
const summary = makeNode(doc, "div");
const confirmButton = makeNode(doc, "button");
const trigger = makeNode(doc, "button");
panel.hidden = true;
confirmButton.disabled = true;
panel.slots["h2"] = heading;
panel.slots["[data-resume-status]"] = status;
panel.slots["[data-resume-summary]"] = summary;
panel.slots["[data-exec-action=resume-confirm]"] = confirmButton;
doc.registry["[data-resume-review]"] = panel;
doc.registry["[data-exec-action=resume]"] = trigger;

const window = { GB_MIGRATION_PREVIEW: false };
const sandbox = vm.createContext({ window, document: doc, Intl, console });
window.GBMigration = {};
const run = (name) => {
    vm.runInContext(readModule(name), sandbox, { filename: name });
};

run("01_state.js");
const M = window.GBMigration;
let jobState = "paused";
let resumeResult = Promise.resolve({ job: { id: "job-4116" } });
const api = {
    previewCount: 0,
    bodies: [],
    preview: () => Promise.resolve(projection()),
};
M.execApi = {
    resumePreview() {
        api.previewCount += 1;
        return api.preview();
    },
};
M.execControls = {
    isBusy() { return false; },
    resume(body) {
        api.bodies.push(clone(body));
        return resumeResult;
    },
};
M.execUtil = { jobState() { return jobState; } };
run("07e2_resume_review.js");

/* 100 inventoried rows: 60 confirmed, 5 unresolved, 35 untouched. Two staged
 * retries sit inside the untouched 35 (the worker already queued them). Three
 * newly discovered source rows stay outside the paused plan. */
function projection(extra) {
    return Object.assign({
        job_id: "job-4116",
        revision: "checkpoint-rev-1",
        plan_revision: "plan-rev-1",
        can_continue: true,
        plan_changed: false,
        dry_run_stale: false,
        newly_discovered: 3,
        surfaces: [
            { surface: "files", checkpoint_at: "2026-12-15T10:00:00Z", confirmed: 40,
                unresolved: 2, untouched: 20, skipped: 0, unknown: 0, queued_retries: 0 },
            { surface: "mail", checkpoint_at: "2026-12-15T11:30:00Z", confirmed: 20,
                unresolved: 3, untouched: 15, skipped: 0, unknown: 0, queued_retries: 2 },
        ],
    }, extra || {});
}

function textOf(node) {
    return [node.textContent || ""].concat(node.children.map(textOf))
        .join(" ").replace(/\s+/g, " ").trim();
}

function catalog(locale) {
    const map = {};
    read("botlib/locales/" + locale + "/migration.ftl").split("\n").forEach((line) => {
        const match = /^([a-z0-9-]+) = (.*)$/.exec(line);
        if (match) map[match[1]] = match[2];
    });
    return map;
}

function placeholders(value) {
    return (String(value).match(/\{[^}]+\}/g) || [])
        .map((token) => token.slice(1, -1).replace(/[$\s]/g, "")).sort();
}

function reset() {
    M.resumeReview.close(false);
    M.state.jobId = "job-4116";
    M.state.source = "live";
    M.state.inventory.snapshotId = "snap-7";
    M.state.mapping.version = "map-3";
    M.state.mapping.dirty = false;
    jobState = "paused";
    panel.hidden = true;
    heading.focused = false;
    trigger.focused = false;
    trigger.disabled = false;
    confirmButton.disabled = true;
    summary.replaceChildren();
    status.textContent = "";
    api.previewCount = 0;
    api.bodies.length = 0;
    api.preview = () => Promise.resolve(projection());
    resumeResult = Promise.resolve({ job: { id: "job-4116" } });
}

async function openProjection(value) {
    api.preview = () => Promise.resolve(value);
    await M.resumeReview.open();
}

async function main() {
    // Two independent checkpoints, exact 100-row accounting, new rows separate.
    reset();
    await M.resumeReview.open();
    assert.strictEqual(panel.hidden, false, "the review panel opens");
    assert.strictEqual(heading.focused, true, "the heading receives focus");
    const rows = summary.children[0].children;
    assert.strictEqual(rows.length, 2, "one row per surface");
    const files = textOf(rows[0]);
    const mail = textOf(rows[1]);
    assert.ok(files.includes("files") && mail.includes("mail"), "rows name their surface");
    assert.ok(files.includes("Last checkpoint:") && mail.includes("Last checkpoint:"),
        "each surface shows its own checkpoint");
    assert.notStrictEqual(files, mail, "checkpoint times stay independent");
    assert.ok(files.includes("Confirmed 40") && files.includes("Unresolved 2") &&
        files.includes("Untouched 20") && files.includes("Skipped 0"), "files counts");
    assert.ok(mail.includes("Confirmed 20") && mail.includes("Unresolved 3") &&
        mail.includes("Untouched 15") && mail.includes("Queued retries: 2"), "mail counts");
    const note = textOf(summary.children[1]);
    assert.ok(note.includes("New work outside the paused plan: 3"), "new rows stay separate");
    assert.ok(!note.includes("103"), "new rows are never folded into the paused total");
    assert.strictEqual(confirmButton.disabled, false, "a verified review enables Resume");
    assert.ok(status.textContent.includes("queued retries"), "staged retries are announced");
    assert.strictEqual(api.bodies.length, 0, "opening writes nothing");

    // The confirmation carries both revisions and closes the review.
    await M.resumeReview.confirm();
    assert.deepStrictEqual(api.bodies, [{ checkpoint_revision: "checkpoint-rev-1",
        plan_revision: "plan-rev-1" }], "both revisions travel with the confirmation");
    assert.strictEqual(panel.hidden, true, "an accepted continuation closes the review");
    assert.strictEqual(summary.children.length, 0, "the closed review clears its rows");
    assert.strictEqual(trigger.focused, true, "focus returns to Review resume");

    // Leaving the preview writes nothing either.
    reset();
    await M.resumeReview.open();
    M.resumeReview.close();
    assert.strictEqual(panel.hidden, true);
    assert.strictEqual(api.previewCount, 1);
    assert.strictEqual(api.bodies.length, 0, "viewing and leaving are read-only");

    // Any scope change while the read is in flight blocks the review.
    const mutations = [
        () => { M.state.jobId = "other"; },
        () => { M.state.source = "preview"; },
        () => { M.state.inventory.snapshotId = "snap-8"; },
        () => { M.state.mapping.version = "map-4"; },
        () => { M.state.mapping.dirty = true; },
    ];
    for (const mutate of mutations) {
        reset();
        let release;
        api.preview = () => new Promise((resolve) => { release = resolve; });
        const loading = M.resumeReview.open();
        assert.strictEqual(confirmButton.disabled, true, "Resume stays disabled while reading");
        mutate();
        release(projection());
        await loading;
        assert.strictEqual(status.textContent, STALE, "a changed scope asks for a refresh");
        assert.strictEqual(confirmButton.disabled, true);
        assert.strictEqual(summary.children.length, 0, "no unverified cursor is painted");
    }

    // A changed plan is an explicit recovery path, not a continuation.
    reset();
    await openProjection(projection({ can_continue: false, plan_changed: true }));
    assert.strictEqual(status.textContent, STALE);
    assert.strictEqual(confirmButton.disabled, true);
    assert.strictEqual(api.bodies.length, 0);

    // A stale dry run shows the checkpoint rows but blocks the confirmation.
    reset();
    await openProjection(projection({ dry_run_stale: true }));
    assert.ok(status.textContent.includes("mapping or inventory has changed"),
        "the stale dry run is named");
    assert.strictEqual(confirmButton.disabled, true);
    assert.ok(textOf(summary).includes("Confirmed 40"), "counts stay readable");
    await M.resumeReview.confirm();
    assert.strictEqual(api.bodies.length, 0, "a stale dry run cannot resume");

    // Unavailable checkpoints and unknown counts never invent numbers.
    reset();
    await openProjection(projection({ can_continue: false, plan_changed: false, surfaces: [
        { surface: "mail", checkpoint_at: null, confirmed: null, unresolved: 5,
            untouched: 35, skipped: 0, unknown: 0, queued_retries: 0 },
    ] }));
    assert.strictEqual(status.textContent,
        "The paused plan could not be verified. Unknown counts are shown as dashes. " +
        "Review the mapping and inventory before continuing.");
    assert.strictEqual(confirmButton.disabled, true);
    const unknownRow = textOf(summary.children[0].children[0]);
    assert.ok(unknownRow.includes("Last checkpoint: —"), "an unavailable checkpoint is a dash");
    assert.ok(unknownRow.includes("Confirmed —"), "a missing count is a dash");

    reset();
    api.preview = () => Promise.reject(new Error("checkpoint store offline"));
    await M.resumeReview.open();
    assert.strictEqual(status.textContent,
        "The saved checkpoints could not be read. Refresh to try again.");
    assert.strictEqual(confirmButton.disabled, true);
    assert.strictEqual(summary.children.length, 0);

    // A changed scope after review re-reads instead of resuming.
    reset();
    await M.resumeReview.open();
    M.state.mapping.version = "map-9";
    await M.resumeReview.confirm();
    assert.strictEqual(api.bodies.length, 0, "a stale review never writes");
    assert.strictEqual(api.previewCount, 2, "the stale review refreshes first");
    assert.strictEqual(panel.hidden, false);
    assert.strictEqual(confirmButton.disabled, false);

    // A second operator's stale revision fails; the dialog refreshes again.
    reset();
    await M.resumeReview.open();
    resumeResult = Promise.resolve(null);
    await M.resumeReview.confirm();
    assert.deepStrictEqual(api.bodies, [{ checkpoint_revision: "checkpoint-rev-1",
        plan_revision: "plan-rev-1" }]);
    assert.strictEqual(api.previewCount, 2, "a refused revision refreshes the preview");
    assert.strictEqual(panel.hidden, false, "the operator keeps a recovery path");
    assert.strictEqual(confirmButton.disabled, false);

    // Every new message exists in all ten catalogs with the same placeholders.
    const english = catalog("en");
    REVIEW_KEYS.forEach((key) => assert.ok(english[key], "en is missing " + key));
    for (const locale of LOCALES) {
        const messages = catalog(locale);
        for (const key of REVIEW_KEYS) {
            assert.ok(messages[key], locale + " is missing " + key);
            assert.deepStrictEqual(placeholders(messages[key]), placeholders(english[key]),
                locale + " changed the placeholders of " + key);
        }
    }
    const moduleText = readModule("07e2_resume_review.js");
    REVIEW_KEYS.filter((key) => key !== "migration-exec-review-resume").forEach((key) => {
        assert.ok(moduleText.includes(key), "the module must use " + key);
    });
    const template = readModule("07g2_exec_template.js");
    assert.ok(/data-resume-review hidden/.test(template), "the panel starts hidden");
    assert.ok(/data-resume-status role="status" aria-live="polite"/.test(template),
        "the review status is announced");
    assert.ok(/id="migResumeReviewTitle"[^>]*tabindex="-1"/.test(template),
        "the review heading takes focus");
    assert.ok(template.includes('data-exec-action="resume-refresh"'), "Refresh is offered");
    assert.ok(template.includes('data-exec-action="resume-confirm"'), "Confirm is offered");
    assert.ok(template.includes("migration-exec-review-resume"), "the trigger is localized");

    // The trigger and the review actions keep a 44 px touch target.
    const css = read("botui/ui/suite/migration/migration-exec.css");
    assert.ok(/\n\[data-exec-action="resume"\],\s*\n\[data-resume-review\] \.gb-mig-btn \{\s*\n\s*min-block-size: 44px;/
        .test(css), "resume controls must stay 44 px tall");
    assert.ok(/\[data-resume-review\] \.gb-mig-cutover-list-item \{\s*\n\s*overflow-wrap: anywhere;/
        .test(css), "localized counts must wrap inside the panel");

    // Owned files stay below the suite limit.
    ["07e2_resume_review.js", "07e_exec_controls.js", "07g2_exec_template.js"].forEach((name) => {
        assert.ok(readModule(name).split("\n").length < 450, name + " exceeds 450 lines");
    });

    console.log("issue_4116_resume_review_offline: PASS");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
