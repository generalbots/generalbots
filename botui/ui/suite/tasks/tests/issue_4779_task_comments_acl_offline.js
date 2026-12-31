#!/usr/bin/env node
"use strict";

/* #4779 — task comments honor only authenticated in-scope reporters/assignees. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../..");
const access = fs.readFileSync(
  path.join(root, "botserver/src/main_module/routes/collab_routes/access.rs"), "utf8");
const comments = fs.readFileSync(
  path.join(root, "botserver/src/main_module/routes/collab_routes/comments/handlers.rs"), "utf8");
const engagement = fs.readFileSync(
  path.join(root, "botserver/src/main_module/routes/collab_routes/engagement/comments.rs"), "utf8");

const helperStart = access.indexOf("pub(crate) fn has_task_actor_access(");
const helperEnd = access.indexOf("\nfn task_actor_scope_matches(", helperStart);
assert.ok(helperStart >= 0 && helperEnd > helperStart, "task ACL helper exists");
const helper = access.slice(helperStart, helperEnd);
assert.match(helper, /resource_type != "task"/, "relationship access applies only to tasks");
assert.match(helper, /user\.user_id\.is_nil\(\)/, "anonymous identity is refused");
assert.match(helper, /tenant::org_from_request\(headers\)/, "org comes from verified request scope");
assert.match(helper, /user\.organization_id == Some\(\*id\)/, "auth user and request org must match");
assert.match(helper, /tenant::branch_from_request\(headers, conn\)/, "branch comes from verified request scope");
assert.match(helper, /JOIN user_organizations membership/, "active org membership is required");
assert.match(helper, /JOIN users u ON u\.id = \$4 AND u\.is_active IS TRUE/);
assert.match(helper, /t\.branch_id = \$2 AND b\.org_id = \$3/,
  "task must match both verified branch and org");
assert.match(access, /reporter_id == Some\(actor_id\) \|\| assignee_id == Some\(actor_id\)/,
  "only the task reporter or assignee gets relationship access");
const taskReadStart = access.indexOf("pub(crate) fn has_task_collab_access(");
const taskWriteStart = access.indexOf("pub(crate) fn has_task_comment_access(");
const taskHelpersEnd = access.indexOf("\nfn task_actor_scope_matches(", taskWriteStart);
const taskHelpers = access.slice(taskReadStart, taskHelpersEnd);
assert.ok(taskReadStart >= 0 && taskWriteStart > taskReadStart && taskHelpersEnd > taskWriteStart);
assert.doesNotMatch(taskHelpers, /user\.is_admin\(\)|user\.is_super_admin\(\)/,
  "task relationship access does not add a global admin bypass");
assert.match(taskHelpers, /Some\("viewer"\) => false/,
  "an explicit viewer grant cannot write comments");

assert.match(comments, /has_task_collab_access\([\s\S]*?params\.resource_type[\s\S]*?params\.resource_id/,
  "comment reads include the scoped task collaboration check");
assert.match(comments, /has_task_comment_access\(&mut conn, &user, &headers, &resource_type, &resource_id\)/,
  "comment writes authorize the resolved parent resource");
assert.match(engagement, /has_task_collab_access\(&mut conn, &user, &headers, ty, id\)/,
  "unread counts use the same scoped task relationship check");

console.log("issue 4779 task comments ACL: PASS");
