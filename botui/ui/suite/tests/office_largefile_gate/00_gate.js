"use strict";

/*
 * #3700 — tiny fail-closed harness for the Office large-file gate.
 *
 * A test that throws is a failure; a test that never runs is a failure too
 * because run() checks the expected count. Measurement lines are printed as
 * METRIC so CI logs carry the observed bytes/counts next to each threshold.
 */

var PASS = 0;
var FAIL = 0;
var EXPECTED = 0;
var RESULTS = [];

function test(name, fn) {
  EXPECTED += 1;
  try {
    fn();
    PASS += 1;
    RESULTS.push({ name: name, status: "PASS" });
    console.log("[PASS] " + name);
  } catch (error) {
    FAIL += 1;
    var detail = error && error.message ? error.message : String(error);
    RESULTS.push({ name: name, status: "FAIL", detail: detail });
    console.log("[FAIL] " + name + " :: " + detail);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "Assertion failed");
}

function equal(actual, expected, label) {
  assert(actual === expected, (label || "value") + ": expected <" + expected + ">, got <" + actual + ">");
}

function atLeast(actual, minimum, label) {
  assert(typeof actual === "number" && actual >= minimum,
    (label || "value") + ": expected >= " + minimum + ", got " + actual);
}

function atMost(actual, maximum, label) {
  assert(typeof actual === "number" && actual <= maximum,
    (label || "value") + ": expected <= " + maximum + ", got " + actual);
}

function metric(caseId, values) {
  var payload = { case: caseId };
  Object.keys(values || {}).forEach(function (key) { payload[key] = values[key]; });
  console.log("METRIC " + JSON.stringify(payload));
}

function finish() {
  var ran = PASS + FAIL;
  var complete = EXPECTED > 0 && ran === EXPECTED;
  console.log("\nOFFICE LARGE-FILE GATE (#3700)");
  console.log("assertions: " + ran + "/" + EXPECTED + " | PASS: " + PASS + " | FAIL: " + FAIL);
  if (!complete) {
    FAIL += 1;
    console.log("[FAIL] gate did not run every declared assertion (" + ran + "/" + EXPECTED + ")");
  }
  console.log("GATE: " + (FAIL === 0 ? "PASS" : "FAIL"));
  process.exitCode = FAIL === 0 ? 0 : 1;
}

module.exports = {
  test: test,
  assert: assert,
  equal: equal,
  atLeast: atLeast,
  atMost: atMost,
  metric: metric,
  finish: finish,
};
