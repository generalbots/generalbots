#!/usr/bin/env node
"use strict";

// #3373 — failed history loads are not empty runs.
//
// Asserts the Runs tab keeps the previous answer, marks it stale and names the
// failed objective with HTTP/permission, instead of showing the empty state.
const { assert, element, load } = require("./3373_3374_harness.js");

function response(status, body) {
    return Promise.resolve({
        ok: status >= 200 && status < 300,
        status: status,
        json: () => Promise.resolve(body),
    });
}

async function scenario() {
    const list = element("goal-runs-list");
    const state = { mode: "ok", runs: { "obj-a": [], "obj-b": [] } };
    const fetch = (url) => {
        if (url.indexOf("/api/goals/objectives") === 0) {
            return response(200, [
                { id: "obj-a", title: "Objective A" },
                { id: "obj-b", title: "Objective B" },
            ]);
        }
        const id = decodeURIComponent(String(url).split("objective_id=")[1] || "");
        if (state.mode === "b503" && id === "obj-b") return response(503, { error: "down" });
        if (state.mode === "b403" && id === "obj-b") return response(403, { error: "no" });
        if (state.mode === "allDown") return response(503, { error: "down" });
        return response(200, { runs: state.runs[id] || [] });
    };
    const instance = load(["01_state_utils.js", "04_runs.js"], {
        elements: { "goal-runs-list": list },
        fetch: fetch,
    });
    const app = instance.app;
    app.state.objectives = [
        { id: "obj-a", title: "Objective A" },
        { id: "obj-b", title: "Objective B" },
    ];
    app.ingestRuns = (id, runs) => {
        app.state.runsByObjective = app.state.runsByObjective || {};
        app.state.runsByObjective[id] = runs;
    };
    app.paintAutopilot = () => {};
    app.renderRunAutopilot = () => "";
    app.runMatchesKeyResult = () => true;
    return { app, list, state };
}

function run(id, extra) {
    return Object.assign({
        id: id,
        status: "running",
        checkpoints: 3,
        last_value: 4,
        target_value: 20,
        interval_seconds: 60,
        progress_percent: 20,
        failure_count: 0,
        max_failures: 3,
        reason: null,
        schedule_mode: "interval",
    }, extra || {});
}

(async () => {
    // One objective succeeds, one answers 503: A is retained beside an explicit
    // error for B, never an empty run list.
    let test = await scenario();
    test.state.runs["obj-a"] = [run("run-a")];
    test.state.mode = "b503";
    await test.app.loadGoalRuns();
    assert.strictEqual(test.app.state.runsByObjective["obj-a"].length, 1, "A keeps its run");
    assert.strictEqual(test.app.state.runsByObjective["obj-b"], undefined,
        "B never ingests the failed answer as an empty list");
    assert(test.list.innerHTML.indexOf("run-health") !== -1, "the failure has its own region");
    assert(test.list.innerHTML.indexOf("Objective B") !== -1, "the failed objective is named");
    assert(test.list.innerHTML.indexOf("HTTP 503") !== -1, "the HTTP status is shown");
    assert(test.list.innerHTML.indexOf("No successful load yet.") !== -1,
        "a never-loaded objective says so");
    assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
        "a partial failure is not the empty state");
    assert(test.list.innerHTML.indexOf("run-a") !== -1, "A's run is still rendered");

    // A previously successful objective that now fails keeps its run and is
    // marked stale.
    test = await scenario();
    test.state.runs["obj-b"] = [run("run-b", { last_value: 7 })];
    await test.app.loadGoalRuns();
    test.state.mode = "b503";
    await test.app.loadGoalRuns();
    assert.strictEqual(test.app.state.runsByObjective["obj-b"].length, 1,
        "the last known run survives the failure");
    assert(test.list.innerHTML.indexOf('data-run-stale="true"') !== -1,
        "the kept run is marked stale");
    assert(test.list.innerHTML.indexOf("Stale: the last load failed.") !== -1,
        "the stale label is visible");
    assert(test.list.innerHTML.indexOf("Last successful load:") !== -1,
        "the last successful timestamp is named");

    // Permission denial is distinct from an unavailable service.
    test = await scenario();
    test.state.mode = "b403";
    await test.app.loadGoalRuns();
    assert(test.list.innerHTML.indexOf("permission") !== -1,
        "a 403 is explained as missing permission");
    assert(test.list.innerHTML.indexOf("HTTP 403") === -1,
        "a permission denial is not reduced to its status code");

    // Every objective failing with no previous answer is an unavailable feed,
    // not "no runs yet".
    test = await scenario();
    test.state.mode = "allDown";
    await test.app.loadGoalRuns();
    assert(test.list.innerHTML.indexOf("Run history is unavailable.") !== -1,
        "a fully failed feed says unavailable");
    assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
        "a failed feed is never the empty state");

    // Rapid filter changes: an older answer cannot overwrite a newer one.
    test = await scenario();
    test.state.runs["obj-a"] = [run("fast-a")];
    const first = test.app.loadGoalRuns();
    test.state.runs["obj-a"] = [run("fast-b")];
    const second = test.app.loadGoalRuns();
    await Promise.all([first, second]);
    assert(test.app.state.runsByObjective["obj-a"].length === 1,
        "the sequence guard leaves one answer per objective");
    // The request that started last is the one whose result is applied.
    assert(JSON.stringify(test.app.state.runsByObjective["obj-a"]).indexOf("fast-b") !== -1,
        "the newest request wins");

    // 100 objectives: the fan-out stays bounded and every objective is read.
    const many = Array.from({ length: 100 }, (_, index) => ({
        id: "obj-" + index,
        title: "Objective " + index,
    }));
    let active = 0;
    let maxActive = 0;
    const list = element("goal-runs-list");
    const hundred = load(["01_state_utils.js", "04_runs.js"], {
        elements: { "goal-runs-list": list },
        fetch: (url) => {
            if (url.indexOf("/api/goals/objectives") === 0) return response(200, many);
            active += 1;
            maxActive = Math.max(maxActive, active);
            return response(200, { runs: [] }).then((value) => {
                active -= 1;
                return value;
            });
        },
    });
    hundred.app.ingestRuns = (id, runs) => {
        hundred.app.state.runsByObjective = hundred.app.state.runsByObjective || {};
        hundred.app.state.runsByObjective[id] = runs;
    };
    hundred.app.paintAutopilot = () => {};
    hundred.app.renderRunAutopilot = () => "";
    hundred.app.runMatchesKeyResult = () => true;
    await hundred.app.loadGoalRuns();
    assert.strictEqual(Object.keys(hundred.app.state.runsByObjective || {}).length, 100,
        "all 100 objectives are read");
    assert(maxActive <= 4, "the request fan-out is bounded to 4 (saw " + maxActive + ")");

    console.log("3373 runs history: PASS");
})().catch((error) => {
    console.error("3373 runs history: FAIL", error);
    process.exit(1);
});
