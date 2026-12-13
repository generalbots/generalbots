#!/usr/bin/env node
"use strict";

// #3510 — offline regression for the Calendar shared free-slot search and the
// drag-time conflict preview:
//   1. the local overlap scan (the part that runs on every pointermove),
//   2. all-day events block their whole civil day,
//   3. the free-slot request clamps the same fields the server clamps,
//   4. the searched window follows the view on screen.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

function element() {
  return {
    id: "",
    textContent: "",
    innerHTML: "",
    hidden: false,
    dataset: {},
    classList: { add() {}, remove() {}, toggle() {} },
    addEventListener() {},
    appendChild() {},
    remove() {},
    setAttribute() {},
    removeAttribute() {},
    querySelectorAll() { return []; },
    focus() {},
  };
}

const sandbox = {
  window: {},
  document: {
    readyState: "complete",
    activeElement: { tagName: "BODY" },
    getElementById: () => null,
    querySelectorAll: () => [],
    addEventListener: () => {},
    createElement: () => element(),
    elementFromPoint: () => null,
  },
  console,
  Promise,
  Object,
  Array,
  String,
  JSON,
  Date,
  Math,
  Number,
  isFinite,
  encodeURIComponent,
};
sandbox.window.localStorage = { getItem: () => null, setItem: () => {} };
sandbox.window.document = sandbox.document;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);

function load(file) {
  vm.runInContext(
    fs.readFileSync(path.join(__dirname, "..", "modules", file), "utf8"),
    sandbox,
    { filename: file }
  );
}

load("09_conflict_preview.js");
load("09_free_slots.js");

const conflicts = sandbox.window.CalendarConflicts;
const freeSlots = sandbox.window.CalendarFreeSlots;
assert(conflicts, "the module must expose CalendarConflicts");
assert(freeSlots, "the module must expose CalendarFreeSlots");

const events = [
  { id: "a", title: "Standup", start_time: "2026-12-16T09:00:00", end_time: "2026-12-16T10:00:00" },
  { id: "b", title: "Review", start_time: "2026-12-16T10:00:00", end_time: "2026-12-16T11:00:00" },
  { id: "c", title: "Far", start_time: "2026-12-16T14:00:00", end_time: "2026-12-16T15:00:00" },
  { id: "d", title: "Offsite", start_time: "2026-12-17T00:00:00.000Z", end_time: "2026-12-17T00:00:00.000Z", all_day: true },
];

const hit = conflicts.findLocal(events, "2026-12-16T09:30:00", "2026-12-16T10:30:00", null);
assert.strictEqual(hit.map((evt) => evt.id).join(","), "a,b", "both touching events are previewed");

const moved = conflicts.findLocal(events, "2026-12-16T09:30:00", "2026-12-16T10:30:00", "a");
assert.strictEqual(moved.map((evt) => evt.id).join(","), "b", "the event being moved never conflicts with itself");

assert.strictEqual(conflicts.findLocal(events, "2026-12-16T11:00:00", "2026-12-16T12:00:00", null).length, 0,
  "back-to-back events are not a conflict");
assert.strictEqual(conflicts.overlaps("2026-12-16T10:00:00", "2026-12-16T11:00:00",
  { start_time: "2026-12-16T11:00:00", end_time: "2026-12-16T12:00:00" }), false,
  "an interval that only touches the boundary is free");
assert.strictEqual(conflicts.overlaps("2026-12-16T09:00:00", "2026-12-16T09:00:00",
  { start_time: "2026-12-16T09:00:00", end_time: "2026-12-16T10:00:00" }), false,
  "an empty preview window has no conflict");

const allDay = conflicts.findLocal([events[3]], "2026-12-17T08:00:00", "2026-12-17T09:00:00", null);
assert.strictEqual(allDay.length, 1, "an all-day event blocks that civil day");
assert.strictEqual(conflicts.findLocal([events[3]], "2026-12-18T08:00:00", "2026-12-18T09:00:00", null).length, 0,
  "an all-day event does not block the next day");

const request = freeSlots.buildRequest(
  { start: new Date("2026-12-13T00:00:00Z"), end: new Date("2026-12-20T00:00:00Z") },
  { duration: 0, dayStart: 1500, dayEnd: -5, calendarIds: ["one", "two"], buffer: 99999 }
);
assert.strictEqual(request.duration_minutes, 1, "duration is clamped to at least a minute");
assert.strictEqual(request.day_start_minute, 1439, "the earliest minute stays inside the day");
assert.strictEqual(request.day_end_minute, 1440, "an inverted work window is repaired");
assert.strictEqual(request.buffer_minutes, 1440, "the buffer is capped to a day");
assert.strictEqual(request.calendar_ids.join(","), "one,two", "selected calendars are forwarded");
assert.strictEqual(request.window_start, "2026-12-13T00:00:00.000Z", "the window is sent as an instant");
assert.strictEqual(request.timezone_offset_minutes, -new Date("2026-12-13T00:00:00Z").getTimezoneOffset(),
  "the caller's clock offset travels with the window");
assert.strictEqual(request.max_slots, 20, "the server never receives an unbounded slot count");

const wide = freeSlots.buildRequest(
  { start: new Date("2026-12-13T00:00:00Z"), end: new Date("2026-12-20T00:00:00Z") },
  { duration: 9000, dayStart: 540, dayEnd: 1080 }
);
assert.strictEqual(wide.duration_minutes, 1440, "duration is clamped to a day");
assert.strictEqual(wide.calendar_ids.length, 0, "no selection means every calendar in scope");

assert.strictEqual(freeSlots.minutesFromInput("09:30"), 570);
assert.strictEqual(freeSlots.minutesFromInput("18:00"), 1080);
assert.strictEqual(freeSlots.minutesFromInput("nope"), null);

const week = freeSlots.visibleRange(
  { currentView: "week", selectedDate: new Date(2026, 11, 16), currentDate: new Date(2026, 11, 16) },
  { getWeekStart: () => new Date(2026, 11, 13) }
);
assert.strictEqual(week.start.getDate(), 13, "a week search starts on the displayed week start");
assert.strictEqual(week.end.getDate(), 20, "and covers seven days");

const day = freeSlots.visibleRange(
  { currentView: "day", selectedDate: new Date(2026, 11, 16), currentDate: new Date(2026, 11, 16) },
  {}
);
assert.strictEqual(day.start.getHours(), 0, "a day search starts at midnight");
assert.strictEqual(day.end.getDate(), 17, "and ends on the next day");

const month = freeSlots.visibleRange(
  { currentView: "month", selectedDate: new Date(2026, 11, 16), currentDate: new Date(2026, 11, 16) },
  {}
);
assert.strictEqual(month.start.getMonth(), 11, "a month search starts in the displayed month");
assert.strictEqual(month.start.getDate(), 1);
assert.strictEqual(month.end.getMonth(), 0, "and ends on the first day of the next month");
assert.strictEqual(month.end.getFullYear(), 2027);

const label = freeSlots.formatSlot({ start: "2026-12-16T09:00:00Z", end: "2026-12-16T10:00:00Z" });
assert(label.includes("–"), "a slot is rendered as a time range:" + label);

console.log("PASS calendar-free-slots: 22 assertions");
