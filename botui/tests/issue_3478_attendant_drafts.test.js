"use strict";

/*
 * #3478 — the attendant composer is per conversation.
 *
 * Runs the shipped `attendant-drafts.js` in a DOM sandbox and proves unsent
 * text stays with the thread it was typed in, survives a queue refresh, and
 * that clearing one thread never touches another.
 *
 * Run: node botui/tests/issue_3478_attendant_drafts.test.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const dom = require("./lib/apps_dom");

const SUITE = path.resolve(__dirname, "..", "ui", "suite");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function memorySession() {
  const data = {};
  return {
    getItem(key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
    setItem(key, value) { data[key] = String(value); },
    removeItem(key) { delete data[key]; },
    data,
  };
}

function boot() {
  const document = dom.makeDocument({ readyState: "complete" });
  const input = document.register("chatInput", "textarea");
  const session = memorySession();
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    sessionStorage: session,
    CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  dom.runIn(context, "attendant/attendant-drafts.js");
  return { sandbox, document, session, input, context };
}

function type(app, text) {
  app.input.value = text;
  app.input.dispatchEvent({ type: "input", target: app.input });
}

function draftsStayWithTheirThread() {
  const app = boot();
  const drafts = app.sandbox.GBAttendantDrafts;
  drafts.swapThread("session-a");
  type(app, "hello customer A");

  drafts.swapThread("session-b");
  check(app.input.value === "", "a fresh thread starts with an empty composer");
  type(app, "hello customer B");

  drafts.swapThread("session-a");
  check(app.input.value === "hello customer A", "returning to a thread restores its unsent text");
  check(app.session.getItem("gb-attendant-draft:session-b") === "hello customer B",
    "the other thread keeps its text while away from it");

  drafts.swapThread("session-b");
  check(app.input.value === "hello customer B", "the second thread keeps its own draft");

  drafts.clear();
  check(app.session.getItem("gb-attendant-draft:session-b") === null,
    "clearing the composer clears that thread's draft only");
  check(app.session.getItem("gb-attendant-draft:session-a") === "hello customer A",
    "the other thread is untouched");
}

function draftSurvivesQueueRefresh() {
  const app = boot();
  const drafts = app.sandbox.GBAttendantDrafts;
  drafts.swapThread("session-a");
  type(app, "still writing this reply");
  // A queue poll re-renders rows; it must not touch the composer.
  app.document.getElementById("chatInput").value = "still writing this reply";
  drafts.save();
  check(app.session.getItem("gb-attendant-draft:session-a") === "still writing this reply",
    "the draft is stored, so a re-render cannot lose it");
  app.input.value = "";
  const restored = drafts.restore();
  check(restored === "still writing this reply" && app.input.value === "still writing this reply",
    "the draft is restored after the composer is re-rendered");
}

function bindingIsIdempotent() {
  const app = boot();
  const drafts = app.sandbox.GBAttendantDrafts;
  drafts.swapThread("session-a");
  drafts.bind();
  check(app.input.getAttribute("data-draft-bound") === "1", "the composer is bound once");
  type(app, "once");
  check(app.session.getItem("gb-attendant-draft:session-a") === "once", "typing is captured");
}

function sourceContract() {
  const html = fs.readFileSync(path.join(SUITE, "attendant/index.html"), "utf8");
  const queue = fs.readFileSync(path.join(SUITE, "attendant/attendant-events/01_init_queue.js"), "utf8");
  const drafts = fs.readFileSync(path.join(SUITE, "attendant/attendant-drafts.js"), "utf8");
  check(html.indexOf("/suite/attendant/attendant-drafts.js") !== -1, "the console loads the drafts module");
  check(queue.indexOf("GBAttendantDrafts.swapThread") !== -1, "thread selection parks and restores the composer");
  check(drafts.indexOf("sessionStorage") !== -1 && drafts.indexOf("data-draft-bound") !== -1,
    "drafts are stored per session and bound once");
}

draftsStayWithTheirThread();
draftSurvivesQueueRefresh();
bindingIsIdempotent();
sourceContract();
console.log("issue #3478 offline: " + passed + " checks passed (per-thread drafts, queue-refresh safety, single binding)");
