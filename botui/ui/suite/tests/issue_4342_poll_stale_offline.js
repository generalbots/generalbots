"use strict";
/* #4342 — a failed /api/vibe/run response must mark the active card stale
 * instead of returning early while keeping the previous count as fresh.
 * Run: node botui/ui/suite/tests/issue_4342_poll_stale_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const poll = fs.readFileSync(path.resolve(__dirname, "../vibe/run/03_polling.js"), "utf8");
assert(/function markPollStale\(requestedRunId, requestedRevision, requestedProject, sequence\)/.test(poll),
  "polling has a guarded stale marker");
assert(/function pollResponseFailed\(data\) \{[\s\S]*?data\.success === false[\s\S]*?data\.network_error === true[\s\S]*?!data\.run_id/.test(poll),
  "shared detector treats api() error/network responses as failed");
assert(/if \(pollResponseFailed\(data\)\) \{[\s\S]*?markPollStale\(requestedRunId, requestedRevision, requestedProject, sequence\)/.test(poll),
  "api() error/network response marks the run stale");
assert(/if \(String\(data\.run_id\) !== requestedRunId\) \{[\s\S]*?markPollStale\(/.test(poll),
  "mismatched run response marks the run stale");
assert(/\.catch\(function \(\) \{[\s\S]*?markPollStale\(/.test(poll),
  "rejected poll marks the run stale");
assert(/state\.pollStale = false;\s*state\.pollStaleFor = "";/.test(poll),
  "a later valid poll clears stale state");
console.log("issue 4342 poll stale offline regression: PASS");
