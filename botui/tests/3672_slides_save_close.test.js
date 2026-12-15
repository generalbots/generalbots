"use strict";

// #3672 — Node/VM equivalent of the Slides block in office_save_close.cjs, so
// the contract also runs on hosts without a browser. It loads the real close
// module and proves that a deck write is flushed before the
// window is released, that a failed write asks through GBModal, that "keep
// open" keeps the window, and that the title edit is saved on close.
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MODULE = path.resolve(__dirname, "..", "ui", "suite", "slides", "modules", "01b_save_close.js");
var failures = [];
function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}
function delay(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms); });
}

var documentListeners = {};
var title = {
  id: "presTitle",
  value: "Deck",
  listeners: {},
  addEventListener: function (name, handler) { this.listeners[name] = handler; },
  getAttribute: function (name) { return name === "hx-post" ? "/api/slides/save" : null; }
};
var app = {
  isConnected: true,
  contains: function (node) { return node === title; },
  querySelector: function (selector) { return selector === "#presTitle" ? title : null; }
};
var document = {
  readyState: "complete",
  querySelector: function (selector) { return selector === '[data-gb-app="slides"]' ? app : null; },
  addEventListener: function (name, handler) { documentListeners[name] = handler; }
};

var requests = [];
var mode = "ok";
var sandbox = {
  console: console,
  Promise: Promise,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  document: document,
  getSlidesPresentationId: function () { return "deck1"; },
  gbT: function (key, fallback) { return fallback == null ? key : fallback; },
  fetch: async function (url, options) {
    var method = (options && options.method) || "GET";
    requests.push({
      url: url,
      method: method,
      body: options && options.body ? JSON.parse(options.body) : null
    });
    if (url === "/api/slides/save") {
      await delay(10);
      return {
        ok: true,
        status: 200,
        json: async function () {
          return {
            success: true,
            id: "deck1",
            fidelity: "model_only",
            target: { bucket: "gbo", path: "users/user-a/presentations/deck1.json", in_place: true }
          };
        }
      };
    }
    await delay(25);
    if (mode === "fail") return { ok: false, status: 500, json: async function () { return {}; } };
    return { ok: true, status: 200, json: async function () { return { success: true }; } };
  },
  confirm: function () { throw new Error("native confirm must not run"); }
};
sandbox.window = sandbox;

vm.runInNewContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: "01b_save_close.js" });

var close = sandbox.GBSlidesClose;
check(!!close, "the Slides close module exposes its API");
check(typeof app.gbBeforeClose === "function", "the slides app gets an async gbBeforeClose hook");

var promptCalls = [];
var promptAnswer = false;
sandbox.GBModal = {
  saveAndClose: async function (flush, describe, discard) {
    if (await flush(false)) return true;
    promptCalls.push(describe());
    if (!promptAnswer) return false;
    discard();
    return true;
  }
};

(async function () {
  var write = sandbox.fetch("/api/slides/element/update", {
    method: "POST",
    body: JSON.stringify({ presentation_id: "deck1", slide_index: 0 })
  });
  write.catch(function () {});
  var settled = false;
  var flushing = app.gbBeforeClose().then(function (ok) { settled = true; return ok; });
  await delay(5);
  check(settled === false, "close waits for the pending deck write instead of dropping it");
  check((await flushing) === true, "close succeeds after the write is flushed");
  check(close.pending() === 0, "the write queue is empty after the flush");
  check(promptCalls.length === 0, "a clean flush closes without asking the user");

  mode = "fail";
  var failedWrite = sandbox.fetch("/api/slides/element/update", {
    method: "POST",
    body: JSON.stringify({ presentation_id: "deck1", slide_index: 0 })
  });
  failedWrite.catch(function () {});
  var kept = await app.gbBeforeClose();
  check(kept === false, "\"keep editing\" returns false so the window stays open");
  check(promptCalls.length === 1, "a failed deck write asks through GBModal.saveAndClose");
  check(promptCalls[0].confirmLabel === "Discard changes",
    "the close decision explicitly names the discard action");
  check(close.hasUnsaved() === true, "the unsaved state survives the cancelled close");

  promptAnswer = true;
  var closed = await app.gbBeforeClose();
  check(closed === true, "discarding clears the unsaved state and allows the close");
  check(promptCalls.length === 2, "the second close asks again while the edit is still unsaved");

  mode = "ok";
  title.value = "Quarterly Review";
  title.listeners.input();
  var afterTitle = await app.gbBeforeClose();
  var titleRequest = requests.filter(function (request) { return request.url === "/api/slides/save"; });
  check(afterTitle === true, "a title edit is flushed before the window closes");
  check(titleRequest.length === 1 && titleRequest[0].body.name === "Quarterly Review",
    "the flushed title carries the edited deck name");
  check(promptCalls.length === 2, "the flushed title does not ask for a discard");

  var htmxClosed = false;
  documentListeners["htmx:beforeSend"]({
    detail: { path: "/api/slides/slide/notes", verb: "POST", elt: title }
  });
  var htmxClose = app.gbBeforeClose().then(function (ok) { htmxClosed = true; return ok; });
  await delay(5);
  check(htmxClosed === false, "close waits for an in-flight htmx deck save");
  documentListeners["htmx:afterRequest"]({
    detail: { path: "/api/slides/slide/notes", successful: true, elt: title }
  });
  check((await htmxClose) === true, "the htmx deck save is flushed before close");

  if (failures.length) {
    console.error(failures.length + " failure(s)");
    process.exitCode = 1;
  } else {
    console.log("PASS Slides flush-before-close and GBModal keep-open contract (#3672)");
  }
})().catch(function (error) {
  console.error(error);
  process.exitCode = 1;
});
