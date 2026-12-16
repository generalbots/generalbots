#!/usr/bin/env node
"use strict";

var assert = require("assert");
var h = require("./shared_ui_harness");

var sandbox = h.makeSandbox(h.makeDocument());
sandbox.context.GBCalc = { history: [], state: { expr: "", angle: "deg", tab: "standard" } };
h.load("calculator/modules/03_events.js", sandbox);
var toggle = sandbox.context.GBCalc.toggleSignExpression;
assert.strictEqual(typeof toggle, "function", "sign toggle helper is exported");

[
  ["12-3", "12-(-3)"],
  ["12+3", "12+(-3)"],
  ["3", "(-3)"],
  ["12-(-3)", "12-3"],
  ["(-3)", "3"],
  ["-3", "3"],
  ["12*-3", "12*3"],
  [".5", "(-.5)"],
].forEach(function (pair) {
  assert.strictEqual(toggle(pair[0]), pair[1], pair[0] + " toggles to " + pair[1]);
});

console.log("issue 4024 calculator sign toggle: all checks passed");
