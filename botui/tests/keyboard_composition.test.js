"use strict";

/*
 * #3610 — offline coverage for the shared keyboard precedence rule.
 *
 * Synthetic composition events stand in for a real input method: the suite
 * must never convert Enter/Escape during composition into Send, Run, Save,
 * Confirm or a layer dismissal, and must swallow exactly one Enter that some
 * browsers deliver after compositionend.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SRC = path.join(__dirname, "..", "ui", "suite", "js", "gb-keyboard.js");

let passed = 0;
let failed = 0;

function ok(cond, label) {
  if (cond) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

function equal(actual, expected, label) {
  if (actual === expected) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + "\n  expected: " + expected + "\n  actual:   " + actual);
  }
}

function makeTarget(tag, extra) {
  const target = Object.assign({
    nodeType: 1,
    tagName: tag,
    isContentEditable: false,
    hidden: false,
    style: {},
    closest: function () { return null; },
    getAttribute: function () { return null; },
  }, extra || {});
  return target;
}

function makeDoc() {
  const listeners = { capture: {}, bubble: {} };
  const doc = {
    activeElement: null,
    __dialogs: [],
    addEventListener: function (name, fn, capture) {
      const bucket = capture ? listeners.capture : listeners.bubble;
      (bucket[name] = bucket[name] || []).push(fn);
    },
    querySelectorAll: function (selector) {
      if (selector.indexOf("aria-modal") !== -1 || selector.indexOf("dialog[open]") !== -1) {
        return doc.__dialogs.slice();
      }
      return [];
    },
    __listeners: listeners,
  };
  return doc;
}

function makeWin(doc) {
  const capture = {};
  const bubble = {};
  const win = {
    addEventListener: function (name, fn, isCapture) {
      const bucket = isCapture ? capture : bubble;
      (bucket[name] = bucket[name] || []).push(fn);
    },
    setTimeout: function (fn, ms) { return setTimeout(fn, ms); },
    clearTimeout: function (id) { clearTimeout(id); },
    __capture: capture,
    __bubble: bubble,
    __doc: doc,
  };
  return win;
}

function dispatch(win, type, event) {
  event.target = event.target || win.__doc.activeElement;
  event.defaultPrevented = false;
  event.__stopImmediate = false;
  event.stopImmediatePropagation = function () { event.__stopImmediate = true; };
  event.stopPropagation = function () { event.__stopImmediate = true; };
  event.preventDefault = function () { event.defaultPrevented = true; };

  const run = function (list) {
    (list || []).slice().forEach(function (fn) {
      if (event.__stopImmediate) return;
      fn(event);
    });
  };
  run(win.__capture[type]);
  run(win.__doc.__listeners.capture[type]);
  run(event.target && event.target.__listeners && event.target.__listeners[type]);
  run(win.__doc.__listeners.bubble[type]);
  if (!event.__stopImmediate) run(win.__bubble[type]);
  return event;
}

function keyEvent(key, extra) {
  return Object.assign({ key: key, keyCode: 0, which: 0, isComposing: false }, extra || {});
}

function load() {
  const doc = makeDoc();
  const win = makeWin(doc);
  const context = vm.createContext({
    window: win,
    document: doc,
    Date: Date,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    console: console,
  });
  vm.runInContext(fs.readFileSync(SRC, "utf8"), context, { filename: "gb-keyboard.js" });
  return { win: win, doc: doc, kb: win.GBKeyboard };
}

const env = load();
const kb = env.kb;
const doc = env.doc;
const win = env.win;
const input = makeTarget("INPUT");
const body = makeTarget("BODY");
doc.activeElement = input;
input.__listeners = {};

ok(!!kb, "module exposes GBKeyboard");
ok(kb.isEditable(input), "input is editable");
ok(!kb.isEditable(body), "body is not editable");

let commands = 0;
win.addEventListener("keydown", function () { commands += 1; }, false);

dispatch(win, "compositionstart", { target: input });
ok(kb.isTrackedComposing(), "compositionstart is tracked");
ok(kb.classify(keyEvent("Enter", { target: input })) === "composition", "composition wins over the editor");

let enter = dispatch(win, "keydown", keyEvent("Enter", { target: input }));
equal(commands, 0, "Enter during composition never reaches Send/Run/Save/Confirm");
ok(!enter.defaultPrevented, "composition Enter is not cancelled for the input method");

let escape = dispatch(win, "keydown", keyEvent("Escape", { target: input }));
equal(commands, 0, "Escape during composition never dismisses a layer");
ok(!escape.defaultPrevented, "composition Escape is left to the input method");

dispatch(win, "compositionend", { target: input });
ok(!kb.isTrackedComposing(), "compositionend clears the composing state");
equal(kb.topDialog(), null, "no dialog is open");

enter = dispatch(win, "keydown", keyEvent("Enter", { target: input }));
equal(commands, 0, "the confirming Enter after compositionend is swallowed");
ok(enter.defaultPrevented, "the swallowed confirming Enter cannot add a newline");

enter = dispatch(win, "keydown", keyEvent("Enter", { target: input }));
equal(commands, 1, "the next explicit Enter is delivered exactly once");
ok(!enter.defaultPrevented, "the next explicit Enter is not cancelled");

commands = 0;
enter = dispatch(win, "keydown", keyEvent("Enter", { keyCode: 229, target: input }));
equal(commands, 0, "keyCode 229 is treated as composition");

kb.reset();
commands = 0;
const dialog = makeTarget("DIV", { hidden: false });
doc.__dialogs = [dialog];
ok(kb.topDialog() === dialog, "topDialog finds the visible dialog");
equal(kb.classify(keyEvent("Enter", { target: body })), "dialog", "the topmost dialog owns Enter");
ok(!kb.commandAllowed(keyEvent("Enter", { target: body }), {}), "global shortcuts wait for the dialog");
ok(kb.commandAllowed(keyEvent("Enter", { target: body }), { dialog: true }), "the dialog handler is allowed in the dialog");

doc.__dialogs = [];
ok(kb.commandAllowed(keyEvent("Enter", { target: input }), { editor: true }), "the active editor handler opts in");
ok(!kb.commandAllowed(keyEvent("Enter", { target: input }), {}), "global shortcuts wait for the active editor");
equal(kb.classify(keyEvent("Escape", { target: input })), "editor", "the active editor owns its keys");

const inside = makeTarget("BUTTON");
const below = makeTarget("DIV");
const modal = makeTarget("DIV", {
  contains: function (node) { return node === inside; },
});
doc.__dialogs = [below, modal];
ok(!kb.commandAllowed(keyEvent("Enter", { target: body }), { dialog: true }), "an outer dialog does not steal Enter from the modal above");
ok(kb.commandAllowed(keyEvent("Enter", { target: inside }), { dialog: true }), "the topmost dialog owns Enter inside itself");
ok(!kb.commandAllowed(keyEvent("Enter", { target: below }), { dialog: true }), "the lower dialog stays silent while the modal is open");
doc.__dialogs = [dialog];

doc.__dialogs = [dialog];
dispatch(win, "compositionstart", { target: input });
ok(!kb.commandAllowed(keyEvent("Enter", { target: input }), { dialog: true, editor: true }), "composition beats dialog and editor opt-ins");
dispatch(win, "compositionend", { target: input });
kb.reset();
doc.__dialogs = [];

if (failed) {
  console.error(failed + " keyboard composition check(s) failed");
  process.exit(1);
}
console.log("keyboard_composition: " + passed + " checks passed");
