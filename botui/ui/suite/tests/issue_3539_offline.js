#!/usr/bin/env node
"use strict";

/*
 * #3539 — reusing a calculation from history must replay its expression and
 * keep the engine's full precision instead of retyping the rounded label.
 *
 * Offline only: the real state/events modules run in a small vm sandbox with a
 * stub engine and a localStorage map. No server, browser or network is used.
 *
 * Run: node botui/ui/suite/tests/issue_3539_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (relative) => fs.readFileSync(path.join(SUITE, relative), "utf8");
const sources = () => [
  "calculator/modules/01_state.js",
  "calculator/modules/03_events.js",
].map(read);

function boot() {
  const store = Object.create(null);
  const calls = [];
  const sandbox = {
    localStorage: {
      getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
      setItem(key, value) { store[key] = String(value); },
    },
    console: { log() {}, warn() {}, error() {} },
    GBCalcEngine: {
      evaluate(expr, options) {
        calls.push({ expr, options });
        if (expr === "bad") throw new Error("bad expression");
        return 0.1 + 0.2;
      },
      format() { return "0.3"; },
    },
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  for (const relative of sources()) {
    vm.runInContext(read(relative), context, { filename: relative });
  }
  return { app: sandbox.GBCalc, store, calls };
}

const { app, store, calls } = boot();
assert(app, "the calculator namespace is loaded");
assert.strictEqual(typeof app.historyValue, "function", "history values are exposed");

// The newest record keeps the raw double beside the rounded display label.
app.history = [];
app.state.tab = "scientific";
app.state.angle = "rad";
const pushed = app.pushHistory({
  expr: "1/3",
  result: "0.333333333333",
  value: 1 / 3,
  mode: "scientific",
  angle: "rad",
});
assert.strictEqual(pushed.value, 1 / 3, "the raw value is persisted");
assert.strictEqual(pushed.result, "0.333333333333", "the display label stays rounded");
assert.strictEqual(pushed.mode, "scientific", "the tab is recorded");
assert.strictEqual(pushed.angle, "rad", "the angle unit is recorded");
assert.strictEqual(JSON.parse(store["gb-calc-history:anonymous"])[0].value, 1 / 3,
  "the raw value survives the localStorage JSON round trip");

// A stored raw value wins and the engine is not called again.
calls.length = 0;
assert.strictEqual(app.historyValue(pushed), String(1 / 3), "raw history value is reused");
assert.strictEqual(calls.length, 0, "a stored raw value needs no re-evaluation");

// A legacy object entry saved only the rounded label; replaying its expression
// recovers the precision the engine still has.
calls.length = 0;
const legacy = { expr: "0.1+0.2", result: "0.3", value: null, mode: "standard", angle: "deg" };
assert.strictEqual(app.historyValue(legacy), String(0.1 + 0.2),
  "a legacy entry is re-evaluated to full precision");
assert.strictEqual(calls.length, 1, "the legacy expression is evaluated once");
assert.strictEqual(calls[0].expr, "0.1+0.2", "the stored expression is replayed");
assert.strictEqual(calls[0].options.angle, "deg", "the recorded angle is used");

// The recorded RAD angle is honoured instead of the current DEG preference.
calls.length = 0;
app.state.angle = "deg";
app.historyValue({ expr: "sin(30)", result: "0.5", value: null, angle: "rad" });
assert.strictEqual(calls[0].options.angle, "rad", "legacy entries keep their angle");

// An unreadable legacy entry still shows its label rather than inventing input.
calls.length = 0;
assert.strictEqual(app.historyValue({ expr: "bad", result: "3.14", value: null }), "3.14",
  "the rounded label is the last resort");
assert.strictEqual(app.historyValue(null), "", "a missing entry yields no input");

// Older history was an array of strings; loadState must migrate it to objects
// without pretending the string is a precise value.
store["gb-calc-history:anonymous"] = JSON.stringify(["2+2"]);
app.loadState();
assert.strictEqual(app.history.length, 1, "a legacy history row is kept");
assert.strictEqual(app.history[0].expr, "2+2", "the legacy expression is readable");
assert.strictEqual(app.history[0].result, "2+2", "the legacy label is readable");
assert.strictEqual(app.history[0].value, null, "a legacy label is never marked precise");

// Wiring: both reuse affordances exist and the modules load in order.
const render = read("calculator/modules/02_render.js");
assert(render.indexOf("data-history-edit") !== -1, "the expression exposes an edit action");
assert(render.indexOf("data-history-insert") !== -1, "the result exposes an insert action");
assert(read("calculator/modules/03_events.js").indexOf("e.target.closest(\"button\")") !== -1,
  "nested history buttons keep their own keyboard action");
const html = read("calculator/calculator.html");
assert(html.indexOf("/suite/js/calculator-engine.js") < html.indexOf("/suite/calculator/modules/03_events.js"),
  "the engine loads before the history handlers");

console.log("issue #3539 offline: PASS (history reuse keeps full precision)");
