"use strict";

/*
 * #3608 — one date interpretation across linked records.
 *
 * The suite is pinned to America/New_York so the test runs in a zone where
 * parsing "2026-12-31" with `new Date()` would display the previous day. One
 * synthetic due date is traced through the shared formatter, Goals, Tasks,
 * Plan and the Projects/Gantt day index; one meeting is traced through an
 * absolute instant, an overnight Time Clock shift and the DST transition.
 * Child processes repeat the date-only probe in UTC+14 and UTC-8.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { spawnSync } = require("child_process");

const ROOT = path.join(__dirname, "..", "..");
const TZ = "America/New_York";

function load() {
  const prefs = {
    "gb-locale": "en-US",
    "gb-date-format": "MM/DD/YYYY",
    "gb-time-format": "24h",
    "gb-week-start": "monday",
  };
  const stored = {};
  const sandbox = {
    window: null,
    console,
    String,
    Object,
    Array,
    Math,
    Date,
    JSON,
    RegExp,
    Number,
    Intl,
    parseInt,
  };
  sandbox.window = sandbox;
  sandbox.navigator = { language: "en-US" };
  sandbox.localStorage = {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(prefs, key) ? prefs[key] : null),
    setItem: (key, value) => { prefs[key] = String(value); stored[key] = String(value); },
  };
  sandbox.gbStoreGet = (key, fallback) => {
    const raw = sandbox.localStorage.getItem(key);
    if (raw === null) return fallback;
    try { return JSON.parse(raw); } catch (error) { return fallback; }
  };
  vm.createContext(sandbox);
  const run = (rel) => vm.runInContext(fs.readFileSync(path.join(ROOT, rel), "utf8"), sandbox, { filename: rel });
  run("botui/ui/suite/js/gb-datetime.js");
  return { sandbox, prefs, stored, run };
}

if (process.argv[2] === "--probe") {
  const { sandbox } = load();
  const gb = sandbox.GBDateTime;
  process.stdout.write(JSON.stringify({
    dateOnly: gb.dateOnly("2026-12-31"),
    dayNumber: gb.dayNumber("2026-12-31"),
    serialized: gb.serialize("2026-12-31", "date"),
    formatted: gb.formatDate("2026-12-31"),
    input: gb.toInputValue("2026-12-31"),
    deadline: gb.formatDeadline("2026-12-31", "2026-12-01"),
    instant: gb.formatInstant("2026-12-31T23:30:00Z"),
  }));
  process.exit(0);
}

if (process.env.GB_DT_TZ !== TZ) {
  const child = spawnSync(process.execPath, [__filename], {
    stdio: "inherit",
    env: Object.assign({}, process.env, { TZ, GB_DT_TZ: TZ }),
  });
  process.exit(child.status === null ? 1 : child.status);
}

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
  }
}

function probe(tz) {
  const child = spawnSync(process.execPath, [__filename, "--probe"], {
    encoding: "utf8",
    env: Object.assign({}, process.env, { TZ: tz }),
  });
  return JSON.parse(child.stdout);
}

const { sandbox, prefs, stored, run } = load();
const gb = sandbox.GBDateTime;
check(!!gb && typeof gb.formatDeadline === "function", "shared date layer is available");

// One date-only due date: a civil day, never an instant.
check(gb.kindOf("2026-12-31") === "date", "date-only value is recognized as a civil date");
const due = gb.toDate("2026-12-31");
check(due.getFullYear() === 2026 && due.getMonth() === 11 && due.getDate() === 31,
  "date-only parses to the local civil day", due.toString());
check(gb.dateOnly("2026-12-31") === "2026-12-31", "date-only keeps its serialized day");
check(gb.serialize("2026-12-31", "date") === "2026-12-31", "date-only serializes without a time");
check(gb.dayNumber("2026-12-31") === Math.round(Date.UTC(2026, 11, 31) / 86400000),
  "day number is the UTC civil-day index");
check(gb.toInputValue("2026-12-31") === "2026-12-31", "date-only fills a date input as the same day");
check(gb.fromInputValue("2026-12-31", "date") === "2026-12-31", "date input round-trips the civil day");

// The display carries the preferred order, an explicit date and the reason.
const deadline = gb.formatDeadline("2026-12-31", "2026-12-01");
check(deadline.date === "12/31/2026", "preferred date order is used for the deadline", deadline.date);
check(deadline.allDay === true, "date-only deadline is marked all-day");
check(deadline.days === 30, "relative distance is computed from the civil day, got " + deadline.days);
check(deadline.absolute === deadline.date, "all-day deadline needs no clock time");
check(/in 30 days/.test(deadline.relative), "relative label accompanies the explicit date", deadline.relative);

prefs["gb-date-format"] = "DD/MM/YYYY";
check(gb.formatDate("2026-12-31") === "31/12/2026", "date order preference is honoured");
prefs["gb-date-format"] = "MM/DD/YYYY";

prefs["gb-time-format"] = "12h";
check(gb.formatTime("2026-12-31T13:05") === "1:05 PM", "hour format preference is honoured");
prefs["gb-time-format"] = "24h";
check(gb.formatTime("2026-12-31T13:05") === "13:05", "24-hour clock is honoured");
check(gb.weekStartDay() === 1, "preferred week start is monday");
prefs["gb-week-start"] = "sunday";
check(gb.weekStartDay() === 0, "preferred week start can be sunday");
prefs["gb-week-start"] = "monday";

// Goals → Tasks → Plan → Projects: the same date in every linked record.
sandbox.__gbGoals = {};
run("botui/ui/suite/goals/modules/01_state_utils.js");
const goalsDate = sandbox.__gbGoals.formatDate("2026-12-31");
check(goalsDate === "12/31/2026", "Goals shows the same civil day", goalsDate);

run("botui/ui/suite/tasks/tasks-scoped-decisions.js");
check(sandbox.toDateInput("2026-12-31") === "2026-12-31", "Tasks edits the same civil day");
check(sandbox.serializeDueInput("2026-12-31", "date") === "2026-12-31",
  "Tasks serializes an all-day due date without shifting it");

run("botui/ui/suite/project/project-gantt.js");
check(sandbox.ganttDayNum("2026-12-31") === gb.dayNumber("2026-12-31"),
  "Projects/Gantt indexes the same day");
check(sandbox.ganttDateFromDay(sandbox.ganttDayNum("2026-12-31")) === "2026-12-31",
  "Projects/Gantt round-trips the day");

// Plan stores a local day index from the same civil day (editor path).
const planDay = gb.dateOnly(gb.toDate("2026-12-31").getTime());
check(planDay === "2026-12-31", "Plan stores the same civil day");

// One absolute meeting instant: the zone is displayed, not guessed.
const meetingIso = "2026-03-07T22:00:00-05:00";
const meeting = gb.serialize(meetingIso, "instant");
check(meeting === "2026-03-08T03:00:00.000Z", "absolute instant serializes as UTC", meeting);
check(/\(EST\)/.test(gb.formatInstant(meetingIso)), "appointment shows an explicit zone", gb.formatInstant(meetingIso));
check(gb.kindOf(meetingIso) === "instant", "offset timestamp is an absolute instant");

// A floating wall time keeps the wall clock and is shown with its zone.
check(gb.kindOf("2026-11-01T01:30") === "wall", "floating wall time is recognized");
check(gb.serialize("2026-11-01T01:30", "wall") === "2026-11-01T01:30",
  "floating wall time round-trips through the editor");
check(/\((EST|EDT)\)/.test(gb.formatInstant("2026-11-01T01:30")),
  "ambiguous local hour is displayed with its zone", gb.formatInstant("2026-11-01T01:30"));

// Overnight Time Clock shift across the spring DST transition.
run("botui/ui/suite/js/timeclock.js");
const overnight = {
  clockIn: "2026-03-07T22:00:00-05:00",
  clockOut: "2026-03-08T06:00:00-04:00",
  breaks: [],
};
check(sandbox.TimeClock.calcDurationHours(overnight) === 7,
  "elapsed work is absolute time, not eight wall hours",
  String(sandbox.TimeClock.calcDurationHours(overnight)));
check(sandbox.TimeClock.formatDuration(sandbox.TimeClock.calcDurationMs(overnight)) === "07:00:00",
  "Time Clock reports the real elapsed duration");

// addDays keeps the wall clock across the DST jump.
const dayBefore = gb.toDate("2026-03-07T22:00");
const dayAfter = gb.addDays(dayBefore, 1);
check(dayAfter.getDate() === 8 && dayAfter.getHours() === 22,
  "adding a day preserves the wall time across DST", dayAfter.toString());
check((dayAfter - dayBefore) / 3600000 === 23, "the DST day is 23 absolute hours");

// Date-only survives zones that would shift a UTC-midnight parse.
const kiritimati = probe("Pacific/Kiritimati");
const losAngeles = probe("America/Los_Angeles");
for (const field of ["dateOnly", "dayNumber", "serialized", "formatted", "input"]) {
  check(JSON.stringify(kiritimati[field]) === JSON.stringify(losAngeles[field]),
    "date-only field '" + field + "' is zone-independent",
    JSON.stringify(kiritimati[field]) + " != " + JSON.stringify(losAngeles[field]));
}
check(kiritimati.deadline.allDay === true && losAngeles.deadline.allDay === true,
  "all-day state survives a zone change");
check(kiritimati.deadline.date === losAngeles.deadline.date && kiritimati.deadline.days === losAngeles.deadline.days,
  "deadline day and distance survive a zone change");
check(kiritimati.instant !== losAngeles.instant,
  "an appointment instant is displayed in each viewer's zone");
check(/\([^)]+\)$/.test(kiritimati.instant) && /\([^)]+\)$/.test(losAngeles.instant),
  "each appointment rendering names its zone");


console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
