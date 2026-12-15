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

asyncTest("[RUNTIME] #3712 a failed item 37 blocks success and retry writes only that slide", function () {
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
    assert(bodies.length === 100, "the adapter did not attempt every generated slide");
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
    assert(bodies.length === 101, "retry must write only the uncommitted slide once");
    assert(bodies[100].title === "Heading 37", "retry wrote a different slide than the failed one");
    assert(bodies[100].body === "Body 37", "retry lost the failed slide body");
    assert(bodies[100].operation_id === bodies[36].operation_id,
      "retry must reuse the operation identifier in case the first insert committed");
    assert(bodies[100].presentation_id === "deck-A", "retry lost the target deck");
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

asyncTest("[RUNTIME] #3712 every insert carries the last acknowledged deck revision", function () {
  env.reset();
  env.win.__SLIDES_PRESENTATION_ID = "deck-A";
  var revision = 1000;
  env.setFetchHandler(function () {
    revision += 1;
    var current = revision;
    return Promise.resolve({
      ok: true,
      status: 200,
      json: function () {
        return Promise.resolve({ success: true, revision: current, replayed: false });
      },
    });
  });
  var generated = [
    { title: "First", body: "One" },
    { title: "Second", body: "Two" },
    { title: "Third", body: "Three" },
  ];
  return env.win.GBSlidesDelta.apply({
    id: "batch-revision",
    file: "deck-A",
    ops: [
      { op: "fill", field: "slides", value: generated },
      { op: "finalize" },
    ],
  }).then(flush).then(function () {
    var bodies = slideCalls().map(bodyOf);
    assert(bodies.length === 3, "the revision run did not send every slide");
    assert(bodies[0].revision === undefined,
      "the first insert of a generation has no acknowledged revision yet");
    assert(bodies[1].revision === 1001,
      "the second insert must freeze the revision the first reply returned, got " + bodies[1].revision);
    assert(bodies[2].revision === 1002,
      "the third insert must advance with the second reply, got " + bodies[2].revision);
    assert(bodies[2].operation_id !== bodies[1].operation_id,
      "two different slides shared one operation id");
    assert(toasts("success").length === 1, "the revision run did not report success once");
  });
});

asyncTest("[RUNTIME] #3712 a stale revision stops the queue and reports one clear error", function () {
  env.reset();
  env.win.__SLIDES_PRESENTATION_ID = "deck-A";
  var inserts = 0;
  env.setFetchHandler(function () {
    inserts += 1;
    if (inserts === 1) {
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () {
          return Promise.resolve({ success: true, revision: 2000, replayed: false });
        },
      });
    }
    // The service rejects the frozen snapshot: another writer moved the deck.
    return Promise.resolve({
      ok: false,
      status: 409,
      json: function () {
        return Promise.resolve({
          success: false,
          error: "stale revision: the deck changed after this operation was created",
          message: "The deck changed after this generation started.",
          code: "stale_revision",
          revision: 2000,
          current_revision: 2005,
        });
      },
    });
  });
  var generated = [];
  for (var i = 0; i < 5; i += 1) {
    generated.push({ title: "Stale " + i, body: "Body " + i });
  }
  return env.win.GBSlidesDelta.apply({
    id: "batch-stale",
    file: "deck-A",
    ops: [
      { op: "fill", field: "slides", value: generated },
      { op: "finalize" },
    ],
  }).then(flush).then(function () {
    assert(inserts === 2, "a stale refusal must stop the queue; sent " + inserts + " inserts");
    var ctx = env.win.GBSlidesDelta.batches["batch-stale"];
    assert(ctx.staleRevision === true, "the batch did not record the stale refusal");
    assert(ctx.lastError && ctx.lastError.code === "stale_revision",
      "the refusal code was lost, so the queue could not stop");
    assert(ctx.lastError.status === 409, "the refusal is not the service's 409");
    assert(ctx.failedItems.length === 1, "more than one item was reported as failed");
    assert(ctx.failedItems[0].title === "Stale 1", "the stale item is not the one that was refused");
    assert(ctx.slidesSaved === 1, "a refused insert was counted as saved");
    assert(toasts("success").length === 0, "a stale batch announced completion");
    assert(toasts("error").length === 1, "a stale batch must report exactly one error");
    assert(toasts("error")[0].message.indexOf("slides-insert-status-failed") >= 0,
      "the refusal was not surfaced through the failure status message");
  });
});

test("[STATIC] #3712 the service contract carries batch, operation, revision and replay", function () {
  var request = h.readRepo("botserver/crates/botslides/src/types/requests.rs");
  [
    "pub batch_id: Option<String>",
    "pub operation_id: Option<String>",
    "pub revision: Option<u64>",
    "pub struct AddSlideResponse",
    "pub replayed: bool",
  ].forEach(function (needle) {
    assert(request.indexOf(needle) >= 0, "AddSlideRequest/AddSlideResponse missing " + needle);
  });

  var handler = h.readRepo("botserver/crates/botslides/src/handlers/slides/slide_ops.rs");
  [
    "fn revision_of",
    "fn advance_revision",
    "replayed: true",
    "StatusCode::CONFLICT",
    "\"code\": \"stale_revision\"",
  ].forEach(function (needle) {
    assert(handler.indexOf(needle) >= 0, "add-slide handler missing " + needle);
  });
  assert(handler.indexOf("presentation.slides.iter().any(|slide| &slide.id == id)") >= 0,
    "the handler does not replay a committed operation id before inserting");

  var source = h.readSuite("slides/modules/13_delta.js");
  [
    "body.revision = ctx.revision",
    "ctx.revision = saved.revision",
    "error.code === \"stale_revision\"",
  ].forEach(function (needle) {
    assert(source.indexOf(needle) >= 0, "delta adapter does not honour the contract: " + needle);
  });
});

h.finish();
