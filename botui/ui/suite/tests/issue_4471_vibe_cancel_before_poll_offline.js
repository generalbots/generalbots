#!/usr/bin/env node
"use strict";

/*
 * #4471 — a wizard-created or reopened run has a run ID before its first
 * status poll. Stop must remain reachable during that hand-off, and a failed
 * cancellation must never be presented as a successful stop.
 *
 * This is an offline source-contract regression. It does not start a server,
 * browser, database, VM or cargo build.
 * Run: node botui/ui/suite/tests/issue_4471_vibe_cancel_before_poll_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const STATE = fs.readFileSync(path.join(SUITE, "vibe/run/01_state.js"), "utf8");
const WIRE = fs.readFileSync(path.join(SUITE, "vibe/run/06_wire.js"), "utf8");

function check(condition, label) {
  assert.ok(condition, label);
}

// Stop is visible while runFocus has selected an ID but polling has not filled
// state.run yet. The server remains authoritative once a terminal state lands.
check(
  /var active = !!\(runId && \(!state\.run \|\| isActiveRunState\(runState\)\)\)/.test(STATE),
  "#4471 keeps Stop reachable before the first run-status poll",
);

// Cancellation must be keyed by the selected run ID, not blocked by a missing
// hydrated run object during wizard startup/history reopen.
check(
  /if \(!runId\) \{[\s\S]*?error: "no_active_run"/.test(WIRE),
  "#4471 only rejects stop when no run ID is selected",
);
check(
  /var projectId = String\(\(state\.run && state\.run\.project_id\) \|\| selectedProject \|\| ""\)/.test(WIRE),
  "#4471 derives cancellation scope safely before hydration",
);

check(WIRE.includes("project_id: projectId || null"),
  "#4471 sends the selected project with cancellation before hydration");

// A transport response is accepted only when the API explicitly confirms it;
// success=false, HTTP errors and malformed responses use the error path.
check(
  /if \(!data \|\| data\.success !== true\) \{/.test(WIRE),
  "#4471 never treats a rejected cancellation as success",
);
check(
  /armConfirmTimeout\(info\)/.test(WIRE),
  "#4471 keeps the UI pending until final server state is observed",
);

console.log("issue 4471 offline cancellation regression: PASS");
