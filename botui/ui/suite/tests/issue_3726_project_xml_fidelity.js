#!/usr/bin/env node
"use strict";

/*
 * #3726 — MS Project XML import must preserve what the project model can hold
 * (working hours, working week, exact duration and lag) and disclose every
 * conversion it cannot hold. This test drives the shipped warning presentation
 * with a sub-day lag and a non-default calendar, then pins the server-side
 * contract the presentation depends on:
 *   - the importer never converts a lag with a hard-coded 4800;
 *   - the exporter writes hours/day and the calendar identity;
 *   - the fixture covers a non-eight-hour calendar and a half-day lag;
 *   - every unsupported construct has a stable warning code.
 *
 * Run: node botui/ui/suite/tests/issue_3726_project_xml_fidelity.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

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
    failures.push(label + (error && error.message ? " — " + error.message : ""));
    console.error("FAIL " + label + (error && error.message ? " — " + error.message : ""));
  }
}

function loadPresentation() {
  const sandbox = {
    console,
    JSON,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    parseInt,
    parseFloat,
    isNaN,
    setTimeout,
    clearTimeout,
    // Keep the file's DOMContentLoaded bootstrap inert: this test only needs
    // the warning helpers, not the project view.
    document: {
      readyState: "loading",
      addEventListener: () => {}
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(
    read("botui/ui/suite/project/project-import.js"),
    sandbox,
    { filename: "project-import.js" }
  );
  return sandbox;
}

const presentation = loadPresentation();
const subDayLag = {
  code: "SUBDAY_LAG_KEPT",
  message: "1 dependency lag(s) are fractional working days (for example 0.5 day). The exact lag is kept and exported; day-based lag fields show the whole-day value."
};
const nonDefaultCalendar = {
  code: "CALENDAR_OTHER_IGNORED",
  message: "1 additional calendar(s) are not stored (Six hour). Only the project calendar's working week and hours per day are kept."
};
const unsupportedXml = {
  code: "UNSUPPORTED_XML_IGNORED",
  message: "These XML constructs are not represented and were ignored: Baseline. Everything else in the file was imported; review the plan before relying on it."
};

check("a sub-day lag and a non-default calendar are both disclosed", () => {
  const text = presentation.projectImportWarningText({
    warnings: [unsupportedXml, nonDefaultCalendar, subDayLag]
  });
  assert.ok(text.includes("0.5 day"), "the exact fractional lag is shown");
  assert.ok(text.includes("Six hour"), "the ignored calendar is named");
  assert.ok(text.includes("Baseline"), "unsupported XML is named");
});

check("schedule fidelity warnings come before generic ones", () => {
  const ordered = presentation.projectImportWarnings({
    warnings: [unsupportedXml, nonDefaultCalendar, subDayLag]
  });
  assert.deepStrictEqual(
    ordered.map((warning) => warning.code),
    ["SUBDAY_LAG_KEPT", "CALENDAR_OTHER_IGNORED", "UNSUPPORTED_XML_IGNORED"]
  );
});

check("an unknown warning code is still shown, after the known groups", () => {
  const unknown = { code: "SOMETHING_NEW", message: "A new conversion happened." };
  const text = presentation.projectImportWarningText({ warnings: [unknown, subDayLag] });
  assert.ok(text.includes("A new conversion happened."));
  const ordered = presentation.projectImportWarnings({ warnings: [unknown, subDayLag] });
  assert.strictEqual(ordered[0].code, "SUBDAY_LAG_KEPT");
  assert.strictEqual(ordered[1].code, "SOMETHING_NEW");
});

check("a warning without a message is not silently dropped", () => {
  const text = presentation.projectImportWarningText({
    warnings: ["calendar conversion", { code: "SUBDAY_LAG_KEPT" }]
  });
  assert.ok(text.includes("calendar conversion"));
  assert.ok(text.includes("[object Object]"));
});

check("an import without warnings produces an empty disclosure", () => {
  assert.strictEqual(presentation.projectImportWarningText({ warnings: [] }), "");
  assert.strictEqual(presentation.projectImportWarningText(null), "");
});

const importer = read("botserver/crates/botproject/src/import/import_ms_project_xml.rs");
const importTypes = read("botserver/crates/botproject/src/import/mod.rs");
const fidelity = read("botserver/crates/botproject/src/import/import_xml_fidelity.rs");
const calendar = read("botserver/crates/botproject/src/import/ms_project_calendar.rs");
const exporter = read("botserver/crates/botproject/src/export.rs");
const types = read("botserver/crates/botproject/src/types.rs");
const parser = read("botserver/crates/botproject/src/import/parse_ms_date.rs");
const fixture = read("botserver/crates/botproject/src/import/import_xml_fidelity_tests.rs");

check("the importer reads hours per day and the project calendar", () => {
  assert.ok(importTypes.includes("HoursPerDay"));
  assert.ok(importTypes.includes("CalendarUID"));
  assert.ok(importTypes.includes("calendars"));
  assert.ok(calendar.includes("DayType"));
  assert.ok(calendar.includes("DayWorking"));
  assert.ok(calendar.includes("Exceptions"));
});

check("lag conversion uses the project hours, never a hard-coded 4800", () => {
  assert.ok(importer.includes("hours_per_day"));
  assert.ok(!importer.includes("/ 4800"));
  assert.ok(!exporter.includes("saturating_mul(4800)"));
  assert.ok(exporter.includes("lag_working_ticks"));
});

check("durations keep exact minutes instead of only whole days", () => {
  assert.ok(importer.includes("duration_working_minutes"));
  assert.ok(types.includes("duration_working_minutes"));
  assert.ok(parser.includes("parse_ms_duration_minutes"));
  assert.ok(exporter.includes("ms_duration_minutes"));
});

check("the exporter writes the working hours and the calendar identity", () => {
  assert.ok(exporter.includes("<MinutesPerDay>"));
  assert.ok(exporter.includes("<CalendarUID>"));
  assert.ok(exporter.includes("<WeekDays>"));
  assert.ok(exporter.includes("source_calendar_name"));
});

check("every unsupported schedule construct has a stable warning code", () => {
  for (const code of [
    "SUBDAY_LAG_KEPT",
    "SUBDAY_DURATION_KEPT",
    "DURATION_UNIT_NOT_PARSED",
    "TASK_TIME_OF_DAY_DROPPED",
    "PROJECT_START_TIME_DROPPED",
    "TIMEZONE_OFFSET_DROPPED",
    "CALENDAR_EXCEPTIONS_IGNORED",
    "CALENDAR_PARTIAL_WEEK",
    "CALENDAR_OTHER_IGNORED",
    "RESOURCE_CALENDAR_IGNORED",
    "CALENDAR_HOURS_MISMATCH",
    "UNSUPPORTED_XML_IGNORED"
  ]) {
    assert.ok(fidelity.includes(code), "missing warning code " + code);
  }
});

check("the Rust fixture really covers a half-day lag and six-hour calendar", () => {
  assert.ok(fixture.includes("<MinutesPerDay>360</MinutesPerDay>"));
  assert.ok(fixture.includes("<LinkLag>1800</LinkLag>"));
  assert.ok(fixture.includes("<Duration>PT4H</Duration>"));
  assert.ok(fixture.includes("<Duration>PT0H0M0S</Duration>"));
  assert.ok(fixture.includes("2026-09-01T09:30:00"));
  assert.ok(fixture.includes("<Name>Half-day holiday</Name>"));
});

const total = passed + failed;
console.log("");
console.log(`${passed}/${total} checks passed`);
if (failed > 0) {
  console.error("FAILURES:\n  " + failures.join("\n  "));
  process.exit(1);
}
