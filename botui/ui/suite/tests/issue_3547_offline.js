#!/usr/bin/env node
"use strict";
/*
 * #3547 — Timer focus/break transitions stay clear after a sleep or a reopen.
 *
 * Offline only: the real timer.js runs in a tiny VM with a controllable clock
 * and storage. No server, browser, network or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3547_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SRC = path.resolve(__dirname, "..", "timer", "timer.js");
const KEY = "gb-timer-state-v1";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS = ["timer-transition-complete", "timer-transition-away", "timer-ready-hint"];

function el(id) {
  return {
    id: id,
    textContent: "",
    hidden: false,
    checked: false,
    dataset: {},
    classList: { add: function () {}, remove: function () {}, toggle: function () {} },
    addEventListener: function () {},
  };
}

function boot(clock, saved) {
  const elements = {};
  [
    "timerDisplay", "timerStart", "timerPause", "timerResume", "timerLabel",
    "timerSessions", "timerPhase", "timerEnds", "timerNext",
    "timerModePrompt", "timerModePromptText",
  ].forEach(function (id) { elements[id] = el(id); });
  const store = Object.assign({}, saved || {});
  const intervals = [];
  const toasts = [];
  const notifications = [];
  const listeners = {};
  const RealDate = Date;
  function FakeDate() {
    const args = Array.prototype.slice.call(arguments);
    return args.length ? new RealDate(args[0]) : new RealDate(clock.at);
  }
  FakeDate.now = function () { return clock.at; };
  const sandbox = {
    console: console,
    Math: Math,
    String: String,
    Number: Number,
    JSON: JSON,
    Date: FakeDate,
    document: {
      readyState: "complete",
      hidden: false,
      title: "",
      addEventListener: function (type, handler) { listeners[type] = handler; },
      getElementById: function (id) { return elements[id] || null; },
      querySelector: function () { return null; },
      querySelectorAll: function () { return []; },
    },
    localStorage: {
      getItem: function (key) {
        return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
      },
      setItem: function (key, value) { store[key] = String(value); },
    },
    setInterval: function (fn) { intervals.push(fn); return intervals.length; },
    clearInterval: function (id) { if (id) intervals[id - 1] = null; },
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
    CustomEvent: function (name, init) { this.type = name; this.detail = (init || {}).detail; },
    Notification: function (title, init) { notifications.push((init || {}).body); },
    GBToasts: { show: function (title, body) { toasts.push(body); } },
    gbT: function (key, fallback, params) {
      let text = fallback == null ? key : String(fallback);
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    },
  };
  sandbox.window = sandbox;
  sandbox.top = sandbox;
  sandbox.dispatchEvent = function () {};
  sandbox.openDeepLink = function () {};
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SRC, "utf8"), sandbox, { filename: SRC });
  return {
    timer: sandbox.GBTimer,
    elements: elements,
    intervals: intervals,
    toasts: toasts,
    notifications: notifications,
    listeners: listeners,
    state: function () { return JSON.parse(store[KEY]); },
  };
}

function run() {
  // 1. A normal focus completion arms the break and announces the handoff.
  const clock = { at: 1700000000000 };
  const normal = boot(clock, {});
  normal.timer.setMode(25);
  normal.timer.start();
  clock.at += 25 * 60 * 1000;
  normal.intervals[0]();
  assert.strictEqual(normal.elements.timerDisplay.textContent, "05:00", "the break is armed at 05:00");
  assert.strictEqual(normal.elements.timerLabel.textContent, "Short Break", "the break label is shown");
  assert(normal.elements.timerPhase.textContent.indexOf("Focus complete") === 0,
    "the phase announces the completed focus interval");
  assert(normal.elements.timerPhase.textContent.indexOf("Short Break") > -1,
    "the phase names the ready break");
  assert.strictEqual(normal.elements.timerSessions.textContent, "1 session completed",
    "the completed focus interval is counted once");
  assert.strictEqual(normal.elements.timerStart.hidden, false, "Start is offered for the break");
  assert.strictEqual(normal.elements.timerPause.hidden, true, "nothing is running yet");
  assert(normal.toasts[0].indexOf("Short Break") > -1,
    "the toast names the ready phase");
  const state = normal.state();
  assert.strictEqual(state.modeMin, 5, "the next mode is persisted");
  assert.strictEqual(state.transition.fromMin, 25, "the transition keeps the finished mode");
  assert.strictEqual(state.transition.toMin, 5, "the transition keeps the ready mode");

  // 2. Sleep across the deadline completes once and explains the handoff.
  const slept = boot(clock, {
    [KEY]: JSON.stringify({
      totalSeconds: 1500, remaining: 900, running: true,
      endsAt: clock.at - 5000, sessions: 2, modeMin: 25,
    }),
  });
  assert(slept.elements.timerPhase.textContent.indexOf("while you were away") > -1,
    "a deadline crossed in sleep is described as away");
  assert(slept.elements.timerPhase.textContent.indexOf("Short Break") > -1,
    "the sleeping completion names the ready break");
  assert.strictEqual(slept.elements.timerSessions.textContent, "3 sessions completed",
    "the sleeping completion is counted exactly once");
  assert.strictEqual(slept.elements.timerDisplay.textContent, "05:00", "the break is armed");
  assert.strictEqual(slept.state().transition.away, true, "the away flag is persisted");
  if (slept.listeners.visibilitychange) slept.listeners.visibilitychange();
  assert.strictEqual(slept.state().sessions, 3, "returning to the tab does not double count");

  // 3. Reopening right after a completion restores the same announcement.
  const reopened = boot(clock, {
    [KEY]: JSON.stringify({
      totalSeconds: 300, remaining: 300, running: false, endsAt: null, sessions: 3, modeMin: 5,
      transition: { fromMin: 25, toMin: 5, at: clock.at - 30000, away: false },
    }),
  });
  assert(reopened.elements.timerPhase.textContent.indexOf("Focus complete") === 0,
    "the completed transition survives a reopen");
  assert.strictEqual(reopened.elements.timerSessions.textContent, "3 sessions completed",
    "reopening does not add a session");
  assert.strictEqual(reopened.elements.timerDisplay.textContent, "05:00", "the break stays armed");

  // 4. A legacy 00:00 state is explained instead of showing a stale zero.
  const legacy = boot(clock, {
    [KEY]: JSON.stringify({
      totalSeconds: 1500, remaining: 0, running: false, endsAt: null, sessions: 4, modeMin: 25,
    }),
  });
  assert(legacy.elements.timerPhase.textContent.indexOf("Focus complete") === 0,
    "a legacy zero names the finished focus interval");
  assert.strictEqual(legacy.elements.timerLabel.textContent, "Short Break",
    "a legacy zero arms the break instead of keeping focus");
  assert.strictEqual(legacy.elements.timerSessions.textContent, "4 sessions completed",
    "a legacy zero does not invent a new session");
  assert.strictEqual(legacy.elements.timerDisplay.textContent, "05:00", "the legacy zero shows the break");

  // 5. Starting the ready break clears the notice, then arms the long break.
  legacy.timer.start();
  assert.strictEqual(legacy.elements.timerPhase.textContent, "Active phase: Short Break",
    "starting the break replaces the transition notice");
  assert.strictEqual(legacy.state().transition, null, "starting clears the stored transition");
  clock.at += 5 * 60 * 1000;
  legacy.intervals[0]();
  assert(legacy.elements.timerPhase.textContent.indexOf("Short Break complete") === 0,
    "the break completion is announced");
  assert(legacy.elements.timerPhase.textContent.indexOf("Long Break") > -1,
    "the break completion arms the long break");
  assert.strictEqual(legacy.state().sessions, 5, "the break completion is counted");

  // 6. Destroy saves a running session so the lifecycle keeps working.
  const closed = boot(clock, {});
  closed.timer.start();
  closed.timer.destroy();
  assert.strictEqual(closed.state().running, true, "destroy persists the running deadline");
  assert.strictEqual(closed.intervals[0], null, "destroy stops the interval");

  // 7. Every locale carries the new transition keys with both placeholders.
  LOCALES.forEach(function (locale) {
    const catalog = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, "apps.ftl"), "utf8");
    NEW_KEYS.forEach(function (key) {
      assert(catalog.indexOf("\n" + key + " =") > -1, locale + " is missing " + key);
    });
    assert(catalog.indexOf("timer-transition-complete = {from}") > -1, locale + " keeps {from}");
    assert(catalog.indexOf("timer-transition-away = {from}") > -1, locale + " keeps the away source");
    assert(catalog.indexOf("{to}") > -1, locale + " keeps {to}");
  });
  console.log("issue_3547_offline: all checks passed");
}

try {
  run();
} catch (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
}
