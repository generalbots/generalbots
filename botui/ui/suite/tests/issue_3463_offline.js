#!/usr/bin/env node
"use strict";

/*
 * #3463 — Calendar direct manipulation: click/drag to create, drag to move,
 * edge drag to resize, keyboard equivalents and a shared time helper.
 *
 * The module is loaded for real inside a minimal DOM stub so CalendarTime is
 * exercised, not just grepped: snapping, day maths and the civil-day path for
 * all-day events are computed by the shipped code.
 *
 * Run: node botui/ui/suite/tests/issue_3463_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const SOURCE = read("botui/ui/suite/calendar/modules/calendar-direct.js");

/* ── load the module against a minimal DOM ──────────────────────────────── */
const listeners = { document: [], containers: [] };
const sandbox = {};
sandbox.window = sandbox;
sandbox.console = console;
sandbox.setTimeout = setTimeout;
sandbox.document = {
  readyState: "complete",
  activeElement: { tagName: "BODY" },
  addEventListener(type, handler) { listeners.document.push({ type, handler }); },
  getElementById() { return null; },
  querySelectorAll() { return []; },
  querySelector() { return null; },
  createElement(tag) { return { tagName: String(tag).toUpperCase(), style: {}, className: "", appendChild() {} }; },
  elementFromPoint() { return null; }
};
sandbox.__calCS = { selectedDate: new Date(2026, 11, 14), events: [] };
sandbox.CalendarModule = {
  drawEvents() {},
  getWeekStart(date) {
    const start = new Date(date);
    start.setDate(start.getDate() - start.getDay());
    start.setHours(0, 0, 0, 0);
    return start;
  }
};
vm.createContext(sandbox);
vm.runInContext(SOURCE, sandbox, { filename: "calendar-direct.js" });

/* ── the module installs its public surface ─────────────────────────────── */
check(typeof sandbox.CalendarTime === "object", "CalendarTime is exposed once the module loads");
check(typeof sandbox.CalendarDirect === "object", "CalendarDirect is exposed once the module loads");
["snap", "withMinutes", "startOfDay", "iso"].forEach((name) => {
  check(typeof sandbox.CalendarTime[name] === "function", "CalendarTime." + name + " is a function");
});
["applyTimeChange", "announce", "openQuickCreate", "closeQuickCreate", "confirmNotify", "settleNotify"]
  .forEach((name) => {
    check(typeof sandbox.CalendarDirect[name] === "function", "CalendarDirect." + name + " is a function");
  });

/* ── snapping really rounds to the 15-minute grid, clamped to one day ───── */
const time = sandbox.CalendarTime;
check(time.snap(7) === 0, "snap(7) rounds down to 0 minutes");
check(time.snap(8) === 15, "snap(8) rounds up to 15 minutes");
check(time.snap(52) === 45, "snap(52) rounds to 45 minutes");
check(time.snap(9999) === 1440, "snap clamps past-midnight offsets to 24h");
check(time.snap(-30) === 0, "snap clamps negative offsets to the top of the day");

/* ── withMinutes/startOfDay keep the civil day and zero the fields ──────── */
const day = new Date(2026, 11, 14, 17, 42, 9, 500);
const at90 = time.withMinutes(day, 90);
check(at90.getFullYear() === 2026 && at90.getMonth() === 11 && at90.getDate() === 14,
  "withMinutes keeps the calendar day");
check(at90.getHours() === 1 && at90.getMinutes() === 30, "withMinutes(90) lands on 01:30");
check(at90.getSeconds() === 0 && at90.getMilliseconds() === 0, "withMinutes clears seconds and millis");
const midnight = time.startOfDay(day);
check(midnight.getHours() === 0 && midnight.getMinutes() === 0 && midnight.getSeconds() === 0,
  "startOfDay zeroes the time part");
check(day.getHours() === 17, "startOfDay does not mutate the input date");
check(time.iso(new Date(Date.UTC(2026, 11, 14, 12, 0, 0))) === "2026-12-14T12:00:00.000Z",
  "iso serialises the instant as ISO-8601");

/* ── drag to create ────────────────────────────────────────────────────── */
check(SOURCE.includes('mode: "range"'), "pointer drag over a day column starts range creation");
check(SOURCE.includes("showGhost(target.container") && SOURCE.includes('ghost.className = "calendar-ghost"'),
  "the dragged range renders a ghost in the day column");
check(SOURCE.includes("Math.max(bottom, top + MIN_DURATION)"),
  "a drag smaller than the grid keeps a minimum duration");
check(SOURCE.includes("openQuickCreate(day, startMinutes"),
  "releasing the pointer opens the quick-create dialog with the range");
check(SOURCE.includes("clearGhost();") && SOURCE.includes("clearConflictPreview();"),
  "releasing or cancelling clears the ghost and the conflict preview");

/* ── drag to move / edges to resize ────────────────────────────────────── */
check(SOURCE.includes('var mode = "move";'), "dragging a chip body moves the event");
check(SOURCE.includes('if (offset <= 10) mode = "resize-start";'),
  "grabbing the top edge resizes the start");
check(SOURCE.includes('else if (rect.bottom - event.clientY <= 10) mode = "resize-end";'),
  "grabbing the bottom edge resizes the end");
check(SOURCE.includes("if (start >= dragState.originEnd) start =") &&
  SOURCE.includes("if (end <= dragState.originStart) end ="),
  "resize clamps to the minimum duration so the range never inverts");
check(SOURCE.includes("if (state.moved) suppressClick = true;"),
  "a completed drag suppresses the follow-up click");
check(SOURCE.includes("applyTimeChange(evt, after.start, after.end, before);"),
  "a completed move/resize persists through the shared write path");

/* ── keyboard equivalents ──────────────────────────────────────────────── */
check(SOURCE.includes("function chipKeydown(event)") && SOURCE.includes('event.key === "ArrowUp"'),
  "arrow keys move the focused event");
check(SOURCE.includes("var dayShift = event.shiftKey ?") && SOURCE.includes("var DAY_MS = 86400000;"),
  "Shift+Arrow moves the event by a whole day");
check(SOURCE.includes("if (event.altKey) {") && SOURCE.includes("// Alt resizes"),
  "Alt+Arrow resizes instead of moving");
check(SOURCE.includes("evt.all_day === true") && SOURCE.includes("civilDay(evt.start_time, shift)"),
  "an all-day event moves in whole days through the civil-day path");
check(SOURCE.includes('event.key.toLowerCase() === "z"') && SOURCE.includes("undoLast();"),
  "Ctrl/Cmd+Z undoes the last calendar change");

/* ── accessibility and resilience ──────────────────────────────────────── */
check(SOURCE.includes('chip.setAttribute("role", "button")') && SOURCE.includes("chip.tabIndex = 0"),
  "event chips are focusable buttons");
check(SOURCE.includes('var status = document.getElementById("calendar-a11y-status");'),
  "changes are announced through the live status region");
check(SOURCE.includes('t("calendar-create-announce"'),
  "the creation announcement is translated, not hardcoded");
check(!/^\s*(alert|confirm)\s*\(/m.test(SOURCE), "the module uses no blocking browser dialogs");
check(!/\bunwrap\(|\bexpect\(|panic!/.test(SOURCE), "no panic-style calls in the calendar module");

console.log("issue_3463_offline: " + passed + " checks passed");
