"use strict";

/* #4532 — Timeclock workday/allocation HTTP handlers must resolve the branch
   for opaque cookie sessions, not only signed JWT claims. */

const fs = require("fs");
const path = require("path");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..");
function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }

for (const rel of [
  "botserver/crates/bottimeclock/src/workday_handlers.rs",
  "botserver/crates/bottimeclock/src/allocation_handlers.rs",
]) {
  const source = read(rel);
  assert.ok(source.includes("branch_from_claims"), rel + " keeps verified claim branch");
  assert.ok(source.includes("branch_from_request(headers, &mut conn)"),
    rel + " must fall back to session branch resolution");
  assert.ok(source.includes("org_from_request(headers)"), rel + " must verify the session organization");
  assert.ok(source.includes("crate::db::pool()"), rel + " must use the persistent branch lookup");
}

const tcUi = read("botserver/crates/botuifragments/src/ui_fragments/timeclock.rs");
assert.ok(tcUi.includes("pub(super) fn resolve_branch"), "timeclock UI branch resolver is shared");
assert.ok(tcUi.includes("branch_from_request("), "timeclock UI resolves opaque session branch");
const allocUi = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_allocation.rs");
assert.ok(allocUi.includes("use super::timeclock::resolve_branch"),
  "workday fragment and forms reuse cookie-session branch resolution");
assert.ok(!allocUi.includes("fn resolve_branch(headers: &HeaderMap) -> Uuid"),
  "workday fragment must not silently fall back to a nil branch");

console.log("issue 4532 timeclock session branch fallback: PASS");
