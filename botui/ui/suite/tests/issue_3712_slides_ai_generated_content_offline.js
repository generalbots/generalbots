#!/usr/bin/env node
"use strict";

/*
 * #3712 — the slides AI delta adapter must preserve the generated heading/body
 * and the deck the operation was created for, and it may only announce
 * completion after every insert has committed.
 *
 * Runs the real `slides/modules/13_delta.js` in the Slides insert VM harness.
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3712_slides_ai_generated_content_offline.js
 */

var vm = require("vm");
var h = require("./webtest-slides-insert/00_harness");

var test = h.test;
var asyncTest = h.asyncTest;
var assert = h.assert;
var env = h.env;

env.win.__SLIDES_PRESENTATION_ID = "deck-A";
env.win.GBDocDelta = { register: function () {} };
env.win.refreshSlideView = function (index) { env.refreshCalls.push(index); };
vm.runInContext(h.readSuite("slides/modules/13_delta.js"), env.sandbox, {
  filename: "13_delta.js",
});

function tick() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function flush() {
  return tick().then(tick);
}

function deferred() {
  var item = {};
  item.promise = new Promise(function (resolve, reject) {
    item.resolve = resolve;
    item.reject = reject;
  });
  return item;
}

function okResponse() {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve({ success: true }); },
  };
}

function failedResponse(status) {
  return {
    ok: false,
    status: status,
    json: function () { return Promise.resolve({ success: false }); },
  };
}

function slideCalls() {
  return env.fetchCalls.filter(function (call) {
    return call.url === "/api/slides/slide/add";
  });
}

function renameCalls() {
  return env.fetchCalls.filter(function (call) {
    return call.url === "/api/slides/rename";
  });
}

function bodyOf(call) {
  return JSON.parse(call.init.body);
}

function toasts(kind) {
  return env.toasts.filter(function (toast) {
    return !kind || toast.kind === kind;
  });
}

asyncTest("[RUNTIME] #3712 a deck switch mid-generation keeps the target deck and content", function () {
  env.reset();
  env.win.__SLIDES_PRESENTATION_ID = "deck-A";
  var pending = [];
  env.setFetchHandler(function () {
    var item = deferred();
    pending.push(item);
    return item.promise;
  });
  var generated = [
    { title: "Quarterly plan", body: "Ship the adapter — keep Unicode: ação" },
    { title: "Risks", body: "Ordered inserts, not a burst" },
  ];
  var applied = env.win.GBSlidesDelta.apply({
    id: "batch-deck-switch",
    file: "deck-A",
    ops: [
      { op: "fill", field: "slides", value: generated },
      { op: "finalize" },
    ],
  });
  var firstOperation = "";
  return flush().then(function () {
    var calls = slideCalls();
    assert(calls.length === 1, "the first generated slide was not sent");
    var first = bodyOf(calls[0]);
    firstOperation = first.operation_id;
    assert(first.presentation_id === "deck-A", "an insert left the intended deck");
    assert(first.batch_id === "batch-deck-switch", "batch id is not stable");
    assert(first.title === "Quarterly plan", "the generated heading was dropped");
    assert(first.body === "Ship the adapter — keep Unicode: ação",
      "the generated body lost text or Unicode");

    // The user opens another deck while the inserts are still in flight.
    env.win.__SLIDES_PRESENTATION_ID = "deck-B";
    pending[0].resolve(okResponse());
    return flush();
  }).then(function () {
    assert(toasts("success").length === 0,
      "completion was announced before every insert committed");
    assert(env.refreshCalls.length === 0,
      "a late reply repainted the deck that is now on screen");
    var calls = slideCalls();
    assert(calls.length === 2, "the second generated slide was not sent after the first committed");
    var second = bodyOf(calls[1]);
    assert(second.presentation_id === "deck-A", "the second insert left the intended deck");
    assert(second.title === "Risks", "the second heading was dropped");
    assert(second.body === "Ordered inserts, not a burst", "the second body was dropped");
    assert(second.operation_id !== firstOperation,
      "operation ids must be unique inside the batch");
    pending[1].resolve(okResponse());
    return applied;
  }).then(function () {
    return flush();
  }).then(function () {
    assert(slideCalls().length === 2, "the inserts were duplicated");
    assert(toasts("success").length === 1, "the final durable insert did not report success once");
    assert(toasts("error").length === 0, "a successful generation reported an error");
    assert(env.refreshCalls.length === 0, "the late success refreshed the wrong deck");
  });
});

