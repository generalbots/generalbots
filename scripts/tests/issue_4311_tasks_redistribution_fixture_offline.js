#!/usr/bin/env node
"use strict";
/*
 * #4311/#4532 — deterministic Tasks redistribution fixture: 6h task with 2h
 * logged, 5h/3h backups, skill matching, approved leave, and the Timeclock
 * employee link for the sample actor. Offline source/contract check only.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const fixture = read("botserver/crates/botsampledata/src/fixtures/tasks.rs");
for (const marker of [
  "pub const PLANNED_ROWS: usize = 12;",
  "pub const TASK_KEY: &str = \"redistribution-six-hour\";",
  "pub const SKILL_SAFETY: &str = \"safety\";",
  "pub const SKILL_DESIGN: &str = \"design\";",
  "\"people\"",
  "\"people_skills\"",
  "\"people_person_skills\"",
  "\"people_time_off\"",
  "\"tasks\"",
  "key: \"backup-five\"",
  "key: \"backup-three\"",
  "key: \"on-leave\"",
  "key: \"unskilled\"",
  "weekly_hours: 5",
  "weekly_hours: 3",
  "weekly_hours: 8",
  "on_leave: true",
  "CURRENT_DATE - 1",
  "CURRENT_DATE + 7",
  "'approved'",
  "ARRAY['gb-sample','skill:safety']::text[]",
  "6, 2, 33",
  "timeclock_employee_links",
  "employee-link-1",
  "row_id(branch, \"tasks\"",
  "ON CONFLICT (id) DO NOTHING",
  "candidate_roles",
]) {
  assert.ok(fixture.includes(marker), "tasks fixture misses " + marker);
}
for (const forbidden of ["reqwest", "http://", "https://", "smtp", "Command::new", "Uuid::new_v4"]) {
  assert.ok(!fixture.includes(forbidden), "tasks fixture must stay local/deterministic: " + forbidden);
}

const work = read("botserver/crates/botsampledata/src/branch/common/work.rs");
assert.ok(work.includes("crate::fixtures::tasks::seed"));
assert.ok(work.includes('record(conn, run, scope.branch_id, "tasks", row.table, row.id)'));
const boot = read("botserver/crates/botsampledata/src/db/seed_people.rs");
assert.ok(boot.includes("crate::fixtures::tasks::seed"));

const timeclockPlan = read("botserver/crates/bottimeclock/src/fixture/plan.rs");
assert.ok(timeclockPlan.includes("employee-link-1"));
assert.ok(timeclockPlan.includes("relation: \"self\""));
const timeclockSeed = read("botserver/crates/bottimeclock/src/fixture/seed.rs");
assert.ok(timeclockSeed.includes("INSERT INTO timeclock_employee_links"));

const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
assert.match(inventory, /name: "tasks"[\s\S]*?tables: super::layers::TASKS_TABLES[\s\S]*?planned_rows: 14/);
const layers = read("botserver/crates/botsampledata/src/branch/layers.rs");
assert.match(layers, /const TASKS_TABLES: &\[&str\] = &\[[\s\S]*?"people_time_off"/);
assert.match(layers, /layer!\("tasks", Overlay, "tasks", TASKS_TABLES/);
const store = read("botserver/crates/botsampledata/src/branch/store.rs");
assert.match(store, /"people_person_skills" \| "people_time_off" => 0/);
assert.match(store, /"people" => 1/);
assert.match(store, /"people_skills" => 2/);

const sample = read("botserver/crates/botsampledata/src/sample.rs");
assert.match(sample, /diego\.sample[\s\S]*?0x7000_0000_0000_0000_0000_0000_0000_0014/,
  "sample tenant exposes a fourth deterministic backup account");

const tasksDoc = read("botbook/src/07-user-interface/apps/tasks.md");
assert.ok(tasksDoc.includes("Sample six-hour task with two hours logged"));
assert.ok(tasksDoc.includes("Sample Backup Five"));
assert.ok(tasksDoc.includes("employee-link-1"));
const uat = read("UAT.md");
assert.ok(uat.includes("issue_4311_tasks_redistribution_fixture_offline.js"));

console.log("issue 4311/4532 tasks redistribution fixture: PASS");
