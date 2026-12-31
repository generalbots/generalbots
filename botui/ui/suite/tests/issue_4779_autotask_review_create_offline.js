#!/usr/bin/env node
"use strict";

/* #4779 — manual review creation is persisted atomically and never executed. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const root = path.resolve(__dirname, "../../../../");
const read = (file) => fs.readFileSync(path.join(root, file), "utf8");

const html = read("botui/ui/suite/tasks/tasks.html");
const ui = read("botui/ui/suite/tasks/tasks-autotask-api.js");
const api = read("botserver/crates/botautotask/src/api.rs");
const handler = read("botserver/crates/botautotask/src/handlers/into_json.rs");

assert.match(html, /hx-post="\/api\/ui\/autotask\/create"/, "existing Create & Run action stays available");
assert.match(html, /onclick="createAutoTaskForReview\(\)"/, "review-only action is separate");
assert.match(ui, /\/api\/autotask\/tasks\/review/, "review action calls persisted endpoint");
assert.match(ui, /status !== "waiting_approval"/, "UI only reports success for review-pending state");
assert.match(api, /"\/api\/autotask\/tasks\/review", post\(crate::handlers::create_review_task\)/,
  "review endpoint is routed separately from create-and-execute");
assert.match(handler, /AuthenticatedUser[\s\S]*Query\(query\): Query<crate::api::ListTasksQuery>/,
  "handler requires authenticated identity and scoped bot query");
assert.match(handler, /let binding = scope\(&mut conn, &user, &headers, &query\)/,
  "creation uses authenticated organization/branch/bot scope");
assert.match(handler, /conn\.transaction[\s\S]*INSERT INTO auto_tasks[\s\S]*waiting_approval[\s\S]*INSERT INTO task_approvals/,
  "task and pending approval are created atomically");
assert.doesNotMatch(handler, /create_review_task[\s\S]{0,2400}(?:workspace::|persist_script|create_and_execute|execute_plan)/,
  "review-only handler does not persist a script, call a workspace or execute a plan");

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/ui-productivity.ftl`);
  for (const key of ["tasks-create-review", "tasks-create-review-help", "tasks-create-review-empty",
    "tasks-create-review-saving", "tasks-create-review-success", "tasks-create-review-denied",
    "tasks-create-review-failed"]) {
    assert.match(catalog, new RegExp(`^${key}\\s*=\\s*\\S`, "m"), `${locale} localizes ${key}`);
  }
}

console.log("issue 4779 AutoTask review create: PASS");
