#!/usr/bin/env node
"use strict";

// #3227 — offline regression for the Goals autopilot markers.
//
// Loads the shipped state module in a Node vm with a DOM stub and proves the
// contract the issue asks for:
//   * every `goal_runs.status` the API emits maps to exactly one of the five
//     states, and an unknown value degrades to `manual` with a warning;
//   * a key result with no bound run is `manual` and never looks `running`;
//   * the mark carries an accessible name and visible text (the icon is never
//     the only carrier of meaning);
//   * `dispose()` clears the polling timer.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = [
    path.join(__dirname, "..", "modules", "01_state_utils.js"),
    path.join(__dirname, "..", "modules", "13_autopilot_state.js"),
    path.join(__dirname, "..", "modules", "13b_autopilot_render.js"),
    path.join(__dirname, "..", "modules", "13_autopilot.js")
];
const SOURCES = MODULES.map((file) => ({
    name: path.basename(file),
    source: fs.readFileSync(file, "utf8")
}));

const STRINGS = {
    "goals-autopilot-state-manual": "Manual",
    "goals-autopilot-state-running": "Running",
    "goals-autopilot-state-paused": "Paused",
    "goals-autopilot-state-failed": "Failed",
    "goals-autopilot-state-done": "Done",
    "goals-autopilot-a11y": "Autopilot: { $state }",
    "goals-autopilot-open-runs": "Open in the Runs tab",
    "goals-autopilot-last-run": "Last run: { $when }",
    "goals-autopilot-failure-ratio": "Failures: { $count } of { $max }",
    "goals-autopilot-failure-count": "Failures: { $count }",
    "goals-autopilot-program-none": "Metric source",
    "goals-autopilot-reason-owner": "Paused by the owner",
    "goals-autopilot-reason-failure": "Paused after repeated failures",
    "goals-autopilot-reason-archived": "Paused because the objective is archived",
    "goals-autopilot-reason-budget": "Paused at the checkpoint budget",
    "goals-autopilot-reason-stopped": "Run stopped",
    "goals-autopilot-reason-generic": "Reason: { $reason }",
    "goals-autopilot-unknown": "Unknown run status: { $status }",
    "goals-autopilot-last-output": "Last output: { $text }",
    "goals-autopilot-api-status": "API status: { $status }",
    "goals-autopilot-objective-summary": "Autopilot: { $states }",
    "goals-autopilot-label": "Autopilot",
    "goals-autopilot-legend-title": "Autopilot states",
    "goals-autopilot-legend-hint": "The state comes from the goal-run API.",
    "goals-autopilot-binding-note": "A key result without a run stays manual.",
    "goals-autopilot-filter-label": "Filtered by key result: { $title }",
    "goals-autopilot-filter-clear": "Clear filter"
};

const OBJ = "11111111-1111-4111-8111-111111111111";
const KR_MANUAL = { id: "kr-manual", title: "Manual KR", target_value: 100 };
const KR_RUNNING = { id: "kr-running", title: "Running KR", target_value: 40 };
const KR_PAUSED = { id: "kr-paused", title: "Paused KR", target_value: 55 };
const KR_FAILED = { id: "kr-failed", title: "Failed KR", target_value: 70 };
const KR_DONE = { id: "kr-done", title: "Done KR", target_value: 90 };
const KEY_RESULTS = [KR_MANUAL, KR_RUNNING, KR_PAUSED, KR_FAILED, KR_DONE];

function run(id, status, target, extra) {
    return Object.assign({
        id: id,
        status: status,
        target_value: target,
        failure_count: 0,
        max_failures: 3,
        program_ref: "tool:check_sales",
        reason: null,
        last_output: null,
        last_run_at: "2026-12-05T09:00:00Z"
    }, extra || {});
}

const RUNS = [
    run("run-manual", "stopped", 100, { reason: "stopped" }),
    run("run-running", "running", 40),
    run("run-paused", "paused", 55, { reason: "failure_limit", failure_count: 3 }),
    run("run-failed", "failed", 70, {
        reason: "program_failed", failure_count: 1, last_output: "tool exited 1"
    }),
    run("run-done", "completed", 90)
];

