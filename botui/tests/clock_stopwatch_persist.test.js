"use strict";

/*
 * #3532 — the Clock stopwatch must round-trip across close/reopen.
 * The durable anchor is the segment start timestamp, so the elapsed value
 * keeps advancing while the window is closed. The record is keyed by the
 * session-isolation scope, so an identity switch cannot inherit it.
 *
 * Run: node botui/tests/clock_stopwatch_persist.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const CLOCK_MODES = path.join(
  __dirname, "..", "ui", "suite", "clock", "clock-modes.js",
);
const ISOLATION = path.join(
  __dirname, "..", "ui", "suite", "js", "session-isolation.js",
);

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed += 1;
  } else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

function checkEqual(actual, expected, label) {
  if (actual === expected) {
    passed += 1;
  } else {
    failed += 1;
    console.error("FAIL " + label + "\n  expected: " + JSON.stringify(expected) +
      "\n  actual:   " + JSON.stringify(actual));
  }
}

class MemoryStorage {
  constructor(initial) {
    this.data = Object.assign({}, initial || {});
  }
  get length() {
    return Object.keys(this.data).length;
  }
  key(index) {
    return Object.keys(this.data)[index] || null;
  }
  getItem(key) {
    return Object.prototype.hasOwnProperty.call(this.data, key)
      ? this.data[key]
      : null;
  }
  setItem(key, value) {
    this.data[key] = String(value);
  }
  removeItem(key) {
    delete this.data[key];
  }
}

function makeEl(id) {
  return {
    id: id,
    textContent: "",
    innerHTML: "",
    children: [],
    listeners: {},
    addEventListener: function (type, fn) {
      this.listeners[type] = fn;
    },
    click: function () {
      if (typeof this.listeners.click === "function") this.listeners.click();
    },
    appendChild: function (child) {
      this.children.push(child);
      return child;
    },
    insertBefore: function (child) {
      this.children.unshift(child);
      return child;
    },
    get firstChild() {
      return this.children[0] || null;
    },
  };
}

function makeRoot() {
  const elements = {
    "#gb-clock-sw-display": makeEl("gb-clock-sw-display"),
    "#gb-clock-sw-start": makeEl("gb-clock-sw-start"),
    "#gb-clock-sw-lap": makeEl("gb-clock-sw-lap"),
    "#gb-clock-sw-reset": makeEl("gb-clock-sw-reset"),
    "#gb-clock-sw-laps": makeEl("gb-clock-sw-laps"),
  };
  return {
    elements: elements,
    root: {
      id: "gb-clock-root",
      querySelector: function (selector) {
        return elements[selector] || null;
      },
    },
  };
}

function openClock(clock, localStore, user, options) {
  const opts = options || {};
  const view = makeRoot();
  const elements = view.elements;
  let activeRoot = view.root;
  const documentStub = {
    readyState: "complete",
    currentScript: null,
    getElementById: function (id) {
      return id === "gb-clock-root" ? activeRoot : null;
    },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function (tag) { return makeEl(tag); },
    addEventListener: function () {},
  };
  const intervals = new Map();
  let nextInterval = 1;
  const RealDate = Date;
  function FakeDate(value) {
    return new RealDate(value === undefined ? clock.now : value);
  }
  FakeDate.now = function () { return clock.now; };
  FakeDate.parse = RealDate.parse;
  FakeDate.UTC = RealDate.UTC;

  const sandbox = {
    console: console,
    localStorage: localStore,
    sessionStorage: new MemoryStorage(),
    document: documentStub,
    Date: FakeDate,
    Math: Math,
    String: String,
    Number: Number,
    setInterval: function (fn) {
      const id = nextInterval++;
      intervals.set(id, fn);
      return id;
    },
    clearInterval: function (id) {
      intervals.delete(id);
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(ISOLATION, "utf8"), sandbox, {
    filename: ISOLATION,
  });
  if (!opts.keepIdentity) sandbox.GBSessionIsolation.applyIdentity(user);
  vm.runInContext(fs.readFileSync(CLOCK_MODES, "utf8"), sandbox, {
    filename: CLOCK_MODES,
  });
  const app = sandbox.GBClockApp;
  const stopwatch = app.stopwatch;
  stopwatch.bind(activeRoot);
  return {
    sandbox: sandbox,
    iso: sandbox.GBSessionIsolation,
    app: app,
    stopwatch: stopwatch,
    elements: elements,
    intervals: intervals,
    tick: function () {
      Array.from(intervals.values()).forEach(function (fn) { fn(); });
    },
    rebind: function () {
      const next = makeRoot();
      activeRoot = next.root;
      stopwatch.bind(next.root);
      return next;
    },
    start: function () { elements["#gb-clock-sw-start"].click(); },
    reset: function () { elements["#gb-clock-sw-reset"].click(); },
    display: function () { return elements["#gb-clock-sw-display"].textContent; },
    button: function () { return elements["#gb-clock-sw-start"].textContent; },
  };
}

const A = { id: "u1", org_id: "o1" };
const B = { id: "u2", org_id: "o1" };
const A_KEY = "gb-clock-stopwatch:o1|u1";

// 1. A running stopwatch keeps counting across close/reopen. The saved start
// timestamp is the anchor, so the closed interval is not lost.
{
  const clock = { now: 1700000000000 };
  const local = new MemoryStorage();
  const first = openClock(clock, local, A);
  checkEqual(first.display(), "00:00.0", "a fresh stopwatch starts at zero");
  first.start();
  clock.now += 1600;
  first.tick();
  checkEqual(first.display(), "00:01.6", "the stopwatch paints tenths while running");
  checkEqual(first.button(), "Pause", "the running stopwatch offers Pause");

  first.stopwatch.destroy();
  check(local.getItem(A_KEY) !== null, "closing the window persists the stopwatch");
  clock.now += 4400;
  const reopened = openClock(clock, local, A);
  checkEqual(reopened.display(), "00:06.0",
    "reopening continues from the start timestamp, not the close value");
  checkEqual(reopened.button(), "Pause", "a running stopwatch restores as running");
  check(reopened.intervals.size === 1, "the paint interval is re-armed");
}

// 1b. Closing and reopening the app window in the same desktop page rebinds
// the shared module; it must restore from the durable record too.
{
  const clock = { now: 1700000000000 };
  const local = new MemoryStorage();
  const first = openClock(clock, local, A);
  first.start();
  clock.now += 1600;
  first.tick();
  first.stopwatch.destroy();
  clock.now += 4400;
  const reopened = first.rebind();
  checkEqual(reopened.elements["#gb-clock-sw-display"].textContent, "00:06.0",
    "a same-page reopen restores the elapsed value");
  checkEqual(reopened.elements["#gb-clock-sw-start"].textContent, "Pause",
    "a same-page reopen restores the running label");
  check(first.intervals.size === 1, "a same-page reopen arms one paint interval");
}

// 2. Pause persists the accumulated value and does not keep counting while the
// window is closed. Start resumes from that value.
{
  const clock = { now: 1700000000000 };
  const local = new MemoryStorage();
  const first = openClock(clock, local, A);
  first.start();
  clock.now += 2100;
  first.start();
  checkEqual(first.display(), "00:02.1", "pausing keeps the elapsed value");
  checkEqual(first.button(), "Start", "a paused stopwatch offers Start");

  clock.now += 5000;
  const reopened = openClock(clock, local, A);
  checkEqual(reopened.display(), "00:02.1",
    "a paused stopwatch does not advance while closed");
  checkEqual(reopened.button(), "Start", "a paused stopwatch restores as paused");
  check(reopened.intervals.size === 0, "a paused stopwatch arms no paint interval");

  reopened.start();
  clock.now += 900;
  reopened.tick();
  checkEqual(reopened.display(), "00:03.0", "resuming adds to the accumulated value");
}

// 3. Reset clears the durable record; a later reopen stays at zero.
{
  const clock = { now: 1700000000000 };
  const local = new MemoryStorage();
  const first = openClock(clock, local, A);
  first.start();
  clock.now += 1500;
  first.tick();
  first.reset();
  checkEqual(first.display(), "00:00.0", "reset clears the visible elapsed value");
  check(local.getItem(A_KEY) === null, "reset removes the persisted record");
  clock.now += 4000;
  const reopened = openClock(clock, local, A);
  checkEqual(reopened.display(), "00:00.0", "reset survives close/reopen");
  checkEqual(reopened.button(), "Start", "reset restores the Start label");
}

// 4. The record is per identity. Switching users purges A's stopwatch, and a
// leftover record under A's scope is never read for B.
{
  const clock = { now: 1700000000000 };
  const local = new MemoryStorage();
  const first = openClock(clock, local, A);
  first.start();
  clock.now += 1800;
  first.tick();
  first.stopwatch.destroy();

  const second = openClock(clock, local, B);
  checkEqual(second.display(), "00:00.0",
    "identity B does not inherit identity A's stopwatch");
  check(local.getItem(A_KEY) === null,
    "the identity switch purges the previous user's stopwatch record");
  check(second.intervals.size === 0, "no interval is armed for the new identity");

  local.setItem(A_KEY, JSON.stringify({
    running: true,
    startedAt: clock.now - 5000,
    accumulated: 0,
    s: "o1|u1",
  }));
  const third = openClock(clock, local, B);
  checkEqual(third.display(), "00:00.0",
    "a record scoped to another identity is never restored");
  check(local.getItem(A_KEY) !== null,
    "the scoped lookup, not deletion alone, protects the record");
}

// 5. A stale writer from the previous identity cannot recreate its stopwatch
// under the new account's key after the switch.
{
  const clock = { now: 1700000000000 };
  const local = new MemoryStorage();
  const tabA = openClock(clock, local, A);
  tabA.start();
  clock.now += 1200;
  tabA.tick();

  const tabB = openClock(clock, local, B);
  checkEqual(tabB.display(), "00:00.0", "identity B starts clean");
  tabA.stopwatch.destroy();
  check(local.getItem("gb-clock-stopwatch:o1|u2") === null,
    "the stale identity A writer cannot create a record for B");
  const reopened = openClock(clock, local, B);
  checkEqual(reopened.display(), "00:00.0",
    "a late write from the old identity is not inherited");
}

// Static wiring: the module owns a scoped key and isolation lists the prefix.
{
  const clockSource = fs.readFileSync(CLOCK_MODES, "utf8");
  const isolationSource = fs.readFileSync(ISOLATION, "utf8");
  check(clockSource.indexOf("STOPWATCH_KEY") !== -1,
    "clock-modes owns the stopwatch storage key");
  check(clockSource.indexOf("startedAt") !== -1,
    "clock-modes persists a start timestamp");
  check(clockSource.indexOf("stopwatchScope") !== -1,
    "clock-modes scopes the record to the current identity");
  check(isolationSource.indexOf('"gb-clock-stopwatch:"') !== -1,
    "session-isolation lists the stopwatch prefix");
}

console.log(
  "clock_stopwatch_persist: " + (failed === 0 ? "ALL PASS" : failed + " FAILED") +
  " (" + passed + " passed, " + failed + " failed)",
);
process.exit(failed === 0 ? 0 : 1);
