"use strict";
/*
 * #3327 / #3330 — offline regression for the XRM fill/submit executor.
 * Verifies that the autopilot fills a visible session, never submits without an
 * explicit confirmation, refuses blocked runs, and keeps the manual confirm path.
 *
 * Run: node botui/ui/suite/tests/issue_3327_offline.js
 */
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SCRIPT = path.resolve(__dirname, "..", "xrm", "xrm-forms.js");
var failures = [];

function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}

function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body || {}); }
  };
}

function makeSandbox(handler, confirmAnswer) {
  var calls = [];
  var session = {};
  var sandbox = {
    console: console,
    Promise: Promise,
    JSON: JSON,
    Error: Error,
    Object: Object,
    encodeURIComponent: encodeURIComponent,
    fetch: function (url, options) {
      var call = {
        url: url,
        method: (options && options.method) || "GET",
        headers: (options && options.headers) || {},
        body: options && options.body ? JSON.parse(options.body) : null
      };
      calls.push(call);
      return Promise.resolve(handler(call));
    },
    sessionStorage: {
      getItem: function (key) {
        return Object.prototype.hasOwnProperty.call(session, key) ? session[key] : null;
      },
      setItem: function (key, value) { session[key] = String(value); }
    },
    confirm: function () {
      calls.push({ url: "confirm-dialog", method: "UI", body: null });
      return confirmAnswer !== false;
    }
  };
  sandbox.window = sandbox;
  sandbox.GBModal = {
    confirm: function () {
      calls.push({ url: "confirm-dialog", method: "UI", body: null });
      return Promise.resolve(confirmAnswer !== false);
    }
  };
  sandbox.gbT = function (key, fallback) { return fallback || key; };
  sandbox.loadXrmTasks = function () {};
  sandbox.open = function () { return { focus: function () {} }; };
  vm.runInNewContext(fs.readFileSync(SCRIPT, "utf8"), sandbox, { filename: "xrm-forms.js" });
  return { sandbox: sandbox, calls: calls };
}

function task() {
  return {
    id: "task-1",
    browser_session_id: "session-1",
    payload: {
      run_id: "run-1",
      url: "https://apply.example.com/form",
      field_map: { fields: [] }
    }
  };
}

function plan(overrides) {
  return Object.assign({
    run_id: "run-1",
    url: "https://apply.example.com/form",
    auto_submit: false,
    steps: [{ op: "fill", selector: "#email", text: "user@example.com" }],
    submit: { allowed: true, requires_confirmation: true, mode: "confirmed", reasons: [] },
    submit_selector: "#send"
  }, overrides || {});
}

function handlerFor(execPlan, overrides) {
  var routes = Object.assign({
    "/api/xrm/forms/runs/run-1/execute": function () { return response(200, execPlan); },
    "/api/browser/session/session-1/fill": function () { return response(200, { status: "filled" }); },
    "/api/browser/session/session-1/click": function () { return response(200, { status: "clicked" }); },
    "/api/xrm/forms/runs/run-1/confirm": function () { return response(200, { status: "submitted", submitted: true }); }
  }, overrides || {});
  return function (call) {
    var route = routes[call.url];
    return route ? route(call) : response(404, { error: "not found" });
  };
}

function test(names, fn) {
  var result;
  try {
    result = fn();
  } catch (error) {
    check(false, names + " (threw: " + error.message + ")");
    return Promise.resolve();
  }
  return Promise.resolve(result).then(function () {
    check(true, names);
  }).catch(function (error) {
    check(false, names + " (" + error.message + ")");
  });
}

var tests = [];

tests.push(test("a manual confirmation fills and clicks the page submit control", function () {
  var harness = makeSandbox(handlerFor(plan()), true);
  return harness.sandbox.xrmExecuteRun(task(), { submit: true }).then(function (result) {
    check(result.submitted === true, "the run is reported submitted");
    var urls = harness.calls.map(function (call) { return call.url; });
    check(urls.indexOf("/api/browser/session/session-1/fill") > 0, "the fill step runs before the click");
    check(urls.indexOf("/api/browser/session/session-1/click") >
      urls.indexOf("/api/browser/session/session-1/fill"), "the submit click follows the fill");
    check(urls.indexOf("/api/xrm/forms/runs/run-1/confirm") >
      urls.indexOf("/api/browser/session/session-1/click"), "the outcome is recorded after the click");
    var click = harness.calls.find(function (call) { return call.url.indexOf("/click") !== -1; });
    check(click && click.body.selector === "#send", "the explicit submit selector is used");
  });
}));

