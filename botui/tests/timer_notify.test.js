"use strict";

/*
 * #3454 — timer completion notifications are opt-in. This harness pins the
 * contract instead of the old automatic delivery: nothing leaves the page
 * until the user enables "notify chat", one delivery happens when the composer
 * is up, and a bounded retry only runs after the chat app is opened.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SRC = path.join(__dirname, "..", "ui", "suite", "timer", "timer.js");
const OPT_IN_KEY = "gb-timer-notify-chat";

let passed = 0;
let failed = 0;

function assertEqual(actual, expected, label) {
  if (actual === expected) {
    passed += 1;
  } else {
    failed += 1;
    console.error("FAIL " + label + "\n  expected: " + JSON.stringify(expected) + "\n  actual:   " + JSON.stringify(actual));
  }
}

function assertTrue(cond, label) {
  if (cond) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

function makeEl(id) {
  return {
    id: id,
    textContent: "",
    dataset: {},
    style: {},
    classList: { add: function () {}, remove: function () {}, toggle: function () {} },
    addEventListener: function () {},
  };
}

function load(hasComposer, optIn, clock) {
  const now = clock || { at: Date.now() };
  const RealDate = Date;
  function FakeDate() {
    const args = Array.prototype.slice.call(arguments);
    return args.length ? new RealDate(args[0]) : new RealDate(now.at);
  }
  FakeDate.now = function () { return now.at; };
  const elements = {};
  ["timerDisplay", "timerStart", "timerReset", "timerLabel", "timerSessions"].forEach(function (id) {
    elements[id] = makeEl(id);
  });
  if (hasComposer) elements.messageInput = makeEl("messageInput");
  const sent = [];
  const events = [];
  const intervals = [];
  const sandbox = {
    window: {},
    document: {
      readyState: "loading",
      addEventListener: function () {},
      getElementById: function (id) { return elements[id] || null; },
      querySelector: function () { return null; },
      querySelectorAll: function () { return []; },
      title: "",
    },
    localStorage: {
      store: {},
      getItem: function (k) { return Object.prototype.hasOwnProperty.call(this.store, k) ? this.store[k] : null; },
      setItem: function (k, v) { this.store[k] = String(v); },
    },
    console: console,
    Math: Math,
    String: String,
    Number: Number,
    Date: FakeDate,
    setInterval: function (fn, ms) { intervals.push({ fn: fn, ms: ms }); return intervals.length; },
    clearInterval: function (id) { intervals[id - 1] = null; },
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
    CustomEvent: function (name, opts) { this.type = name; this.detail = (opts || {}).detail; },
    Notification: function () {},
  };
  sandbox.window = sandbox;
  sandbox.sendMessage = function (text) { sent.push(text); };
  sandbox.dispatchEvent = function (ev) { events.push(ev); };
  sandbox.openDeepLinkCalls = [];
  sandbox.openDeepLink = function (appId) { sandbox.openDeepLinkCalls.push(appId); };
  if (optIn) sandbox.localStorage.store[OPT_IN_KEY] = "true";
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SRC, "utf8"), sandbox, { filename: SRC });
  return { timer: sandbox.GBTimer, sent: sent, events: events, intervals: intervals, box: sandbox, elements: elements };
}

const quiet = load(true, false);
assertTrue(typeof quiet.timer.notify === "function", "notify is exposed on GBTimer");
assertEqual(quiet.timer.notify("[Timer] Focus finished (25 min)."), false,
  "notify reports no delivery without opt-in");
assertEqual(quiet.sent.length, 0, "nothing is sent by default");
assertEqual(quiet.events.length, 1, "a completion event is still dispatched");
assertEqual(quiet.events[0].type, "gb-timer-complete", "event name");
assertEqual(quiet.events[0].detail.delivered, false, "event reports no delivery");
assertEqual(quiet.events[0].detail.optIn, false, "event names the missing opt-in");
assertEqual(quiet.box.openDeepLinkCalls.length, 0, "no chat window is opened without opt-in");
assertEqual(quiet.intervals.length, 0, "no retry is scheduled without opt-in");

const open = load(true, true);
assertEqual(open.timer.notify("[Timer] Focus finished (25 min)."), true,
  "notify reports delivery when opt-in is on and the composer exists");
assertEqual(open.sent.length, 1, "the bot receives exactly one message");
assertTrue(String(open.sent[0]).indexOf("[Timer]") === 0, "the message is tagged as a timer event");
assertEqual(open.events.length, 1, "a gb-timer-complete event is dispatched");
assertEqual(open.events[0].detail.delivered, true, "event reports delivery");
assertEqual(open.box.openDeepLinkCalls.length, 0, "no chat window is opened when chat is up");
assertEqual(open.intervals.length, 0, "no retry is needed when the composer exists");

const closed = load(false, true);
assertEqual(closed.timer.notify("[Timer] Short Break finished (5 min)."), false,
  "notify reports no delivery while chat is closed");
assertEqual(closed.box.openDeepLinkCalls.length, 1, "the chat app is opened");
assertEqual(closed.box.openDeepLinkCalls[0], "chat", "the chat app is the one opened");
assertEqual(closed.intervals.length, 1, "one bounded retry is scheduled");
assertEqual(closed.sent.length, 0, "nothing is sent before the composer exists");

closed.intervals[0].fn();
assertEqual(closed.sent.length, 0, "a missing composer still does not send");

closed.elements.messageInput = makeEl("messageInput");
closed.intervals[0].fn();
assertEqual(closed.sent.length, 1, "the retry delivers once the composer exists");
assertEqual(closed.intervals[0], null, "the retry stops after one delivery");

let clears = 0;
const bounded = load(false, true);
const nativeClear = bounded.box.clearInterval;
bounded.box.clearInterval = function (id) { clears += 1; nativeClear(id); };
bounded.timer.notify("[Timer] Long Break finished (15 min).");
for (let i = 0; i < 25; i += 1) {
  if (bounded.intervals[0]) bounded.intervals[0].fn();
}
assertTrue(clears > 0, "a missing composer retry is bounded and cleared");

const clock = { at: Date.now() };
const run = load(true, true, clock);
run.timer.setMode(0, "Focus");
run.timer.start();
assertEqual(run.intervals.length, 1, "the countdown interval is armed");
clock.at += 25 * 60 * 1000;
run.intervals[0].fn();
assertEqual(run.sent.length, 1, "time's up notifies the bot once opt-in is on");
assertTrue(String(run.sent[0]).indexOf("Focus finished") > -1, "the label and duration travel with it");
assertEqual(run.box.document.getElementById("timerSessions").textContent, "1 session completed",
  "the session counter still works");

console.log((failed ? "FAILED " : "OK ") + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
