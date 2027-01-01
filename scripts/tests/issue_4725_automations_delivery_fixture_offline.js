#!/usr/bin/env node
"use strict";
/*
 * #4725 — deterministic non-email Automations delivery fixture. Verifies the
 * paused local webhook schedule/run, simulated outcome, helper contract and
 * docs. Offline only: no provider, database or network.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const fixture = read("botserver/crates/botsampledata/src/fixtures/automations.rs");
for (const marker of [
  "pub const PLANNED_ROWS: usize = 14;",
  "const SCHEDULE_LOCAL_WEBHOOK: &str = \"schedule-local-webhook\";",
  "const RUN_LOCAL_WEBHOOK: &str = \"run-local-webhook\";",
  "fn non_email_delivery_outcome()",
  "\"email\": false",
  "\"sms\": false",
  "\"channels\": [\"webhook\"]",
  "\"channels_target\": \"fixture://inbox/sample-ops\"",
  "\"status\": \"sent\"",
  "\"fixture\": true",
  "\"simulated\": true",
  "\"detail\": \"Sample fixture: local webhook outcome recorded without network I/O\"",
  "Sample local webhook digest",
  "run-local-webhook",
  "span-local-deliver",
  "pub fn is_safe_non_email_delivery_schedule",
  "enabled = FALSE",
  "next_run_at",
  "ON CONFLICT (id) DO NOTHING",
]) {
  assert.ok(fixture.includes(marker), "automations fixture misses " + marker);
}
for (const forbidden of ["reqwest", "http://", "https://", "smtp", "Command::new", "Uuid::new_v4"]) {
  assert.ok(!fixture.includes(forbidden), "automations fixture must stay local/deterministic: " + forbidden);
}
assert.ok(fixture.includes("\"email\": false,\n        \"sms\": false,\n        \"channels\": [\"webhook\"]"));

const tests = read("botserver/crates/botsampledata/src/fixtures/tests.rs");
assert.ok(tests.includes("assert_eq!(AUTOMATION_PLANNED, 14);"));
assert.ok(tests.includes("automations::is_safe_non_email_delivery_schedule(&webhook)"));
const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
assert.match(inventory, /name: "automations"[\s\S]*?planned_rows: 14/);
const retryTest = read("botui/ui/suite/tests/issue_4725_automations_retry_offline.js");
assert.ok(retryTest.includes("\"PLANNED_ROWS: usize = 14\""));
assert.ok(retryTest.includes("\"schedule-local-webhook\""));

const doc = read("botbook/src/07-user-interface/apps/automations.md");
for (const marker of [
  "writes 14 rows",
  "schedule-local-webhook",
  "run-local-webhook",
  "fixture://inbox/sample-ops",
  "non-email",
  "issue_4725_automations_delivery_fixture_offline.js",
]) {
  assert.ok(doc.includes(marker), "Automations docs miss " + marker);
}
const uat = read("UAT.md");
assert.ok(uat.includes("issue_4725_automations_delivery_fixture_offline.js"));

console.log("issue 4725 Automations non-email delivery fixture: PASS");
