"use strict";

/* #4532 — Timeclock workday/allocation HTTP handlers must resolve the branch
   for opaque cookie sessions through the shared verified branch resolver, not
   only signed JWT claims or a nil fallback. */

const fs = require("fs");
const path = require("path");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..");
function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }

const handlers = read("botserver/crates/bottimeclock/src/handlers.rs");
assert.ok(handlers.includes("branch_from_claims"), "shared resolver keeps verified claim branch");
assert.ok(handlers.includes("org_from_request"), "shared resolver verifies the session organization");
assert.ok(handlers.includes("db::pool()"), "shared resolver uses the persistent branch lookup");
assert.ok(handlers.includes("SELECT id FROM branches WHERE org_id = $1 AND is_active LIMIT 2"),
  "shared resolver only accepts one active branch for an opaque session");
assert.ok(handlers.includes("if let [branch] = rows.as_slice()"),
  "multiple active branches are never guessed");
assert.ok(!/unwrap_or\(.*SAMPLE|\.first\(\).*branch/i.test(handlers),
  "shared resolver never picks the first branch or a sample branch");

const workday = read("botserver/crates/bottimeclock/src/workday_handlers.rs");
assert.ok(workday.includes("crate::handlers::resolve_branch(headers)"),
  "workday handlers use the shared verified branch resolver");
const allocation = read("botserver/crates/bottimeclock/src/allocation_handlers.rs");
assert.ok(allocation.includes("crate::handlers::resolve_branch"),
  "allocation handlers use the shared verified branch resolver");
assert.ok(allocation.includes("authenticated_branch(&headers)?"),
  "allocation handlers reject a missing branch");

const tcUi = read("botserver/crates/botuifragments/src/ui_fragments/timeclock.rs");
assert.ok(tcUi.includes("bottimeclock::handlers::resolve_branch"),
  "timeclock UI fragment resolves the opaque session branch through the shared resolver");
const allocUi = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_allocation.rs");
assert.ok(allocUi.includes("bottimeclock::handlers::resolve_branch"),
  "workday fragment and forms reuse the shared cookie-session branch resolver");
assert.ok(!allocUi.includes("fn resolve_branch(headers: &HeaderMap) -> Uuid"),
  "workday fragment must not silently fall back to a nil branch");

console.log("issue 4532 timeclock session branch fallback: PASS");
