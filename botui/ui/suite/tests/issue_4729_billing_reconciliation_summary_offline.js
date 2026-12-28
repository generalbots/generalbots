#!/usr/bin/env node
"use strict";

/* #4729 — a fresh Billing page can load the queue and summary concurrently.
 * Runtime reconciliation tables must be initialized atomically so that the
 * summary does not fail with PostgreSQL's duplicate pg_type entry error. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../..");
const records = fs.readFileSync(
  path.join(root, "botserver/crates/botbilling/src/reconciliation/records.rs"),
  "utf8"
);

assert.match(records, /conn\.transaction\(\|conn\| \{/);
assert.match(records, /pg_advisory_xact_lock\(hashtext\(\$1\)\)/);
assert.match(records, /botbilling\.reconciliation\.schema/);
assert.match(records, /for statement in \[/);

console.log("issue 4729 Billing reconciliation summary initialization offline: PASS");
