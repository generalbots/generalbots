#!/usr/bin/env node
"use strict";

/*
 * #3745 — the server half of the project schedule. This test pins the CPM
 * output the client reads (`CriticalPathAnalysis` / `TaskFloat`) and the Rust
 * implementation that produces it: typed FS/SS/FF/SF links with signed lag, a
 * real working calendar with holidays, a backward pass with late dates, float
 * from those dates, and an elapsed project span.
 *
 * The shared fixture is also asserted by Rust
 * `botproject/src/analysis/schedule_tests.rs`; a field or value change breaks both.
 *
 * Run: node botui/ui/suite/tests/issue_3745_project_analysis_contract_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const fixturePath = "botui/ui/suite/tests/fixtures/project/analysis_3745.json";
const fixture = JSON.parse(read(fixturePath));
const analysis = read("botserver/crates/botproject/src/analysis.rs");
const schedule = read("botserver/crates/botproject/src/analysis/schedule.rs");
const calendar = read("botserver/crates/botproject/src/analysis/schedule/calendar.rs");
const scheduleTests = read("botserver/crates/botproject/src/analysis/schedule_tests.rs");
const types = read("botserver/crates/botproject/src/types.rs");

let passed = 0;
let failed = 0;
const failures = [];

function check(label, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + label);
  } catch (error) {
    failed += 1;
    failures.push(label + " — " + (error && (error.message || String(error))));
    console.error("FAIL " + label + " — " + (error && (error.message || String(error))));
  }
}

function byTask(id) {
  const entry = fixture.float_analysis.find((item) => item.task_id === id);
  assert(entry, "missing float entry " + id);
  return entry;
}

const TASK_A = "37450000-0000-4000-8000-000000000001";
const TASK_B = "37450000-0000-4000-8000-000000000002";

/* ── API output contract ──────────────────────────────────────────────── */
check("the API fixture has the CriticalPathAnalysis shape", () => {
  assert.deepStrictEqual(
    Object.keys(fixture).sort(),
    ["calculated_at", "critical_path_tasks", "float_analysis", "project_id", "total_duration_days"]
  );
  assert.strictEqual(fixture.project_id, "37450000-0000-4000-8000-000000000000");
  assert.strictEqual(fixture.total_duration_days, 7);
  assert.deepStrictEqual(fixture.critical_path_tasks, [TASK_A, TASK_B]);
});

check("every TaskFloat row carries the client fields", () => {
  const expected = [
    "early_finish",
    "early_start",
    "free_float_days",
    "is_critical",
    "late_finish",
    "late_start",
    "task_id",
    "task_name",
    "total_float_days",
  ];
  fixture.float_analysis.forEach((item) => {
    assert.deepStrictEqual(Object.keys(item).sort(), expected, item.task_id);
  });
});

check("typed links move the successor: A 3d → B 2d FS +2 is 7 elapsed days", () => {
  const a = byTask(TASK_A);
  const b = byTask(TASK_B);
  assert.strictEqual(a.early_start, "2026-01-01");
  assert.strictEqual(a.early_finish, "2026-01-03");
  assert.strictEqual(b.early_start, "2026-01-06");
  assert.strictEqual(b.early_finish, "2026-01-07");
});

check("total_duration_days is the elapsed span, not a sum of durations", () => {
  const starts = fixture.float_analysis.map((item) => item.early_start).sort();
  const finishes = fixture.float_analysis.map((item) => item.early_finish).sort();
  const day = (value) => Date.parse(value + "T00:00:00Z") / 86400000;
  const elapsed = day(finishes[finishes.length - 1]) - day(starts[0]) + 1;
  assert.strictEqual(fixture.total_duration_days, elapsed);
  assert.notStrictEqual(fixture.total_duration_days, 3 + 2);
});

check("late dates come from the backward pass, never from project end", () => {
  const a = byTask(TASK_A);
  const b = byTask(TASK_B);
  assert.strictEqual(a.late_finish, "2026-01-03");
  assert.notStrictEqual(a.late_finish, b.late_finish);
  assert.strictEqual(a.late_start, "2026-01-01");
  assert.strictEqual(b.late_start, "2026-01-06");
  assert.strictEqual(b.late_finish, "2026-01-07");
});

check("float values are computed, not fixed at 0/5/3", () => {
  fixture.float_analysis.forEach((item) => {
    assert(Number.isInteger(item.total_float_days), item.task_id);
    assert(Number.isInteger(item.free_float_days), item.task_id);
    assert(item.total_float_days >= 0, item.task_id);
    assert(item.free_float_days >= 0, item.task_id);
    assert(item.free_float_days <= item.total_float_days, item.task_id);
  });
  assert.strictEqual(byTask(TASK_A).total_float_days, 0);
  assert.strictEqual(byTask(TASK_B).total_float_days, 0);
});

