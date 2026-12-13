#!/usr/bin/env node
"use strict";

// #3373 — a failed AutoTask history load is not an empty run history.
//
// The Runs tab must treat an unreadable 2xx body (an error object, a nested
// `runs` that is not an array, or invalid JSON) as a failed load: keep the
// last known runs, mark them stale and name the objective. Only a documented
// `{runs: []}` (or a legacy top-level array) is the empty state.
//
// Offline: the shipped Goals modules run in a Node vm with stubbed browser
// globals. Run from the repository root:
//   node botui/ui/suite/tests/issue_3373_offline.js

const path = require("path");
const assert = require("assert");
const { element, load } = require(
  path.join(__dirname, "..", "goals", "tests", "3373_3374_harness.js"),
);

function response(status, body, rejectJson) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: rejectJson
      ? () => Promise.reject(new Error("invalid json"))
      : () => Promise.resolve(body),
  });
}

function scenario(options) {
  const opt = options || {};
  const list = element("goal-runs-list");
  const state = { runsBody: opt.runsBody, rejectRunsJson: opt.rejectRunsJson, calls: 0 };
  const instance = load(["01_state_utils.js", "04_runs.js"], {
    elements: { "goal-runs-list": list },
    fetch: (url) => {
      if (url.indexOf("/api/goals/objectives") === 0) {
        return opt.objectives === undefined
          ? response(200, [{ id: "obj-a", title: "Objective A" }])
          : response(200, opt.objectives);
      }
      state.calls += 1;
      const body = typeof state.runsBody === "function"
        ? state.runsBody(state.calls)
        : state.runsBody;
      return response(200, body, state.rejectRunsJson);
    },
  });
  instance.app.state.objectives = opt.cachedObjectives === false
    ? []
    : [{ id: "obj-a", title: "Objective A" }];
  instance.app.ingestRuns = (id, runs) => {
    instance.app.state.runsByObjective = instance.app.state.runsByObjective || {};
    instance.app.state.runsByObjective[id] = runs;
  };
  instance.app.paintAutopilot = () => {};
  instance.app.renderRunAutopilot = () => "";
  instance.app.runMatchesKeyResult = () => true;
  return { app: instance.app, list, state };
}

function run(id, extra) {
  return Object.assign({
    id: id,
    status: "running",
    checkpoints: 2,
    last_value: 3,
    target_value: 10,
    progress_percent: 30,
    interval_seconds: 60,
    schedule_mode: "interval",
  }, extra || {});
}

(async () => {
  // A 2xx error object: unavailable history, never "No goal runs yet."
  let test = scenario({ runsBody: { error: "backend down" } });
  await test.app.loadGoalRuns();
  assert(test.list.innerHTML.indexOf("run-health") !== -1,
    "an error body has its own health region");
  assert(test.list.innerHTML.indexOf("Objective A") !== -1,
    "the failed objective is named");
  assert(test.list.innerHTML.indexOf("Run history is unavailable.") !== -1,
    "the failed load is announced as unavailable");
  assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
    "an error body is not the empty state");
  assert(test.list.innerHTML.indexOf("HTTP 200") === -1,
    "a successful status is not reported as the failure reason");

  // A 2xx `runs` that is not an array is equally a failed load.
  test = scenario({ runsBody: { runs: "not-an-array" } });
  await test.app.loadGoalRuns();
  assert(test.list.innerHTML.indexOf("run-health") !== -1,
    "a non-array runs field is a failed load");
  assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
    "a malformed runs field is not empty history");

  // Invalid JSON is a failed load, not empty history.
  test = scenario({ runsBody: null, rejectRunsJson: true });
  await test.app.loadGoalRuns();
  assert(test.list.innerHTML.indexOf("Run history is unavailable.") !== -1,
    "invalid JSON is unavailable");
  assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
    "invalid JSON is not empty history");

  // Only the documented empty shape reaches the empty state.
  test = scenario({ runsBody: { runs: [] } });
  await test.app.loadGoalRuns();
  assert(test.list.innerHTML.indexOf("No goal runs yet.") !== -1,
    "a real empty answer shows the empty state");
  assert(test.list.innerHTML.indexOf("run-health") === -1,
    "a real empty answer has no failure region");

  // A legacy top-level array still renders its runs.
  test = scenario({ runsBody: [run("legacy-run")] });
  await test.app.loadGoalRuns();
  assert(test.list.innerHTML.indexOf("legacy-run") !== -1,
    "a legacy top-level array is accepted");
  assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
    "a legacy array is not the empty state");

  // A failure after a successful load keeps the last known run and marks it stale.
  test = scenario({
    runsBody: (call) => (call === 1 ? { runs: [run("kept-run")] } : { error: "down" }),
  });
  await test.app.loadGoalRuns();
  assert.strictEqual(test.app.state.runsByObjective["obj-a"].length, 1,
    "the first successful load caches the run");
  await test.app.loadGoalRuns();
  assert.strictEqual(test.app.state.runsByObjective["obj-a"].length, 1,
    "the last known run survives the failed reload");
  assert(test.list.innerHTML.indexOf('data-run-stale="true"') !== -1,
    "the kept run is marked stale");
  assert(test.list.innerHTML.indexOf("Stale: the last load failed.") !== -1,
    "the stale label is visible");
  assert(test.list.innerHTML.indexOf("kept-run") !== -1,
    "the kept run is still rendered");
  assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
    "a failed reload is not the empty state");

  // A 2xx objectives error object fails the list load instead of rendering empty.
  test = scenario({
    cachedObjectives: false,
    objectives: { error: "objectives down" },
    runsBody: { runs: [] },
  });
  await test.app.loadGoalRuns();
  assert(test.list.innerHTML.indexOf("Could not load goal runs.") !== -1,
    "a malformed objectives answer is a failed load");
  assert(test.list.innerHTML.indexOf("No goal runs yet.") === -1,
    "a malformed objectives answer is not the empty state");

  console.log("issue_3373_offline: PASS");
})().catch((error) => {
  console.error("issue_3373_offline: FAIL", error);
  process.exit(1);
});
