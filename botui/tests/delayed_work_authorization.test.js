"use strict";
// #3573 — a delayed row is re-authorized when it runs, not only when it was
// created. Rust tests cannot run in this workspace (no cargo), so this test
// pins the shipped decision/scheduler contract and the focused unit tests that
// cover it. It also records the acceptance items that are still missing.
//
// Run: node botui/tests/delayed_work_authorization.test.js

const fs = require("fs");
const path = require("path");

const REPO = path.join(__dirname, "..", "..");
const DECISION = "botserver/crates/botautomation/src/delayed_authorization.rs";
const SCHEDULER = "botserver/crates/botautomation/src/scheduler.rs";

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function read(rel) {
  return fs.readFileSync(path.join(REPO, rel), "utf8");
}

function between(src, start, end) {
  const at = src.indexOf(start);
  if (at === -1) return "";
  const stop = src.indexOf(end, at + start.length);
  return stop === -1 ? src.slice(at) : src.slice(at, stop);
}

function ordered(span, markers, label) {
  let last = -1;
  for (const marker of markers) {
    const at = span.indexOf(marker);
    check(at !== -1, label + " contains " + marker);
    check(at > last, label + " orders " + marker + " after the previous step");
    last = at;
  }
}

const decision = read(DECISION);
const scheduler = read(SCHEDULER);

// ── The persisted scope and the fail-closed decision ────────────────────────
check(decision.indexOf("pub struct DelayedWorkScope") !== -1,
  "the persisted delayed-work scope is a typed struct");
for (const field of ["owner_user_id", "org_id", "branch_id"]) {
  check(decision.indexOf(field) !== -1, "DelayedWorkScope carries " + field);
}
check(decision.indexOf("pub enum Refusal") !== -1, "refusals are typed, not strings");
for (const refusal of [
  "Disabled", "MissingOwner", "MissingOrg", "BotMissing", "OrgChanged", "BranchChanged",
]) {
  check(decision.indexOf(refusal) !== -1, "Refusal has " + refusal);
}
check(decision.indexOf("pub fn delayed_work_is_authorized(") !== -1,
  "the delayed-work decision is a pure function");

const auth = between(decision, "pub fn delayed_work_is_authorized(",
  "#[cfg(test)]");
ordered(auth, [
  "if !enabled {",
  "return Err(Refusal::Disabled);",
  "if scope.owner_user_id.is_nil() {",
  "return Err(Refusal::MissingOwner);",
  "let Some(schedule_org) = scope.org_id else {",
  "return Err(Refusal::MissingOrg);",
  "let Some((bot_org, bot_branch)) = bot_scope else {",
  "return Err(Refusal::BotMissing);",
  "if bot_org != schedule_org {",
  "return Err(Refusal::OrgChanged);",
  "if scope.branch_id.is_some_and(|branch| branch != bot_branch) {",
  "return Err(Refusal::BranchChanged);",
  "Ok(())",
], "delayed decision");

check(!/\bunwrap\(/.test(auth), "the delayed decision never unwraps a missing scope");

// Refusal codes are safe for logs: stable, prefixed and free of ids.
const codes = between(decision, "pub fn code(self) -> &'static str {",
  "/// Decides whether a due schedule may still run.");
check(codes.indexOf('"schedule-') !== -1, "refusal codes share a stable prefix");
check(codes.indexOf("to_string()") === -1, "refusal codes cannot interpolate ids");

// The focused Rust unit tests are present even though they cannot run here.
for (const test of [
  "fn an_unchanged_owned_scope_may_fire()",
  "fn a_disabled_or_orphaned_row_never_fires()",
  "fn a_deleted_bot_blocks_the_run()",
  "fn moving_the_bot_or_the_owner_to_another_tenant_revokes_the_schedule()",
  "fn a_legacy_row_without_a_branch_is_gated_by_org_and_owner()",
  "fn refusal_codes_are_stable_and_do_not_carry_ids()",
]) {
  check(decision.indexOf(test) !== -1, "focused unit test exists: " + test);
}

// ── The scheduler reads the bot scope at fire time ─────────────────────────
check(scheduler.indexOf("fn bot_scope_for_schedule(") !== -1,
  "the bot scope is read at execution time");
check(scheduler.indexOf("b::bots") !== -1 &&
  scheduler.indexOf(".select((b::org_id, b::branch_id))") !== -1,
  "the live bot row supplies org and branch, not the stored schedule row");

const fire = between(scheduler, "fn fire_schedule(", "pub fn spawn_scheduler(");
ordered(fire, [
  "let scope = DelayedWorkScope::new(schedule.owner_user_id, schedule.org_id, schedule.branch_id);",
  "let bot_scope = match bot_scope_for_schedule(state, schedule.bot_id) {",
  "skipping due schedule",
  "if let Err(refusal) = delayed_work_is_authorized(schedule.enabled, scope, bot_scope) {",
  "disable_schedule(&mut *conn, schedule.id);",
  "let new_run = NewAgentRun {",
  "diesel::insert_into(agent_runs::dsl::agent_runs)",
  "tokio::spawn(crate::engine::execute_run(state.clone(), run_id));",
], "fire_schedule");

check(fire.indexOf("if let Err(e) = diesel::insert_into(agent_runs::dsl::agent_runs)") !== -1,
  "a run is inserted only in the authorized branch");
check(fire.indexOf("delayed_work_is_authorized") <
  fire.indexOf("diesel::insert_into(agent_runs::dsl::agent_runs)"),
  "authorization precedes the queued run");
check(fire.indexOf("execute_run") > fire.indexOf("insert_into(agent_runs"),
  "execution starts only after the queued run is committed");

const due = between(scheduler, "fn due_schedules(", "fn fire_schedule(");
check(due.indexOf("agent_schedules::dsl::enabled.eq(true)") !== -1,
  "disabled rows are never selected");
check(due.indexOf("agent_schedules::dsl::next_run_at.le(now)") !== -1,
  "only due rows fire");
check(due.indexOf("limit(25)") !== -1, "a tick processes a bounded batch");

// ── Honest boundary: the schedule contract is not a full approved-job queue.
const missing = [];
if (decision.indexOf("input_revision") === -1) missing.push("immutable input revision binding");
if (decision.indexOf("destination") === -1) missing.push("destination binding");
if (decision.indexOf("approval") === -1) missing.push("approval cancellation state");
if (scheduler.indexOf("retry") === -1) missing.push("retry de-duplication");
if (decision.indexOf("Audit") === -1 && scheduler.indexOf("Audit") === -1) {
  missing.push("per-transition audit event");
}
console.log("delayed_work_authorization gaps: " + (missing.length ? missing.join(", ") : "none"));

console.log(
  "delayed_work_authorization: " +
    (failed === 0 ? "ALL PASS" : failed + " FAILED"),
);
process.exit(failed === 0 ? 0 : 1);