function makeDocument() {
    const listeners = {};
    return {
        readyState: "complete",
        activeElement: null,
        querySelector() { return null; },
        querySelectorAll() { return []; },
        getElementById() { return null; },
        addEventListener(type, handler) {
            (listeners[type] = listeners[type] || []).push(handler);
        },
        removeEventListener(type, handler) {
            listeners[type] = (listeners[type] || []).filter((entry) => entry !== handler);
        },
        dispatch(type, detail) {
            (listeners[type] || []).forEach((handler) => handler({ detail: detail || {} }));
        }
    };
}

/* One fresh module instance: the module polls on load, so each scenario owns
   its own timer table. */
function scenario() {
    const doc = makeDocument();
    const timers = { intervals: [], cleared: [], nextId: 1 };
    const warnings = [];
    const window = {
        gbT: (key, fallback, params) => {
            let text = Object.prototype.hasOwnProperty.call(STRINGS, key)
                ? STRINGS[key]
                : (fallback === undefined ? key : String(fallback));
            if (params && typeof params === "object") {
                Object.keys(params).forEach((name) => {
                    text = text.replace(
                        new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"),
                        String(params[name])
                    );
                });
            }
            return text;
        },
        setInterval: (fn, ms) => {
            const id = timers.nextId++;
            timers.intervals.push({ id: id, fn: fn, ms: ms });
            return id;
        },
        clearInterval: (id) => { timers.cleared.push(id); },
        setTimeout: (fn) => { fn(); return 0; },
        addEventListener() {},
        removeEventListener() {},
        location: { search: "" }
    };
    const sandbox = {
        window: window,
        document: doc,
        fetch: () => Promise.resolve({ ok: true, json: () => Promise.resolve({ runs: [] }) }),
        console: {
            warn: (message) => warnings.push(String(message)),
            debug: () => {},
            log: () => {},
            error: (message) => { throw new Error(String(message)); }
        },
        Promise: Promise,
        JSON: JSON,
        Date: Date,
        Object: Object,
        Array: Array,
        String: String,
        Number: Number,
        RegExp: RegExp,
        URLSearchParams: URLSearchParams,
        encodeURIComponent: encodeURIComponent
    };
    vm.createContext(sandbox);
    SOURCES.forEach((entry) => vm.runInContext(entry.source, sandbox, { filename: entry.name }));
    const app = window.__gbGoals;
    assert(app && app.autopilotState, "the module exposes autopilotState");
    assert(window.__gbGoalsAutopilot, "the module exposes its lifecycle");
    return { app: app, window: window, doc: doc, timers: timers, warnings: warnings };
}

function testEveryApiStatusMaps() {
    const { window } = scenario();
    const state = window.__gbGoalsAutopilot.state;
    const expected = {
        running: "running",
        paused: "paused",
        failed: "failed",
        completed: "done",
        // A stopped run means the automation ended: the key result returns to
        // human check-ins, which is exactly the `manual` state.
        stopped: "manual"
    };
    Object.keys(expected).forEach((api) => {
        const info = state({ status: api });
        assert.strictEqual(info.state, expected[api], api + " maps to " + expected[api]);
        assert.strictEqual(info.warning, "", api + " is a known status, no warning");
        assert.strictEqual(info.rawStatus, api, "the raw API value is kept for the tooltip");
    });
}

