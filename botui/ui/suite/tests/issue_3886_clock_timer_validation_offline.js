#!/usr/bin/env node
"use strict";

/*
 * #3886 — Clock timer read "10 seconds" ("1e1") as 1 second and accepted
 * negative or out-of-range values without validation.
 *
 * Boots the shipped clock-modes.js in a Node vm with a minimal DOM so the
 * test controls the timer inputs and inspects the preview, inline error,
 * focus target and running state.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3886_clock_timer_validation_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODES = fs.readFileSync(path.join(SUITE, "clock", "clock-modes.js"), "utf8");
const HTML = fs.readFileSync(path.join(SUITE, "clock", "clock.html"), "utf8");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function makeElement(id, value) {
  const listeners = {};
  const attrs = {};
  const classes = new Set();
  return {
    id: id,
    value: value === undefined ? "" : String(value),
    textContent: "",
    innerHTML: "",
    hidden: false,
    disabled: false,
    focused: false,
    style: {},
    classList: {
      add: (name) => classes.add(name),
      remove: (name) => classes.delete(name),
      toggle: (name, on) => { if (on) classes.add(name); else classes.delete(name); },
      contains: (name) => classes.has(name),
    },
    setAttribute: (name, val) => { attrs[name] = String(val); },
    getAttribute: (name) => (Object.prototype.hasOwnProperty.call(attrs, name) ? attrs[name] : null),
    addEventListener: (type, fn) => { (listeners[type] || (listeners[type] = [])).push(fn); },
    dispatch: (type) => { (listeners[type] || []).forEach((fn) => fn({ type: type })); },
    focus: function () { this.focused = true; },
  };
}

function boot() {
  const root = makeElement("gb-clock-root", "");
  const min = makeElement("gb-clock-t-min", "5");
  const sec = makeElement("gb-clock-t-sec", "0");
  const display = makeElement("gb-clock-t-display", "");
  const fill = makeElement("gb-clock-t-fill", "");
  const error = makeElement("gb-clock-t-error", "");
  const start = makeElement("gb-clock-t-start", "");
  const reset = makeElement("gb-clock-t-reset", "");
  error.hidden = true;
  const bySelector = {
    "#gb-clock-t-min": min,
    "#gb-clock-t-sec": sec,
    "#gb-clock-t-display": display,
    "#gb-clock-t-fill": fill,
    "#gb-clock-t-error": error,
    "#gb-clock-t-start": start,
    "#gb-clock-t-reset": reset,
  };
  const document = {
    getElementById: (id) => (id === "gb-clock-root" ? root : null),
    currentScript: null,
    hidden: false,
    addEventListener: () => {},
  };
  root.querySelector = (selector) => bySelector[selector] || null;
  const sandbox = {
    console: console,
    document: document,
    Math: Math,
    Number: Number,
    String: String,
    Date: Date,
    Promise: Promise,
    setInterval: () => 1,
    clearInterval: () => {},
    setTimeout: () => 1,
    clearTimeout: () => {},
    window: null,
  };
  sandbox.window = sandbox;
  sandbox.window.gbT = (key, fallback) => (fallback === undefined ? key : fallback);
  vm.createContext(sandbox);
  vm.runInContext(MODES, sandbox, { filename: "clock-modes.js" });
  sandbox.GBClockApp.timer.bind(root);
  return { sandbox, min, sec, display, fill, error, start, reset, timer: sandbox.GBClockApp.timer };
}

function setInputs(ctx, minutes, seconds) {
  ctx.min.value = minutes;
  ctx.sec.value = seconds;
  ctx.min.dispatch("input");
}

function main() {
  check(/id="gb-clock-t-error"[^>]*role="alert"[^>]*aria-live="assertive"/.test(HTML),
    "the timer ships an assertive inline error region");

  let ctx = boot();
  check(ctx.display.textContent === "05:00", "the default 5 minutes previews as 05:00");

  setInputs(ctx, "0", "1e1");
  check(ctx.display.textContent === "--:--", "1e1 is rejected instead of previewing 10 seconds as 1");
  check(ctx.error.hidden === false && ctx.error.textContent.length > 0, "1e1 shows an inline explanation");
  check(ctx.sec.getAttribute("aria-invalid") === "true", "the invalid seconds field is marked");
  ctx.start.dispatch("click");
  check(ctx.timer.running === false && ctx.timer.totalMs === 0, "an invalid duration cannot start");

  setInputs(ctx, "2", "-30");
  check(ctx.display.textContent === "--:--", "negative seconds do not preview a usable duration");
  check(ctx.sec.getAttribute("aria-invalid") === "true", "negative seconds mark the seconds field");
  ctx.start.dispatch("click");
  check(ctx.timer.running === false, "negative seconds cannot start");
  check(ctx.sec.focused === true, "starting an invalid timer focuses the invalid field");
  check(/between 0 and 59/.test(ctx.error.textContent), "the seconds range error explains the valid range");

  setInputs(ctx, "1.5", "0");
  check(ctx.display.textContent === "--:--", "fractional minutes are rejected");
  check(ctx.min.getAttribute("aria-invalid") === "true", "fractional minutes mark the minutes field");

  setInputs(ctx, "0", "90");
  check(ctx.display.textContent === "--:--", "90 seconds is rejected instead of displaying 01:30");
  check(/between 0 and 59/.test(ctx.error.textContent), "90 seconds explains the seconds range");

  setInputs(ctx, "1000", "0");
  check(ctx.min.getAttribute("aria-invalid") === "true", "minutes above 999 are rejected");

  setInputs(ctx, "0", "0");
  check(ctx.error.hidden === false, "zero duration shows an error");
  check(/greater than zero/.test(ctx.error.textContent), "zero duration explains the positive requirement");
  ctx.start.dispatch("click");
  check(ctx.timer.running === false, "zero duration cannot start");

  setInputs(ctx, "0", "10");
  check(ctx.display.textContent === "00:10", "10 seconds previews as 00:10");
  check(ctx.error.hidden === true && ctx.error.textContent === "", "correcting the input clears the error");
  check(ctx.min.getAttribute("aria-invalid") === "false" && ctx.sec.getAttribute("aria-invalid") === "false",
    "correcting the input clears both invalid marks");
  ctx.start.dispatch("click");
  check(ctx.timer.running === true, "a valid timer starts");
  check(ctx.timer.totalMs === 10000, "the started duration uses the full 10 seconds");
  check(ctx.display.textContent === "00:10", "the countdown preview matches the started duration");

  ctx.timer.pause();
  setInputs(ctx, "2", "-30");
  ctx.reset.dispatch("click");
  check(ctx.timer.running === false, "reset stops the invalid timer");
  check(ctx.display.textContent === "--:--" && ctx.error.hidden === false, "reset keeps the invalid state visible");

  setInputs(ctx, "1", "5");
  ctx.reset.dispatch("click");
  check(ctx.display.textContent === "01:05" && ctx.error.hidden === true, "reset previews a valid 01:05");

  console.log("issue_3886_clock_timer_validation: " + passed + " checks passed");
}

try {
  main();
} catch (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
}
