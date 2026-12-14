"use strict";
/* #3532 — shared day/hour strip: DST boundaries, non-whole-hour offsets and
 * explicit previous/next day markers. Run: node botui/tests/clock_shared_day_strip.test.js */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { spawnSync } = require("child_process");

const WANTED = "America/Sao_Paulo";
if (process.env.GB_CLOCK_LOCAL_TZ !== WANTED) {
  const child = spawnSync(process.execPath, [__filename], {
    stdio: "inherit",
    env: Object.assign({}, process.env, { TZ: WANTED, GB_CLOCK_LOCAL_TZ: WANTED }),
  });
  process.exit(child.status === null ? 1 : child.status);
}

let passed = 0;
let failed = 0;
function assertEqual(actual, expected, label) {
  if (actual === expected) passed += 1;
  else { failed += 1; console.error("FAIL " + label + "\n  expected: " + expected + "\n  actual:   " + actual); }
}
function assertTrue(cond, label) {
  if (cond) passed += 1;
  else { failed += 1; console.error("FAIL " + label); }
}

const SRC = path.join(__dirname, "..", "ui", "suite", "clock", "clock-shared.js");
const sandbox = { console: console };
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SRC, "utf8"), sandbox, { filename: SRC });
const H = sandbox.GBClockShared;
assertTrue(!!H, "GBClockShared is exposed");

const AT = new Date("2026-11-12T12:00:00Z");

// Non-whole-hour offset and the same instant in every zone.
assertEqual(H.offsetMinutes("Asia/Kolkata", AT), 330, "Kolkata is UTC+5:30");
assertEqual(H.offsetLabel(330), "GMT+5:30", "half-hour offset keeps its minutes");
assertEqual(H.offsetLabel(-180), "GMT-3", "Sao Paulo label");
const sao = H.strip("America/Sao_Paulo", AT);
const tokyo = H.strip("Asia/Tokyo", AT);
const auckland = H.strip("Pacific/Auckland", AT);
assertEqual(sao.time, "09:00", "Sao Paulo shows 09:00");
assertEqual(tokyo.time, "21:00", "Tokyo shows 21:00 for the same instant");
assertEqual(auckland.time, "01:00", "Auckland shows 01:00 on its next day");
assertEqual(sao.date, "2026-11-12", "Sao Paulo date");
assertEqual(auckland.date, "2026-11-13", "Auckland date rolls to the next day");
assertEqual(sao.delta, 0, "Sao Paulo is the reader's day");
assertEqual(auckland.delta, 1, "Auckland is marked as next day");
assertEqual(H.dayMarkerKey(auckland.delta), "clock-day-next", "next-day marker key");
assertEqual(H.dayMarkerKey(-1), "clock-day-previous", "previous-day marker key");
assertEqual(H.dayMarkerKey(0), "", "same day has no marker");

// 24 cells, the active cell is the zone's own local hour.
assertEqual(sao.cells.length, 24, "strip has 24 hour cells");
assertTrue(sao.cells.filter((cell) => cell.active).length === 1, "exactly one active hour");
assertEqual(sao.cells[9].active, true, "Sao Paulo active cell is hour 9");
assertEqual(tokyo.cells[21].active, true, "Tokyo active cell is hour 21");

// A daylight-saving boundary changes the offset without changing the instant.
assertEqual(H.offsetMinutes("America/New_York", new Date("2026-03-08T06:59:00Z")), -300,
  "New York is EST before the spring transition");
assertEqual(H.offsetMinutes("America/New_York", new Date("2026-03-08T07:00:00Z")), -240,
  "New York is EDT after the spring transition");
const nyBefore = H.strip("America/New_York", new Date("2026-03-08T06:30:00Z"));
const nyAfter = H.strip("America/New_York", new Date("2026-03-08T07:30:00Z"));
assertEqual(nyBefore.time, "01:30", "01:30 before the DST jump");
assertEqual(nyAfter.time, "03:30", "03:30 after the DST jump");

// Local cursor math follows the reader's own day.
assertEqual(H.formatLocalInput(AT), "2026-11-12T09:00", "local input formatting");
assertEqual(H.minutesSinceMidnight(AT), 540, "minutes since local midnight");
assertEqual(H.dayMinutes(AT), 1440, "a regular local day has 1440 minutes");

console.log((failed ? "FAILED " : "OK ") + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