function testMissingAndUnknownDegradeToManual() {
    const { app, window, warnings } = scenario();
    const state = window.__gbGoalsAutopilot.state;
    assert.strictEqual(state(null).state, "manual", "no run -> manual");
    assert.strictEqual(state({}).state, "manual", "a run without a status -> manual");
    assert.strictEqual(state({ status: "" }).state, "manual", "an empty status -> manual");
    const unknown = state({ id: "run-x", status: "warming_up" });
    assert.strictEqual(unknown.state, "manual", "an unknown status never becomes running");
    assert.strictEqual(unknown.rawStatus, "warming_up");
    assert(unknown.warning.indexOf("unknown_status") === 0, "an unknown status is flagged");

    // The warning reaches the mark and the console.
    app.state.selectedObjective = { id: OBJ, key_results: [{ id: "kr-x", target_value: 10 }] };
    app.state.runsByObjective = { [OBJ]: [run("run-x", "warming_up", 10)] };
    app.bindForObjective(app.state.selectedObjective);
    const html = app.renderKrAutopilot({ id: "kr-x", target_value: 10 });
    assert(html.indexOf("Unknown run status: warming_up") !== -1,
        "the tooltip names the unknown API value");
    assert(warnings.some((line) => line.indexOf("unknown_status") !== -1),
        "the console carries a warning for the unknown status");
}

function testBindingIsProvable() {
    const { app, window } = scenario();
    const bound = window.__gbGoalsAutopilot.bindRuns(KEY_RESULTS, RUNS);
    assert.strictEqual(bound[KR_RUNNING.id].run.id, "run-running", "running KR binds by target");
    assert.strictEqual(bound[KR_DONE.id].run.id, "run-done", "done KR binds by target");
    assert.strictEqual(bound[KR_MANUAL.id].run.id, "run-manual", "stopped run binds to its KR");
    assert.strictEqual(bound[KR_PAUSED.id].run.id, "run-paused");
    assert.strictEqual(bound[KR_FAILED.id].run.id, "run-failed");

    // Two key results sharing one target: neither may claim the run.
    const twins = [{ id: "a", target_value: 100 }, { id: "b", target_value: 100 }];
    const ambiguous = window.__gbGoalsAutopilot.bindRuns(twins, [run("r", "running", 100)]);
    assert.strictEqual(Object.keys(ambiguous).length, 0,
        "an ambiguous target never claims a state");

    // An explicit binding wins over the target join.
    const explicit = window.__gbGoalsAutopilot.bindRuns(
        [KR_MANUAL, KR_RUNNING],
        [run("explicit", "running", 999, { key_result_id: KR_MANUAL.id })]
    );
    assert.strictEqual(explicit[KR_MANUAL.id].run.id, "explicit");
    assert.strictEqual(explicit[KR_MANUAL.id].strategy, "id");
    assert.strictEqual(app.runMatchesKeyResult(explicit[KR_MANUAL.id].run, KR_MANUAL.id), true);
}

function testKeyResultWithoutRunIsManualAndLabelled() {
    const { app } = scenario();
    app.state.selectedObjective = { id: OBJ, key_results: KEY_RESULTS };
    app.state.runsByObjective = { [OBJ]: RUNS };
    app.bindForObjective(app.state.selectedObjective);

    const manual = app.renderKrAutopilot(KR_MANUAL);
    assert.strictEqual(app.autopilotForKr(KR_MANUAL.id).run.status, "stopped");
    assert(manual.indexOf('data-autopilot-state="manual"') !== -1,
        "a stopped run renders manual");
    assert(manual.indexOf(">Manual<") !== -1, "the state is written out, not only drawn");

    const running = app.renderKrAutopilot(KR_RUNNING);
    assert(running.indexOf('data-autopilot-state="running"') !== -1);
    assert(running.indexOf(">Running<") !== -1, "the running state carries a text label");
    assert(running.indexOf('aria-label="Autopilot: Running') !== -1,
        "the badge has an accessible name");
    assert(running.indexOf("Open in the Runs tab") !== -1,
        "the badge advertises the Runs tab action");

    const failed = app.renderKrAutopilot(KR_FAILED);
    assert(failed.indexOf('data-autopilot-state="failed"') !== -1, "failed run renders failed");
    assert(failed.indexOf("Last output: tool exited 1") !== -1,
        "the key result tooltip carries the last run result");
    assert(failed.indexOf("Failures: 1 of 3") !== -1,
        "the key result tooltip carries the failure budget");

    // A key result with no run at all never looks running.
    const empty = app.renderKrAutopilot({ id: "kr-never-run", target_value: 1234 });
    assert(empty.indexOf('data-autopilot-state="manual"') !== -1,
        "a KR without a run never looks running");
    assert(empty.indexOf(">Running<") === -1, "no running label is invented");
}