check("critical rows agree with critical_path_tasks", () => {
  const flagged = fixture.float_analysis
    .filter((item) => item.is_critical)
    .map((item) => item.task_id);
  assert.deepStrictEqual(flagged, fixture.critical_path_tasks);
  flagged.forEach((id) => {
    assert.strictEqual(byTask(id).total_float_days, 0, id);
  });
});

check("dates are ISO civil days and ordered", () => {
  fixture.float_analysis.forEach((item) => {
    ["early_start", "early_finish", "late_start", "late_finish"].forEach((field) => {
      assert(/^\d{4}-\d{2}-\d{2}$/.test(item[field]), field + " " + item[field]);
    });
    assert(item.early_start <= item.early_finish, item.task_id);
    assert(item.late_start <= item.late_finish, item.task_id);
    assert(item.late_start >= item.early_start, item.task_id);
    assert(item.late_finish >= item.early_finish, item.task_id);
  });
});

/* ── Rust source contract ─────────────────────────────────────────────── */
check("the server CPM handles FS, SS, FF and SF links with signed lag", () => {
  ["FinishToStart", "StartToStart", "FinishToFinish", "StartToFinish"].forEach((kind) => {
    assert(schedule.includes("DependencyType::" + kind), kind + " missing from schedule.rs");
  });
  assert(schedule.includes("dependency_type"));
  assert(schedule.includes("lag_days"));
  assert(schedule.includes("fsStartOffset(succDuration) + edge.lag"));
  assert(analysis.includes("build_schedule"));
});

check("the server CPM uses the real project calendar with holidays", () => {
  assert(calendar.includes("struct WorkCalendar"));
  assert(calendar.includes("working_days"));
  assert(calendar.includes("holidays"));
  assert(calendar.includes("is_working"));
  assert(calendar.includes("count_working_days"));
  assert(schedule.includes("calendar.shift"));
  assert(types.includes("pub holidays: Vec<NaiveDate>"));
});

check("the backward pass computes late start and late finish", () => {
  assert(schedule.includes("late_finish"));
  assert(schedule.includes("late_start"));
  assert(schedule.includes("LateDates"));
  assert(schedule.includes("processed.iter().rev()"));
  assert(schedule.includes("bound_finish"));
});

check("total duration is the elapsed project span", () => {
  assert(schedule.includes("schedule.project_end - schedule.project_start"));
  assert(schedule.includes("total_duration_days"));
  assert(schedule.includes("saturating_add(1)"));
  assert(analysis.includes("build_critical_path_analysis"));
});

check("fixed float values were removed from the analysis", () => {
  const cpm = schedule + calendar;
  assert(!/total_float_days:\s*if\s+is_critical\s*\{\s*0\s*\}\s*else\s*\{\s*5\s*\}/.test(cpm));
  assert(!/free_float_days:\s*if\s+is_critical\s*\{\s*0\s*\}\s*else\s*\{\s*3\s*\}/.test(cpm));
  assert(!cpm.includes("project_duration"));
});

check("the Rust fixture covers the issue evidence", () => {
  [
    "fs_chain_has_zero_float_and_elapsed_span",
    "positive_and_negative_lag_move_the_successor",
    "every_link_type_anchors_the_documented_endpoint",
    "working_calendar_skips_weekends",
    "declared_holiday_is_not_a_working_day",
    "parallel_critical_paths_both_have_zero_float",
    "side_task_reports_its_real_slack",
    "late_dates_come_from_the_backward_pass_not_project_end",
    "cycle_does_not_hang_and_is_not_critical",
    "milestone_follows_its_link_and_occupies_one_day",
    "api_fixture_matches_the_schedule_output",
  ].forEach((name) => assert(scheduleTests.includes("fn " + name), name + " missing"));
});

check("the Rust API fixture is shared with this test", () => {
  assert(scheduleTests.includes("analysis_3745.json"));
  assert(scheduleTests.includes("build_critical_path_analysis"));
  assert(fixturePath === "botui/ui/suite/tests/fixtures/project/analysis_3745.json");
});

console.log(`\nissue 3745 analysis contract: ${passed} passed, ${failed} failed`);
if (failures.length) {
  console.error("\nFailures:");
  failures.forEach((failure) => console.error(" - " + failure));
}
process.exit(failed === 0 ? 0 : 1);
