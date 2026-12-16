#!/usr/bin/env node
"use strict";

/*
 * #4100 — reproducible A/B split with a no-contact holdout and its verdict.
 * Shipped modules run in a Node vm; fixtures are synthetic, no server/model.
 * Run: node botui/ui/suite/tests/issue_4100_ab_holdout_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");
const { flush, t } = require("../../../tests/lib/offline_utils.js");
const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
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

const GROUPS = ["a", "b", "holdout"];
function fixtureIds(count) {
    const ids = [];
    for (let index = 1; index <= count; index += 1) {
        ids.push("c" + String(index).padStart(4, "0"));
    }
    return ids;
}

function planInput(ids, tweak) {
    const input = {
        ids: ids,
        listId: "list-1",
        weights: { a: 45, b: 45, holdout: 10 },
        variants: {
            a: { subject: "Hello", body: "<p>Hello A</p>" },
            b: { subject: "Hello", body: "<p>Hello B</p>" },
        },
        metric: { event: "purchase", windowHours: 72 },
        excluded: 4,
    };
    Object.keys(tweak || {}).forEach(function (key) { input[key] = tweak[key]; });
    return input;
}

function memberships(plan) {
    const map = {};
    GROUPS.forEach((group) => (plan.groups[group] || []).forEach((id) => { map[id] = group; }));
    return map;
}

function bootModel() {
    const sandbox = {
        console: { log() {}, error() {}, warn() {}, info() {} },
        JSON, Math, Date, Number, isFinite, String, Object, Array,
        campaignsT: t,
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(src("js/campaigns/10_experiment.js"), sandbox, { filename: "10_experiment.js" });
    return sandbox.CampStudio.experiment;
}

function bootUi() {
    const document = mini.createDocument();
    const form = document.createElement("form");
    form.setAttribute("id", "campaign-form");
    document.body.appendChild(form);
    const editorArea = document.createElement("div");
    editorArea.className = "studio-editor-area";
    form.appendChild(editorArea);
    const actions = document.createElement("div");
    actions.className = "xrm-form-actions";
    form.appendChild(actions);
    const subject = document.createElement("input");
    subject.setAttribute("id", "campaign-subject");
    subject.value = "Hello A";
    document.body.appendChild(subject);

    let editorHtml = "<p>Hello A</p>";
    let memberPayload = { members: [], unique_count: 0 };
    const listeners = {};
    const sandbox = {
        document,
        console: { log() {}, error() {}, warn() {}, info() {} },
        JSON, Math, Date, Number, isFinite, String, Object, Array, Intl,
        setTimeout() { return 0; }, clearTimeout() {}, setInterval() { return 0; }, clearInterval() {},
        gbT: t,
        fetchCalls: [],
    };
    sandbox.window = sandbox;
    sandbox.fetch = function (url) {
        sandbox.fetchCalls.push(url);
        return Promise.resolve({
            ok: true,
            status: 200,
            json: function () { return Promise.resolve(memberPayload); },
        });
    };
    sandbox.CampStudio = {
        events: {
            on: function (name, cb) { (listeners[name] = listeners[name] || []).push(cb); },
            emit: function (name, data) { (listeners[name] || []).forEach(function (cb) { cb(data); }); },
        },
        audience: { selected: "", preview: null },
        editor: { getContent: function () { return editorHtml; } },
        state: { content: editorHtml },
        authHeaders: function () { return { Authorization: "Bearer test" }; },
    };
    vm.createContext(sandbox);
    vm.runInContext(src("js/campaigns/10_experiment.js"), sandbox, { filename: "10_experiment.js" });
    vm.runInContext(src("js/campaigns/11_experiment_ui.js"), sandbox, { filename: "11_experiment_ui.js" });
    vm.runInContext(src("js/campaigns/12_experiment_panel.js"), sandbox, { filename: "12_experiment_panel.js" });

    return {
        ui: sandbox.CampStudio.experimentUi,
        sandbox,
        document,
        setMembers(payload) { memberPayload = payload; },
        setEditor(html) { editorHtml = html; sandbox.CampStudio.state.content = html; },
    };
}

function memberFixture() {
    const members = fixtureIds(1000).map(function (id) {
        return { id, name: id, email: id + "@example.com", subscribed: true };
    });
    members.push({ id: "c0001", subscribed: true }, { id: "c0002", subscribed: true });
    members.push({ id: "x0001", subscribed: false }, { id: "x0002", subscribed: false });
    members.push({ id: "x0001", subscribed: false }, { id: "c0002", subscribed: false });
    return { members, unique_count: members.length };
}

function enableUi(harness, tweak) {
    const document = harness.document;
    const enabled = document.getElementById("campaign-experiment-enabled");
    enabled.checked = true;
    const values = tweak || {
        "campaign-experiment-weight-a": "45",
        "campaign-experiment-weight-b": "45",
        "campaign-experiment-weight-holdout": "10",
        "campaign-experiment-body-b": "<p>Hello B</p>",
        "campaign-experiment-metric": "purchase",
        "campaign-experiment-window": "72",
    };
    Object.keys(values).forEach(function (id) {
        document.getElementById(id).value = values[id];
    });
    harness.sandbox.CampStudio.audience.selected = "list-1";
    harness.ui.refresh();
    return flush(60);
}

const experiment = bootModel();
async function testSplitIsExactly450450100() {
    const plan = experiment.buildPlan(planInput(fixtureIds(1000)));
    assert.strictEqual(plan.counts.a, 450, "fixture: A is not 450");
    assert.strictEqual(plan.counts.b, 450, "fixture: B is not 450");
    assert.strictEqual(plan.counts.holdout, 100, "fixture: holdout is not 100");
    assert.strictEqual(plan.eligible, 1000, "fixture: eligible count changed");
    assert.strictEqual(plan.remainder_rule, "largest-remainder", "fixture: remainder rule not documented");
    const map = memberships(plan);
    assert.strictEqual(Object.keys(map).length, 1000, "fixture: groups are not disjoint or lose contacts");
    assert(/^v[0-9a-f]{8}$/.test(plan.version), "fixture: plan version is not a stable hash: " + plan.version);
}
async function testDuplicatesAndReorderingNeverMoveContacts() {
    const ids = fixtureIds(1000);
    const baseline = experiment.buildPlan(planInput(ids));
    const noisy = ids.slice().reverse();
    noisy.push(ids[0], ids[250], ids[999], "", null, ids[10]);
    const again = experiment.buildPlan(planInput(noisy));
    assert.strictEqual(again.version, baseline.version, "noise: version changed with the source order");
    assert.strictEqual(again.eligible, 1000, "noise: duplicates were counted");
    assert.deepStrictEqual(memberships(again), memberships(baseline), "noise: membership moved after shuffle/duplicates");
    assert.strictEqual(again.roster_hash, baseline.roster_hash, "noise: roster hash is not order independent");
}
async function testVariantChangeInvalidatesThePlan() {
    const ids = fixtureIds(1000);
    const first = experiment.buildPlan(planInput(ids));
    const changed = planInput(ids);
    changed.variants.b.body = "<p>Hello B, edited</p>";
    const second = experiment.buildPlan(changed);
    assert.notStrictEqual(second.version, first.version, "version: a variant edit did not change the version");
    const diff = experiment.diffPlans(first, second);
    assert(diff.moved > 0 || second.roster_hash !== first.roster_hash, "version: a new version did not re-allocate");
    assert.strictEqual(second.eligible, first.eligible, "version: eligible count changed on a variant edit");
}
async function testRemovalReRunsAllocationAndReportsChurn() {
    const ids = fixtureIds(1000);
    const before = experiment.buildPlan(planInput(ids));
    const after = experiment.buildPlan(planInput(ids.filter(function (id) { return id !== "c0500"; })));
    assert.strictEqual(after.eligible, 999, "removal: eligible count did not decrease");
    assert.strictEqual(after.excluded, before.excluded, "removal: exclusions were recomputed unexpectedly");
    const total = after.counts.a + after.counts.b + after.counts.holdout;
    assert.strictEqual(total, 999, "removal: groups no longer cover the set");
    const diff = experiment.diffPlans(before, after);
    assert.strictEqual(diff.removed, 1, "removal: diff did not report the removed contact");
    assert(diff.moved >= 0, "removal: diff churn is negative");
    assert(diff.counts.holdout.after === 99 || diff.counts.holdout.after === 100, "removal: holdout quota wrong");
}
async function testWeightsAndExclusionRecheck() {
    assert.strictEqual(experiment.validateWeights({ a: 45, b: 45, holdout: 10 }).ok, true, "weights: 45/45/10 rejected");
    assert.strictEqual(experiment.validateWeights({ a: 45, b: 45, holdout: 9 }).ok, false, "weights: 99 accepted");
    assert.strictEqual(experiment.validateWeights({ a: 0, b: 90, holdout: 10 }).ok, false, "weights: an empty group accepted");
    assert.strictEqual(experiment.quotas(1000, { a: 45, b: 45, holdout: 10 }).a, 450, "quotas: fixture A is not 450");
    assert.strictEqual(experiment.quotas(3, { a: 45, b: 45, holdout: 10 }).a, 2, "quotas: largest-remainder tie lost");
    assert.strictEqual(experiment.quotas(0, { a: 45, b: 45, holdout: 10 }).holdout, 0, "quotas: empty split is not zero");
    assert.strictEqual(experiment.recheckEligible(1000, 1000).ok, true, "recheck: equal denominators flagged");
    assert.strictEqual(experiment.recheckEligible(1000, 998).code, "drift", "recheck: drift not detected");
    assert.strictEqual(experiment.recheckEligible(1000, null).code, "unchecked", "recheck: missing preview not tolerated");
}
async function testComparisonNeverWinsOnAnIncompleteWindow() {
    const plan = experiment.buildPlan(planInput(fixtureIds(1000)));
    const outcomes = {
        observed_hours: 24,
        groups: {
            a: { sent: 450, conversions: 45, opens: 120 },
            b: { sent: 450, conversions: 90, opens: 200 },
            holdout: { conversions: 5 },
        },
    };
    const result = experiment.compare(plan, outcomes);
    assert.strictEqual(result.code, "window-incomplete", "window: incomplete window picked a verdict");
    assert.strictEqual(result.window.complete, false, "window: completeness flag wrong");
    assert(/No winner yet/.test(result.message), "window: message declares a winner");
    assert.strictEqual(result.lift.code, "unavailable", "window: lift computed before the window closed");
}
async function testComparisonNeverWinsOnLowSamples() {
    const plan = experiment.buildPlan(planInput(fixtureIds(160)));
    assert.strictEqual(plan.counts.a, 72, "sample: fixture A is not 72");
    const result = experiment.compare(plan, {
        observed_hours: 96,
        groups: {
            a: { sent: 72, conversions: 5 },
            b: { sent: 72, conversions: 30 },
            holdout: { conversions: 1 },
        },
    });
    assert.strictEqual(result.code, "insufficient-sample", "sample: low sample declared a winner");
    assert.strictEqual(result.deficits.a, 28, "sample: deficit for A is wrong");
    assert(/Insufficient sample size/.test(result.message), "sample: message is wrong");
    assert.strictEqual(experiment.compare(plan, null).code, "no-outcomes", "empty: missing outcomes not reported");
    assert.strictEqual(experiment.compare(plan, null).present, false, "empty: comparison claimed to be present");
}
async function testComparisonReportsLiftAndHoldoutIsUndefinedForOpens() {
    const plan = experiment.buildPlan(planInput(fixtureIds(1000)));
    const result = experiment.compare(plan, {
        observed_hours: 96,
        groups: {
            a: { sent: 450, conversions: 45, opens: 120 },
            b: { sent: 450, conversions: 68, opens: 150 },
            holdout: { conversions: 3 },
        },
    });
    assert.strictEqual(result.code, "b-wins", "verdict: significant B was not reported: " + result.code);
    assert.strictEqual(result.lift.code, "incremental-lift", "verdict: holdout lift was not confirmed");
    assert(result.arm.low > 0, "verdict: decisive interval is not above zero");
    const holdout = result.rows[2];
    assert.strictEqual(holdout.opens, null, "holdout: opens must stay undefined without a send");
    assert.strictEqual(holdout.opens_measurable, false, "holdout: opens were treated as comparable");
    assert.strictEqual(result.rows[1].opens, 150, "treatment: opens were dropped");
    assert.strictEqual(result.rows[0].assigned, 450, "denominator: assigned contacts not reported");
    const noLift = experiment.compare(plan, {
        observed_hours: 96,
        groups: {
            a: { conversions: 45 }, b: { conversions: 90 }, holdout: { conversions: 90 },
        },
    });
    assert.strictEqual(noLift.code, "no-incremental-lift", "verdict: a variant won without incremental lift");
}
async function testComparisonReportsNoDifference() {
    const plan = experiment.buildPlan(planInput(fixtureIds(1000)));
    const result = experiment.compare(plan, {
        observed_hours: 72,
        groups: {
            a: { sent: 450, conversions: 45 },
            b: { sent: 450, conversions: 46 },
            holdout: { conversions: 3 },
        },
    });
    assert.strictEqual(result.window.complete, true, "boundary: an exact window was not complete");
    assert.strictEqual(result.code, "no-difference", "verdict: noise was declared a winner");
    assert.strictEqual(result.lift.code, "incremental-lift", "verdict: lift over a matching treatment was not confirmed");
}
async function testPanelRendersAccessibleSplit() {
    const harness = bootUi();
    harness.ui.mount();
    const panel = harness.document.getElementById("campaign-experiment");
    assert(panel, "panel: not mounted in the campaign form");
    assert.strictEqual(panel.getAttribute("aria-labelledby"), "campaign-experiment-title", "panel: no accessible name");
    assert(harness.document.getElementById("campaign-experiment-fields").disabled, "panel: fields editable while off");
    harness.setMembers(memberFixture());
    await enableUi(harness);
    const rows = harness.document.getElementById("campaign-experiment-groups").querySelectorAll("tr");
    assert.strictEqual(rows.length, 3, "panel: split table does not have three groups");
    assert(/450/.test(rows[0].textContent), "panel: group A count is not 450: " + rows[0].textContent);
    assert(/450/.test(rows[1].textContent), "panel: group B count is not 450");
    assert(/100/.test(rows[2].textContent), "panel: holdout count is not 100");
    assert(/1000 eligible contacts/.test(harness.document.getElementById("campaign-experiment-status").textContent),
        "panel: ready status does not report the denominator");
    assert.strictEqual(harness.ui.plan.excluded, 2, "panel: duplicate memberships changed the excluded count");
    assert(/Plan v[0-9a-f]{8}/.test(harness.document.getElementById("campaign-experiment-version").textContent),
        "panel: version is not shown");
    assert.strictEqual(harness.document.getElementById("campaign-experiment-fields").disabled, false,
        "panel: fields stayed disabled after enabling");
    const captions = harness.document.querySelectorAll("caption");
    assert(captions.length >= 2, "panel: tables lost their captions");
    assert(panel.querySelectorAll('th[scope="col"]').length >= 7, "panel: column headers lost scope=col");
}
async function testPanelInvalidatesAndBlocksOnVariantChange() {
    const harness = bootUi();
    harness.ui.mount();
    harness.setMembers(memberFixture());
    await enableUi(harness);
    const saved = harness.ui.collect();
    assert.strictEqual(saved.enabled, true, "save: experiment not collected");
    assert.strictEqual(saved.allocation.counts.a, 450, "save: allocation counts missing");
    assert.strictEqual(saved.reviewed_version, saved.version, "save: reviewed version not recorded");
    harness.ui.reviewedVersion = saved.version;
    harness.ui.reviewedRoster = saved.roster_hash;
    assert.strictEqual(harness.ui.blocksPublish(), false, "publish: a current reviewed plan was blocked");

    const metric = harness.document.getElementById("campaign-experiment-metric");
    metric.value = "signup";
    metric.dispatchEvent({ type: "change" });
    assert.strictEqual(harness.ui.planState, "stale", "stale: a metric edit did not invalidate the preview");
    const check = harness.ui.validate();
    assert.strictEqual(check.ok, false, "stale: an invalidated plan validated");
    assert(/Refresh the preview/.test(check.problems.join(" ")), "stale: no refresh guidance: " + check.problems.join(" "));
    assert.strictEqual(harness.ui.blocksPublish(), true, "publish: a stale plan was allowed to publish");
    harness.ui.refresh();
    await flush(60);
    assert.strictEqual(harness.ui.validate().ok, true, "revision: a refreshed preview was not reviewable");
    harness.ui.reviewedRoster = "ffffffff";
    assert.strictEqual(harness.ui.blocksPublish(), true, "roster: a moved eligible set was allowed to publish");
}
async function testPanelRendersSyntheticOutcomes() {
    const harness = bootUi();
    harness.ui.mount();
    harness.setMembers(memberFixture());
    await enableUi(harness);
    harness.ui.setOutcomes({
        observed_hours: 96,
        groups: {
            a: { sent: 450, conversions: 45, opens: 120 },
            b: { sent: 450, conversions: 68, opens: 150 },
            holdout: { conversions: 3 },
        },
    });
    const rows = harness.document.getElementById("campaign-experiment-outcomes").querySelectorAll("tr");
    assert.strictEqual(rows.length, 3, "outcomes: table does not have three groups");
    assert(/68/.test(rows[1].textContent), "outcomes: B conversions missing");
    assert(/15\.1%/.test(rows[1].textContent), "outcomes: B rate is wrong: " + rows[1].textContent);
    assert(rows[2].querySelector("span[title]"), "outcomes: holdout opens are not marked unmeasurable");
    assert(/Variant B is ahead/.test(harness.document.getElementById("campaign-experiment-verdict").textContent),
        "outcomes: decisive verdict is not shown");
}
async function testEveryCatalogHasEveryKey() {
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const keys = [
        "title", "hint", "enable", "allocation", "weight-a", "weight-b", "weight-holdout",
        "variant-b-subject", "variant-b-body", "metric", "window", "refresh", "version",
        "metric-definition", "status-off", "status-idle", "status-loading", "status-weights",
        "status-variant", "status-refresh", "status-stale", "status-drift",
        "status-denied", "status-unavailable", "status-ready", "group-a", "group-b", "group-holdout",
        "table-caption", "col-group", "col-assigned", "col-share", "col-sent", "col-conversions",
        "col-rate", "col-interval", "col-opens", "outcomes-title", "outcomes-empty",
        "outcomes-caption", "not-measurable", "verdict-no-outcomes", "verdict-window",
        "verdict-insufficient", "verdict-b-wins", "verdict-a-wins", "verdict-no-difference",
        "verdict-lift", "verdict-no-lift", "verdict-no-incremental", "stale", "roster-drift", "blocked-publish",
    ].map(function (key) { return "campaigns-experiment-" + key; });    const loaded = {};
    locales.forEach(function (locale) {
        const dir = path.join(ROOT, "botlib", "locales", locale);
        const file = path.join(dir, "campaigns-experiment.ftl");
        assert(fs.existsSync(file), "locales: " + locale + " has no experiment catalog");
        const text = fs.readFileSync(file, "utf8");
        const entries = {};
        text.split(/\r?\n/).forEach(function (line) {
            if (!line.trim() || line.trim().startsWith("#")) return;
            const match = /^([a-zA-Z0-9_.-]+)\s*=\s*(.+)$/.exec(line);
            if (!match) return;
            assert(!entries[match[1]], "locales: " + locale + " defines " + match[1] + " twice");
            entries[match[1]] = match[2].trim();
        });
        keys.forEach(function (key) {
            assert(entries[key] && entries[key].length > 0, "locales: " + locale + " is missing " + key);
        });
        fs.readdirSync(dir).filter(function (name) { return name.endsWith(".ftl"); }).forEach(function (name) {
            if (name === "campaigns-experiment.ftl") return;
            const other = fs.readFileSync(path.join(dir, name), "utf8");
            keys.forEach(function (key) {
                assert(!new RegExp("^" + key + "\\s*=", "m").test(other), "locales: " + key + " is duplicated in " + locale + "/" + name);
            });
        });
        loaded[locale] = entries;
    });
    assert.strictEqual(Object.keys(loaded).length, 10, "locales: expected ten catalogs");
    assert.notStrictEqual(loaded["pt-BR"]["campaigns-experiment-title"], loaded.en["campaigns-experiment-title"],
        "locales: pt-BR title is not translated");
    assert(loaded["pt-BR"]["campaigns-experiment-status-ready"].length > 80, "locales: pt-BR long label is truncated");
}
async function testCssRespectsDesignSystem() {
    const css = src("campaigns/campaigns-experiment.css");
    const body = css.replace(/\/\*[\s\S]*?\*\//g, "");
    assert(/min-height:\s*44px/.test(body), "css: touch targets are below 44px");
    assert(/max-width:\s*100%/.test(body), "css: tables are not bounded to the viewport");
    assert(!/maximum-width/.test(body), "css: invalid property maximum-width");
    assert(!/#[0-9a-fA-F]{3,8}\b/.test(body), "css: hardcoded colour token found");
    assert(/@media\s*\(max-width:\s*600px\)/.test(body), "css: no narrow layout rule");
    assert(/var\(--id-focus\)/.test(body), "css: focus ring is not the design-system token");
}
async function testModulesStayWithinTheFileBudget() {
    ["js/campaigns/10_experiment.js", "js/campaigns/11_experiment_ui.js"].forEach(function (relative) {
        const lines = src(relative).split(/\r?\n/).length;
        assert(lines < 450, "size: " + relative + " has " + lines + " lines");
    });
}

(async function run() {
    await test("fixture splits 1,000 contacts into 450/450/100", testSplitIsExactly450450100);
    await test("duplicates and source reordering never move membership", testDuplicatesAndReorderingNeverMoveContacts);
    await test("a variant change invalidates the version and re-allocates", testVariantChangeInvalidatesThePlan);
    await test("removing one contact re-runs allocation and reports churn", testRemovalReRunsAllocationAndReportsChurn);
    await test("weights and the exclusion denominator are rechecked", testWeightsAndExclusionRecheck);
    await test("an incomplete window never declares a winner", testComparisonNeverWinsOnAnIncompleteWindow);
    await test("a low sample never declares a winner", testComparisonNeverWinsOnLowSamples);
    await test("complete outcomes report lift and leave holdout opens undefined", testComparisonReportsLiftAndHoldoutIsUndefinedForOpens);
    await test("noise is reported as no difference", testComparisonReportsNoDifference);
    await test("the panel renders the accessible split table", testPanelRendersAccessibleSplit);
    await test("a variant edit invalidates and blocks publishing", testPanelInvalidatesAndBlocksOnVariantChange);
    await test("the panel renders synthetic outcomes without a model", testPanelRendersSyntheticOutcomes);
    await test("all ten catalogs carry every experiment key", testEveryCatalogHasEveryKey);
    await test("the panel CSS follows the design system", testCssRespectsDesignSystem);
    await test("modules stay under the file budget", testModulesStayWithinTheFileBudget);
    console.log("");
    console.log("issue_4100: " + results.pass + " passed, " + results.fail + " failed");
    process.exit(results.fail ? 1 : 0);
})();
