"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

// Exercise the app's navigation and event request without a signed-in account.
const window = {};
let request;
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "..", "calendar.js"), "utf8"), {
  window,
  document: { getElementById: () => null },
  fetch: async url => {
    request = new URL(url, "https://localhost");
    return { ok: true, json: async () => [] };
  },
});

const state = window.__calCS;
state.currentView = "month";
for (const [year, month, day, direction, expected] of [
  [2026, 12, 12, 1, [2027, 1, 12]],
  [2027, 1, 31, 1, [2027, 2, 28]],
  [2028, 3, 31, -1, [2028, 2, 29]],
  [2027, 1, 1, -1, [2026, 12, 1]],
]) {
  state.currentDate = new Date(year, month - 1, day);
  state.selectedDate = new Date(state.currentDate);
  window.CalendarModule.navigate(direction);
  for (const date of [state.selectedDate, state.currentDate]) {
    assert.deepEqual([date.getFullYear(), date.getMonth() + 1, date.getDate()], expected);
  }
  // Month view requests a buffer of one month on each side.
  assert.equal(request.searchParams.get("start"), new Date(expected[0], expected[1] - 2, 1).toISOString());
}
console.log("Month navigation passed year rollover, short month and leap year checks.");
