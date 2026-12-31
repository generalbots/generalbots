#!/usr/bin/env node
"use strict";
/* #4755 — Minutes routes have a repeatable, branch-scoped SQL fixture. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../");
const fixture = fs.readFileSync(path.join(__dirname, "fixtures/issue_4755_minutes_scope.sql"), "utf8");
const routeSources = [
  "botserver/crates/botminutes/src/handlers.rs",
  "botserver/crates/botminutes/src/actions.rs",
].map((file) => fs.readFileSync(path.join(root, file), "utf8")).join("\n");

assert.match(fixture, /^BEGIN;/m);
assert.match(fixture, /ROLLBACK;\s*$/);
assert.match(fixture, /ON CONFLICT \(id\) DO NOTHING/g);
for (const table of [
  "minutes_meetings", "minutes_transcripts", "minutes_documents",
  "minutes_actions", "minutes_attendance", "minutes_signatures",
]) {
  assert.match(fixture, new RegExp(`INSERT INTO ${table}\\b`), `${table} has synthetic rows`);
  assert.match(routeSources, new RegExp(`FROM ${table}\\b`), `${table} is used by a Minutes list route`);
}
assert.match(routeSources, /WHERE branch_id = \$1/);
assert.match(routeSources, /WHERE meeting_id = \$1 AND branch_id = \$2/);
assert.match(fixture, /47550000-0000-4000-8000-0000000000a1/g);
assert.match(fixture, /47550000-0000-4000-8000-0000000000b2/g);
assert.match(fixture, /unexpected per-branch row counts/);

console.log("issue 4755 Minutes synthetic SQL scope fixture: PASS");
