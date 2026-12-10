#!/usr/bin/env node
"use strict";

// #3227 — offline regression for the Goals autopilot markers.
//
// Proves the contract the issue asks for:
//   * every `goal_runs.status` the API emits maps to exactly one of the five
//     states, and an unknown value degrades to `manual` with a warning;
//   * a key result with no bound run is `manual` and never looks `running`;
//   * the mark carries a non-empty accessible name and visible text even when
//     the run has no date, program or output, and even when the catalogue
//     answers with an empty string (the production UAT bug);
//   * the legend is a reachable button with a labelled dialog (see
//     3227_autopilot_legend_test.js);
//   * `dispose()` clears the polling timer.
const harness = require("./3227_autopilot_harness.js");
const runLegendTests = require("./3227_autopilot_legend_test.js");

const {
    assert,
    OBJ,
    KEY_RESULTS,
    KR_MANUAL,
    KR_RUNNING,
    KR_FAILED,
    RUNS,
    run,
    scenario,
    bindSparseRun,
} = harness;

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
    assert.strictEqual(bound[KR_MANUAL.id].run.id, "run-manual",
        "stopped run binds to its KR");
    assert.strictEqual(bound["kr-done"].run.id, "run-done", "done KR binds by target");
    assert.strictEqual(bound["kr-paused"].run.id, "run-paused");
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

function testSparseRunStillHasAnAccessibleName() {
    const { app, kr } = bindSparseRun();
    const html = app.renderKrAutopilot(kr);
    const name = /aria-label="([^"]*)"/.exec(html);
    assert(name, "the badge carries an aria-label");
    assert(name[1].trim().length > 0, "aria-label is never empty for a sparse run");
    assert(name[1].indexOf("Autopilot: Running") !== -1, "the name spells the state");
    assert(name[1].indexOf("Open in the Runs tab") !== -1, "the action is announced");
    assert(html.indexOf(">Running<") !== -1, "the visible label is never empty");
    assert(html.indexOf('data-autopilot-state="running"') !== -1,
        "the state is still driven by the API");
}

function testEmptyCatalogueStillNamesTheBadge() {
    // The production bug: the translator answered "" and the badge rendered
    // aria-label="". The English defaults must survive an empty catalogue.
    const { app, kr } = bindSparseRun({ emptyI18n: true });
    const html = app.renderKrAutopilot(kr);
    const name = /aria-label="([^"]*)"/.exec(html);
    assert(name && name[1].trim().length > 0, "an empty catalogue never empties the name");
    assert(name[1].indexOf("Autopilot: Running") !== -1, "the English fallback names the state");
    assert(name[1].indexOf("Open in the Runs tab") !== -1, "the action keeps its fallback");
    assert(html.indexOf(">Running<") !== -1, "the visible label keeps its fallback");

    const legend = app.renderAutopilotLegend();
    assert(legend.indexOf(">Running<") !== -1, "the legend keeps its written labels");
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

function testDerivedFailureLimitState() {
    const { app, window } = scenario();
    const state = window.__gbGoalsAutopilot.state;
    // #3222 — the API keeps `status: paused` (engine semantics) and exposes a
    // derived `autopilot_state: failed` for the failure-limit pause.
    const failed = state({
        id: "run-fl",
        status: "paused",
        autopilot_state: "failed",
        reason: "failure_limit"
    });
    assert.strictEqual(failed.state, "failed", "a failure-limit pause renders failing");
    assert.strictEqual(failed.rawStatus, "paused", "the engine status is kept for the tooltip");
    assert.strictEqual(failed.warning, "", "the derived state is known, not a warning");

    // The derived field never overrides a known status with garbage.
    const unknownDerived = state({ status: "paused", autopilot_state: "warming_up" });
    assert.strictEqual(unknownDerived.state, "paused", "an unknown derived value is ignored");
}

(function main() {
    try {
        testEveryApiStatusMaps();
        testMissingAndUnknownDegradeToManual();
        testDerivedFailureLimitState();
        testBindingIsProvable();
        testKeyResultWithoutRunIsManualAndLabelled();
        testRunBadgeAndObjectiveSummary();
        testSparseRunStillHasAnAccessibleName();
        testEmptyCatalogueStillNamesTheBadge();
        runLegendTests(harness);
        testDisposeClearsTheTimer();
        testWindowCloseStopsPolling();
        console.log("PASS: 3227 autopilot state machine");
    } catch (error) {
        console.error("FAIL:", error && error.message ? error.message : error);
        console.error(error && error.stack);
        process.exit(1);
    }
})();
