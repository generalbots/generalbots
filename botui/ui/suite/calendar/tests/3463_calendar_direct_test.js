#!/usr/bin/env node
"use strict";

// #3463 — offline regression for the Calendar direct-manipulation module:
//   1. an event with no guests never asks and never sends,
//   2. a remembered preference short-circuits the prompt,
//   3. a missing confirmation surface degrades to "don't send", never to mail.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const source = fs.readFileSync(
  path.join(__dirname, "..", "modules", "calendar-direct.js"),
  "utf8"
);

const storage = {};
const elements = new Map();
function element(id) {
  if (!elements.has(id)) {
    elements.set(id, {
      id,
      textContent: "",
      innerHTML: "",
      classList: { add() {}, remove() {}, toggle() {} },
      dataset: {},
      addEventListener() {},
      appendChild() {},
      querySelectorAll() { return []; },
    });
  }
  return elements.get(id);
}

const sandbox = {
  window: {
    __calCS: { events: [], selectedDate: new Date("2026-12-10T09:00:00Z") },
    CalendarModule: {
      getWeekStart: () => new Date("2026-12-06T00:00:00Z"),
      drawEvents() {},
      loadEvents() {},
    },
    localStorage: {
      getItem: (key) => (key in storage ? storage[key] : null),
      setItem: (key, value) => { storage[key] = value; },
    },
    setTimeout: () => 0,
    clearTimeout: () => {},
  },
  document: {
    readyState: "complete",
    activeElement: { tagName: "BODY" },
    getElementById: () => null,
    querySelectorAll: () => [],
    addEventListener: () => {},
    elementFromPoint: () => null,
    createElement: () => element("created"),
  },
  console,
  Promise,
  Object,
  Array,
  String,
  JSON,
  Date,
  Math,
  Number,
  encodeURIComponent,
};
sandbox.window.document = sandbox.document;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
vm.runInContext(source, sandbox, { filename: "calendar-direct.js" });
vm.runInContext(
  fs.readFileSync(path.join(__dirname, "..", "modules", "calendar-invite-prompt.js"), "utf8"),
  sandbox,
  { filename: "calendar-invite-prompt.js" }
);

const direct = sandbox.window.CalendarDirect;
assert(direct, "the module must expose CalendarDirect");

(async () => {
  assert.strictEqual(await direct.confirmNotify("invitation", 0), "never", "no guests means no mail");
  assert.strictEqual(await direct.confirmNotify("update", null), "never", "a missing guest count means no mail");

  storage["calendar:notify-preference"] = "never";
  assert.strictEqual(await direct.confirmNotify("update", 3), "never", "a remembered 'never' skips the prompt");
  delete storage["calendar:notify-preference"];

  // With no modal in the document the helper must refuse to send rather than
  // assume consent.
  assert.strictEqual(await direct.confirmNotify("cancellation", 2), "never", "no dialog means no mail");
  console.log("PASS calendar-direct: 5 assertions");
})().catch((error) => {
  console.error("FAIL calendar-direct", error);
  process.exitCode = 1;
});
