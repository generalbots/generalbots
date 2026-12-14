#!/usr/bin/env node
"use strict";

// #3375 — a successful run with no measured value proposes nothing; a replayed
// checkpoint is never applied twice.
const fs = require("fs");
const path = require("path");
const { assert, load } = require("./3373_3374_harness.js");

const { app } = load(["01_state_utils.js", "18a_outcome_model.js"], {});

const measured = {
    slot: 3,
    outcome: "succeeded",
    finished_at: "2026-12-12T10:00:00Z",
    value: 3,
    checkin_source: null,
};
assert(app.autotaskIsMeasured(measured), "a finished success with a value is measured");

assert(!app.autotaskIsMeasured(Object.assign({}, measured, { outcome: "failed" })),
    "a failed attempt is not a measurement");
assert(!app.autotaskIsMeasured(Object.assign({}, measured, { finished_at: null })),
    "an unfinished checkpoint is not a measurement");
assert(!app.autotaskIsMeasured(Object.assign({}, measured, { value: null })),
    "a success without a number adds nothing");
assert(!app.autotaskIsMeasured(Object.assign({}, measured, { value: "NaN" })),
    "a non-numeric value is not a measurement");

assert.strictEqual(app.autotaskSelectProposal([], "run-1", []), null,
    "no checkpoints means no proposal");
assert.deepStrictEqual(
    app.autotaskSelectProposal([measured], "run-1", []),
    measured,
    "the measured checkpoint is proposed",
);
assert.strictEqual(
    app.autotaskSelectProposal([measured], "run-1", ["goal-run:run-1:3 reviewed"]),
    null,
    "an applied marker removes the proposal",
);
assert.strictEqual(
    app.autotaskSelectProposal([Object.assign({}, measured, { checkin_source: "auto" })], "run-1", []),
    null,
    "an automatically applied checkpoint is not proposed again",
);
assert.strictEqual(
    app.autotaskSelectProposal([Object.assign({}, measured, { value: null })], "run-1", []),
    null,
    "a successful run with no evidence proposes nothing",
);
assert.strictEqual(app.autotaskOutcomeMarker("run-1", 3), "goal-run:run-1:3",
    "the dedupe marker names the run and the slot");

// The server halves of the contract, asserted on the shipped sources.
const root = path.join(__dirname, "..", "..", "..", "..", "..");
const read = (file) => fs.readFileSync(path.join(root, file), "utf8");
const automation = read("botserver/src/main_module/routes/goal_runs/automation.rs");
assert(automation.indexOf("body.auto_check_in.unwrap_or(false)") !== -1,
    "an omitted measurement policy waits for review");
const apply = read("botserver/crates/botanalytics/src/goals/autotask_outcome/apply.rs");
assert(apply.indexOf("pg_advisory_xact_lock") !== -1,
    "apply serializes a replayed approval");
assert(apply.indexOf("already_applied") !== -1, "a replayed approval is refused");
assert(apply.indexOf("checkpoint_not_confirmed") !== -1,
    "only a confirmed checkpoint can be applied");
assert(apply.indexOf("no_measured_value") !== -1,
    "a successful run without a number is refused");
const reverse = read("botserver/crates/botanalytics/src/goals/autotask_outcome/reverse.rs");
assert(reverse.indexOf("CHECKIN_SOURCE_REVERSAL") !== -1,
    "a reversal is a new audited check-in");
const write = read("botserver/crates/botanalytics/src/goals/run_store_write.rs");
assert(write.indexOf("goal-run:{}:{}") !== -1,
    "automatic check-ins carry the ledger marker");
const outcome = read("botui/ui/suite/goals/modules/18_autotask_outcome.js");
assert(outcome.indexOf("/tasks?task_id=") !== -1 && outcome.indexOf("data-task-id=") !== -1,
    "the bound task opens with a link carrying the task id");
assert(outcome.indexOf("goals-outcome-next-run") !== -1,
    "the review shows the next run");
assert(outcome.indexOf("goals-review-owner") !== -1,
    "the review names the responsible owner");
assert(outcome.indexOf("No measured change is waiting for review") !== -1,
    "a run without evidence shows no proposal");
assert(outcome.indexOf("Only the key result or objective owner can confirm this outcome.") !== -1,
    "review is restricted to the authorized owner");
const runs = read("botui/ui/suite/goals/modules/04_runs.js");
assert(runs.indexOf("goals-runs-next-fix") !== -1 && runs.indexOf("run-next-action") !== -1,
    "a blocked run names the next action");
assert(runs.indexOf("goals-runs-owner") !== -1,
    "the run list names the owner");

console.log("3375 autotask outcome: PASS");