function testRunBadgeAndObjectiveSummary() {
    const { app } = scenario();
    app.state.selectedObjective = { id: OBJ, key_results: KEY_RESULTS };
    app.state.runsByObjective = { [OBJ]: RUNS };

    const failed = app.renderRunAutopilot(RUNS[3]);
    assert(failed.indexOf('data-autopilot-state="failed"') !== -1);
    assert(failed.indexOf(">Failed<") !== -1, "the run card labels the failed state");
    assert(failed.indexOf("API status: failed") !== -1, "the tooltip keeps the raw status");
    assert(failed.indexOf("Last output: tool exited 1") !== -1,
        "the tooltip carries the last run result");

    const paused = app.renderRunAutopilot(RUNS[2]);
    assert(paused.indexOf("Paused after repeated failures") !== -1,
        "the pause reason is explained in words");

    const summary = app.renderObjectiveSummary(OBJ);
    assert(summary.indexOf('data-autopilot-summary="' + OBJ + '"') !== -1);
    assert(summary.indexOf("Autopilot") !== -1, "the summary is labelled");
    assert(summary.indexOf("Autopilot: Manual 1, Running 1, Paused 1, Failed 1, Done 1") !== -1,
        "the summary spells the counts for a screen reader");
}

function testLegendExplainsEveryState() {
    const { app, window } = scenario();
    const legend = app.renderAutopilotLegend();
    window.__gbGoals.AUTOPILOT_STATES.forEach((name) => {
        assert(legend.indexOf('data-autopilot-state="' + name + '"') !== -1,
            name + " appears in the legend");
    });
    ["Manual", "Running", "Paused", "Failed", "Done"].forEach((label) => {
        assert(legend.indexOf(">" + label + "<") !== -1, label + " is written out");
    });
    assert(legend.indexOf("A key result without a run stays manual.") !== -1,
        "the legend states the manual rule");
}

function testDisposeClearsTheTimer() {
    const { app, timers, window } = scenario();
    assert.strictEqual(timers.intervals.length, 1, "the module polls once on load");
    const id = timers.intervals[0].id;
    assert.strictEqual(app.isAutopilotPolling(), true);
    window.__gbGoalsAutopilot.dispose();
    assert.deepStrictEqual(timers.cleared, [id], "dispose clears the polling timer");
    assert.strictEqual(app.isAutopilotPolling(), false, "the module reports it stopped");
    window.__gbGoalsAutopilot.dispose();
    assert.deepStrictEqual(timers.cleared, [id], "a second dispose is a no-op");
}

function testWindowCloseStopsPolling() {
    const { app, doc, timers } = scenario();
    doc.dispatch("gb-window-close", { id: "some-other-app" });
    assert.strictEqual(app.isAutopilotPolling(), true,
        "another app closing does not stop the Goals poll");
    doc.dispatch("gb-window-close", { id: "" });
    assert.strictEqual(app.isAutopilotPolling(), false,
        "closing the Goals window stops the poll");
    assert.deepStrictEqual(timers.cleared, [timers.intervals[0].id]);
}

(function main() {
    try {
        testEveryApiStatusMaps();
        testMissingAndUnknownDegradeToManual();
        testBindingIsProvable();
        testKeyResultWithoutRunIsManualAndLabelled();
        testRunBadgeAndObjectiveSummary();
        testLegendExplainsEveryState();
        testDisposeClearsTheTimer();
        testWindowCloseStopsPolling();
        console.log("PASS: 3227 autopilot state machine");
    } catch (error) {
        console.error("FAIL:", error && error.message ? error.message : error);
        console.error(error && error.stack);
        process.exit(1);
    }
})();
