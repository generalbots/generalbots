#!/usr/bin/env node
"use strict";

/*
 * #3060 — offline readiness audit for the 50 two-user Office collaboration
 * UAT cases (#2996). No browser, server, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3060_office_collab_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const FIXTURE_IDS = [
  "GB-COLLAB-DOCS-001",
  "GB-COLLAB-SHEET-001",
  "GB-COLLAB-SLIDES-001",
  "GB-COLLAB-DRIVE-001",
  "GB-COLLAB-DRIVE-EDIT-001",
  "GB-COLLAB-CALENDAR-001",
  "GB-COLLAB-TASKS-001",
  "GB-COLLAB-NOTES-001",
  "GB-COLLAB-GOALS-001",
  "GB-COLLAB-MEET-001",
  "GB-COLLAB-MINUTES-001",
  "GB-COLLAB-P2P-001"
];

const CHILD_ISSUES = [
  // Calendar, Minutes, Docs
  3040, 3041, 3042, 3043, 3044,
  3010, 3011, 3012, 3013, 3014, 3015, 3016, 3017, 3018, 3019,
  // Drive, Goals, Mail
  3030, 3031, 3032, 3033, 3034, 3037,
  3020, 3021, 3022, 3023, 3024, 3025, 3026, 3027, 3028, 3029,
  // Meet, Notes, Recycle, Sheet, Slides, Tasks
  3045, 3046, 3047, 3048, 3049, 3038, 3039,
  3050, 3051, 3052, 3053, 3054,
  3055, 3056, 3057, 3058, 3059,
  3035, 3036
];

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const OFFICE_PREFIX = /^(collab|docs|sheet|slides|calendar|drive|mail|meet|minutes|tasks|notes|notepad|recycle|goals|office|notif)-/;

function localeKeys(locale) {
  const dir = path.join(ROOT, "botlib", "locales", locale);
  const keys = new Map();
  for (const name of fs.readdirSync(dir).sort()) {
    if (!name.endsWith(".ftl")) continue;
    const text = fs.readFileSync(path.join(dir, name), "utf8");
    for (const line of text.split(/\r?\n/)) {
      const match = /^([A-Za-z0-9_-]+)\s*=\s*(.*)$/.exec(line);
      if (match) keys.set(match[1], name);
    }
  }
  return keys;
}

function test(name, fn) {
  try {
    fn();
    console.log("[PASS] " + name);
  } catch (error) {
    console.error("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
    process.exitCode = 1;
  }
}

test("all 50 child cases are mapped in the UAT.md #3060 offline matrix", () => {
  assert.strictEqual(new Set(CHILD_ISSUES).size, 50, "expected exactly 50 unique child issues");
  const uat = read("UAT.md");
  const heading = "## Office collaboration offline readiness matrix (#3060)";
  const start = uat.indexOf(heading);
  assert.ok(start >= 0, "UAT.md must carry the #3060 offline readiness matrix");
  const rest = uat.slice(start + heading.length);
  const next = rest.search(/\n## /);
  const matrix = next >= 0 ? rest.slice(0, next) : rest;
  assert.ok(/not live UAT evidence/i.test(matrix), "matrix must label itself offline-only");
  for (const issue of CHILD_ISSUES) {
    assert.ok(
      matrix.includes("#" + issue),
      "UAT.md #3060 matrix is missing child case #" + issue
    );
  }
  for (const fixture of FIXTURE_IDS) {
    assert.ok(matrix.includes(fixture), "UAT.md #3060 matrix is missing fixture " + fixture);
  }
});

test("branch-scoped collaboration fixtures are deterministic and cover the matrix", () => {
  const source = read("botserver/crates/botsampledata/src/branch/common/collab.rs");
  assert.ok(source.includes("ON CONFLICT (id) DO NOTHING"), "fixture inserts must be idempotent");
  assert.ok(source.includes("row_id(branch"), "fixture ids must derive from the branch");
  assert.ok(source.includes("collaborator_email"), "fixtures need a synthetic collaborator");
  const office = read("botserver/crates/botsampledata/src/branch/common/office.rs");
  for (const fixture of FIXTURE_IDS) {
    assert.ok(source.includes(fixture), "branch fixture source is missing " + fixture);
  }
  for (const table of [
    "drive_files", "drive_shares", "calendar_events", "calendar_event_attendees",
    "calendar_event_reminders", "calendar_shares", "app_notes", "okr_objectives",
    "meeting_rooms", "meet_minutes", "minutes_actions"
  ]) {
    assert.ok(
      source.includes(table) || office.includes(table),
      "fixture source must seed " + table
    );
  }
  assert.ok(
    source.includes('let room_code = format!("{MEET_FIXTURE}-{suffix}");'),
    "meeting room fixture must branch-scope its unique room code"
  );
  const store = read("botserver/crates/botsampledata/src/branch/store.rs");
  for (const table of ["calendar_event_attendees", "calendar_event_reminders", "calendar_shares"]) {
    assert.ok(store.includes(table), "branch purge ranking must include child table " + table);
  }
  for (const moduleName of ["office", "extras", "work", "workplace", "platform"]) {
    const sourceText = read(
      "botserver/crates/botsampledata/src/branch/common/" + moduleName + ".rs"
    );
    assert.ok(
      sourceText.includes("collab::"),
      moduleName + " module must call the shared collaboration fixture writer"
    );
  }
});

test("office collaboration strings exist in all ten locale catalogs", () => {
  const en = localeKeys("en");
  const officeKeys = Array.from(en.keys()).filter((key) => OFFICE_PREFIX.test(key));
  assert.ok(officeKeys.length > 500, "expected a broad office string set");
  for (const key of [
    "slides-ai-failed", "slides-ai-generating", "slides-ai-prompt-required",
    "slides-input-destination", "slides-shared-save-failed",
    "sheet-comments", "tasks-status-running", "notes-board",
    "calendar-rsvp-accepted", "recycle-restore-failed"
  ]) {
    assert.ok(en.has(key), "en catalog is missing " + key);
  }
  for (const locale of LOCALES) {
    const keys = localeKeys(locale);
    const missing = officeKeys.filter((key) => !keys.has(key));
    assert.deepStrictEqual(
      missing,
      [],
      locale + " is missing office collaboration keys: " + missing.slice(0, 12).join(", ")
    );
  }
});

test("slides AI progress and failure fallbacks are English and localized", () => {
  const source = read("botui/ui/suite/slides/modules/04_events.js");
  for (const phrase of [
    "Describe the presentation before continuing.",
    "Generating slides…",
    "Could not generate the slides. Try again."
  ]) {
    assert.ok(source.includes(phrase), "slides fallback must be English: " + phrase);
  }
  for (const phrase of [
    "Descreva a apresentação",
    "Gerando slides",
    "Não foi possível gerar os slides"
  ]) {
    assert.ok(!source.includes(phrase), "hardcoded Portuguese fallback remains: " + phrase);
  }
});

test("branch fixture Rust guards and offline test registration are present", () => {
  assert.ok(
    read("botserver/crates/botsampledata/src/branch/collab_fixture_tests.rs")
      .includes("collaboration_fixture_ids_are_complete_unique_and_branch_scoped"),
    "branch fixture Rust test must exist"
  );
  assert.ok(
    read("botserver/crates/botsampledata/src/branch/mod.rs")
      .includes("collab_fixture_tests"),
    "branch fixture test module must be registered"
  );
});
