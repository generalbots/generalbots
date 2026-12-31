#!/usr/bin/env node
"use strict";

/* #4779 — Tasks assignees use a verified, member-scoped endpoint. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../..");
const read = relative => fs.readFileSync(path.join(root, relative), "utf8");
const handlers = read("botserver/crates/bottasks/src/task_api/handlers.rs");
const routes = read("botserver/crates/bottasks/src/lib.rs");
const ui = read("botui/ui/suite/tasks/tasks-assignees.js");

assert.match(routes, /TASKS_ASSIGNEES:\s*&str\s*=\s*"\/api\/tasks\/assignees"/);
assert.match(routes, /\.route\(TASKS_ASSIGNEES, get\(handle_list_task_assignees\)\)/);
assert.match(handlers, /pub async fn handle_list_task_assignees/);
assert.match(handlers, /tenant::org_from_request\(&headers\)/,
  "assignee route requires verified org context, including opaque sessions");
assert.match(handlers, /tenant::branch_from_request\(&headers, &mut conn\)/,
  "assignee route requires verified branch context");
assert.match(handlers, /JOIN user_organizations membership ON membership\.user_id = u\.id/);
assert.match(handlers, /membership\.org_id = \$1/);
assert.match(handlers, /b\.id = \$2 AND b\.org_id = membership\.org_id/);
assert.match(handlers, /u\.is_active IS TRUE/);
assert.match(handlers, /SELECT u\.id::text AS id, u\.username/,
  "response exposes only minimal assignee identity fields");
assert.match(handlers, /pub\(crate\) fn resolve_branch[\s\S]*?tenant::branch_from_request/,
  "ordinary Tasks handlers fall back through opaque cookie session scope");
assert.match(ui, /var USERS_URL = "\/api\/tasks\/assignees";/);
assert.doesNotMatch(ui, /\/api\/directory\/users/);

console.log("issue 4779 Tasks assignee scope and UI: PASS");
