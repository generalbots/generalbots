#!/usr/bin/env node
"use strict";

/* #4779 — creation persists only the verified, in-scope reporter. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../..");
const read = relative => fs.readFileSync(path.join(root, relative), "utf8");
const handlers = read("botserver/crates/bottasks/src/task_api/handlers.rs");
const engine = read("botserver/crates/bottasks/src/task_api/engine.rs");
const types = read("botserver/crates/bottasks/src/types.rs");

const requestStart = types.indexOf("pub struct CreateTaskRequest {");
const requestEnd = types.indexOf("\n}", requestStart);
assert.ok(requestStart >= 0 && requestEnd > requestStart, "create request type exists");
assert.doesNotMatch(types.slice(requestStart, requestEnd), /reporter_id/,
  "clients cannot supply a task reporter");

const scopeStart = handlers.indexOf("fn verified_creator_scope(");
const scopeEnd = handlers.indexOf("\nfn deadline_error(", scopeStart);
assert.ok(scopeStart >= 0 && scopeEnd > scopeStart, "verified creator scope helper exists");
const scope = handlers.slice(scopeStart, scopeEnd);
assert.match(scope, /tenant::org_from_request\(headers\)/);
assert.match(scope, /tenant::user_id_from_request\(headers\)/);
assert.match(scope, /tenant::branch_from_request\(headers, &mut conn\)/);
assert.match(scope, /JOIN user_organizations membership/);
assert.match(scope, /u\.is_active IS TRUE AND b\.is_active IS TRUE/);
assert.match(scope, /membership\.org_id = \$1 AND u\.id = \$3/);
assert.match(handlers, /engine\.create_task\(\s*branch_id,\s*reporter_id,/,
  "the handler passes the resolved reporter into task creation");
assert.match(engine, /reporter_id: Some\(task_reporter_id\)/,
  "the insert row persists the reporter id");
assert.match(engine, /fn a_new_task_persists_its_reporter_and_assignee\(\)/,
  "the Rust unit test covers reporter persistence with assignment");

console.log("issue 4779 task reporter create scope: PASS");