asyncTest("[RUNTIME] #3712 a failed item 37 pauses the batch and resumes it in sequence", function () {
  env.reset();
  env.win.__SLIDES_PRESENTATION_ID = "deck-A";
  var generated = [];
  for (var i = 0; i < 100; i += 1) {
    generated.push({ title: "Heading " + (i + 1), body: "Body " + (i + 1) });
  }
  var inserts = 0;
  env.setFetchHandler(function (url) {
    if (url === "/api/slides/slide/add") {
      inserts += 1;
      if (inserts === 37) return Promise.resolve(failedResponse(500));
    }
    return Promise.resolve(okResponse());
  });
  var applied = env.win.GBSlidesDelta.apply({
    id: "batch-failed-insert",
    file: "deck-A",
    ops: [
      { op: "fill", field: "slides", value: generated },
      { op: "finalize" },
    ],
  });
  return applied.then(flush).then(function () {
    var bodies = slideCalls().map(bodyOf);
    assert(bodies.length === 37, "no later slide may be inserted before slide 37 is recovered");
    bodies.forEach(function (body, index) {
      assert(body.presentation_id === "deck-A", "a failed run changed the target deck");
      assert(body.title === "Heading " + (index + 1), "a generated heading was dropped at " + (index + 1));
      assert(body.body === "Body " + (index + 1), "a generated body was dropped at " + (index + 1));
    });
    assert(toasts("success").length === 0, "a failed insert still announced completion");
    assert(toasts("error").length === 1, "the failed insert was not reported");
    assert(env.refreshCalls.length === 1, "the partially saved deck was not refreshed once");

    env.setFetchHandler(function () {
      return Promise.resolve(okResponse());
    });
    return env.win.GBSlidesDelta.retry("batch-failed-insert");
  }).then(function () {
    return flush();
  }).then(function () {
    var bodies = slideCalls().map(bodyOf);
    assert(bodies.length === 101, "retry must write the failed slide and only the remaining ones");
    assert(bodies[37].title === "Heading 37", "retry wrote a different slide than the failed one");
    assert(bodies[37].body === "Body 37", "retry lost the failed slide body");
    assert(bodies[37].operation_id === bodies[36].operation_id,
      "retry must reuse the operation identifier in case the first insert committed");
    assert(bodies[37].presentation_id === "deck-A", "retry lost the target deck");
    var committed = bodies.slice(0, 36).concat(bodies.slice(37));
    committed.forEach(function (body, index) {
      assert(body.title === "Heading " + (index + 1), "recovery changed the generated order");
      if (index > 0) {
        assert(body.after_operation_id === committed[index - 1].operation_id,
          "the server insert must anchor to the preceding committed slide");
      }
    });
    assert(env.refreshCalls.length === 2, "the recovered slide did not repaint the open deck once");
    assert(toasts("success").length === 1, "the recovered batch did not report success");
    assert(toasts("success")[0].kind === "success", "the recovery report is not a success");
    assert(toasts("error").length === 1, "the old failure was reported twice");
  });
});

asyncTest("[RUNTIME] #3712 an unbound AI batch cannot write to the currently open deck", function () {
  env.reset();
  env.win.__SLIDES_PRESENTATION_ID = "deck-B";
  return env.win.GBSlidesDelta.apply({
    id: "batch-no-deck",
    ops: [{ op: "fill", field: "slides", value: ["Draft heading"] }, { op: "finalize" }],
  }).then(function () {
    assert(slideCalls().length === 0, "unbound AI content was sent to the active deck");
    assert(toasts("error").length === 1, "missing context was not reported");
  });
});

asyncTest("[RUNTIME] #3712 an explicit target deck is used while another deck is open", function () {
  env.reset();
  env.win.__SLIDES_PRESENTATION_ID = "deck-B";
  env.setFetchHandler(function () {
    return Promise.resolve(okResponse());
  });
  var applied = env.win.GBSlidesDelta.apply({
    id: "batch-other-deck",
    file: "deck-A",
    ops: [
      { op: "fill", field: "title", value: "Generated title" },
      { op: "fill", field: "body", value: "Only body" },
      { op: "finalize" },
    ],
  });
  return applied.then(flush).then(function () {
    var renames = renameCalls().map(bodyOf);
    assert(renames.length === 1, "the title fill did not post a rename");
    assert(renames[0].presentation_id === "deck-A", "the rename used the open deck instead of the target");
    assert(renames[0].title === "Generated title", "the generated title was dropped");
    var bodies = slideCalls().map(bodyOf);
    assert(bodies.length === 1, "the body fill did not create one slide");
    assert(bodies[0].presentation_id === "deck-A", "the body fill used the open deck instead of the target");
    assert(bodies[0].title === "Only body", "the single-paragraph heading was dropped");
    assert(bodies[0].body === "Only body", "the single-paragraph body was dropped");
    assert(env.refreshCalls.length === 0, "the open deck was repainted with another deck's slides");
    assert(toasts("success").length === 1, "the committed target deck did not report success");
  });
});

test("[STATIC] #3712 the insert route consumes the typed heading and body", function () {
  var request = h.readRepo("botserver/crates/botslides/src/types/requests.rs");
  assert(request.indexOf("pub title: Option<String>") >= 0, "AddSlideRequest has no title field");
  assert(request.indexOf("pub body: Option<String>") >= 0, "AddSlideRequest has no body field");
  var source = h.readSuite("slides/modules/13_delta.js");
  ["payload.file", "body.title", "body.body", "failedItems", "batch_id", "operation_id"]
    .forEach(function (needle) {
      assert(source.indexOf(needle) >= 0, "delta adapter missing " + needle);
    });
});

h.finish();