tests.push(test("without submit only the fill runs", function () {
  var harness = makeSandbox(handlerFor(plan()), true);
  return harness.sandbox.xrmExecuteRun(task(), { submit: false }).then(function (result) {
    check(result.submitted === false, "nothing is submitted");
    var urls = harness.calls.map(function (call) { return call.url; });
    check(urls.indexOf("/api/browser/session/session-1/fill") !== -1, "the fill ran");
    check(urls.every(function (url) { return url.indexOf("/click") === -1; }), "no click was sent");
    check(urls.every(function (url) { return url.indexOf("/confirm") === -1; }), "no outcome was recorded");
  });
}));

tests.push(test("a blocked run refuses to submit", function () {
  var blocked = plan({
    submit: { allowed: false, requires_confirmation: true, mode: "confirmed", reasons: ["missing facts: tax_id"] }
  });
  var harness = makeSandbox(handlerFor(blocked), true);
  return harness.sandbox.xrmExecuteRun(task(), { submit: true }).then(function () {
    check(false, "the blocked run must reject");
  }).catch(function (error) {
    check(/tax_id/.test(error.message), "the blocker is reported");
    var urls = harness.calls.map(function (call) { return call.url; });
    check(urls.every(function (url) { return url.indexOf("/click") === -1; }), "no click was sent");
    check(urls.every(function (url) { return url.indexOf("/confirm") === -1; }), "no outcome was recorded");
  });
}));

tests.push(test("cancelling the confirmation stops before submit", function () {
  var harness = makeSandbox(handlerFor(plan()), false);
  return harness.sandbox.xrmExecuteRun(task(), { submit: true }).then(function (result) {
    check(result.submitted === false && result.cancelled === true, "the run is cancelled");
    var urls = harness.calls.map(function (call) { return call.url; });
    check(urls.every(function (url) { return url.indexOf("/click") === -1; }), "no click was sent");
  });
}));

tests.push(test("the stored browser capability accompanies fill and click", function () {
  var harness = makeSandbox(handlerFor(plan()), true);
  harness.sandbox.sessionStorage.setItem("xrm-browser-capability:session-1", "cap-1");
  return harness.sandbox.xrmSubmitRun(task()).then(function (result) {
    check(result.submitted === true, "the run is submitted");
    var fill = harness.calls.find(function (call) { return call.url.indexOf("/fill") !== -1; });
    var click = harness.calls.find(function (call) { return call.url.indexOf("/click") !== -1; });
    check(fill && fill.headers["X-Browser-Capability"] === "cap-1", "the fill carries the capability");
    check(click && click.headers["X-Browser-Capability"] === "cap-1", "the click carries the capability");
  });
}));

tests.push(test("the legacy manual confirmation still records an outcome", function () {
  var harness = makeSandbox(handlerFor(plan()), true);
  return harness.sandbox.xrmConfirmRun(task(), true).then(function (result) {
    check(result && result.submitted === true, "the manual record reached the API");
    var confirm = harness.calls.find(function (call) {
      return call.url.indexOf("/api/xrm/forms/runs/run-1/confirm") !== -1;
    });
    check(confirm && confirm.body.submitted === true, "submitted=true is sent");
  });
}));

tests.push(test("a task without a run cannot execute", function () {
  var harness = makeSandbox(handlerFor(plan()), true);
  return harness.sandbox.xrmExecuteRun({ id: "task-2", payload: {} }, {}).then(function () {
    check(false, "a task without a run must reject");
  }).catch(function (error) {
    check(/fill run/i.test(error.message), "the missing run is reported");
  });
}));

Promise.all(tests).then(function () {
  if (failures.length) {
    console.log("FAILED: " + failures.length + " check(s)");
    process.exit(1);
  }
  console.log("All issue #3327 offline checks passed");
});
