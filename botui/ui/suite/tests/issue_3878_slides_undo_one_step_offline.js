#!/usr/bin/env node
"use strict";

/*
 * #3878 — one keyboard chord and one toolbar click must undo exactly one step.
 *
 * Runs the shipped slides toolbar (08_toolbar.js) and history (09_undo.js) in
 * a Node vm over a minimal DOM that mirrors the real event path: a keydown
 * fires the document listeners and then the window listeners. The regression
 * the issue reports is that 09_undo.js registered the same bubbling handler on
 * both targets, so a single Ctrl+Z consumed two entries, while the toolbar
 * Undo button (one click listener) consumed one. The same run also pins the
 * formatting path: a Bold/Italic button click must record one entry, not two
 * (bindToggle and the generic [data-slides-style] binding used to overlap).
 *
 * Offline: no server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3878_slides_undo_one_step_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULE_DIR = path.join(SUITE, "slides", "modules");
const TOOLBAR_SOURCE = fs.readFileSync(path.join(MODULE_DIR, "08_toolbar.js"), "utf8");
const UNDO_SOURCE = fs.readFileSync(path.join(MODULE_DIR, "09_undo.js"), "utf8");

let passed = 0;
let failed = 0;
let keyboardState = null;
let buttonState = null;

function check(condition, label, detail) {
  if (!condition) {
    throw new Error(label + (detail == null ? "" : " :: " + JSON.stringify(detail)));
  }
}

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.error("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}

function silent() {
  return { log() {}, warn() {}, error() {} };
}

function element(id, style) {
  const node = {
    id: id || "",
    nodeType: 1,
    style: Object.assign({}, style || {}),
    dataset: { id: id || "" },
    attributes: {},
    listeners: {},
    disabled: false,
    isContentEditable: false,
    addEventListener(type, fn) {
      if (!this.listeners[type]) this.listeners[type] = [];
      this.listeners[type].push(fn);
    },
    removeEventListener() {},
    setAttribute(name, value) { this.attributes[name] = String(value); },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(this.attributes, name)
        ? this.attributes[name]
        : null;
    },
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name); },
    closest() { return null; },
    click() {
      this.fire("click", {
        type: "click",
        target: this,
        defaultPrevented: false,
        preventDefault() { this.defaultPrevented = true; },
      });
    },
    fire(type, event) {
      (this.listeners[type] || []).slice().forEach(function (fn) { fn(event); });
    },
  };
  return node;
}

function settle() {
  const handle = {
    then(cb) { if (typeof cb === "function") cb(); return handle; },
    catch() { return handle; },
  };
  return handle;
}

function boot(initialStyle) {
  const writes = [];
  const toasts = [];
  const el = element("e1", initialStyle || {});
  const canvas = { nodeType: 1, dataset: { slideId: "0" } };

  const undoBtn = element("slidesUndoBtn");
  const redoBtn = element("slidesRedoBtn");
  const boldBtn = element("slBoldBtn");
  boldBtn.setAttribute("data-slides-style", "font_weight:bold");
  const italicBtn = element("slItalicBtn");
  italicBtn.setAttribute("data-slides-style", "font_style:italic");
  const sizeBtn = element("slSizeBtn");
  sizeBtn.setAttribute("data-slides-style", "font_size:48");

  const byId = {
    "slide-canvas": canvas,
    slidesUndoBtn: undoBtn,
    slidesRedoBtn: redoBtn,
    slBoldBtn: boldBtn,
    slItalicBtn: italicBtn,
  };

  const documentListeners = {};
  const doc = {
    readyState: "complete",
    body: {
      nodeType: 1,
      listeners: {},
      addEventListener(type, fn) {
        if (!this.listeners[type]) this.listeners[type] = [];
        this.listeners[type].push(fn);
      },
    },
    addEventListener(type, fn) {
      if (!documentListeners[type]) documentListeners[type] = [];
      documentListeners[type].push(fn);
    },
    fire(type, event) {
      (documentListeners[type] || []).slice().forEach(function (fn) { fn(event); });
    },
    getElementById(id) { return Object.prototype.hasOwnProperty.call(byId, id) ? byId[id] : null; },
    querySelector(selector) {
      const match = /\[data-id="([^"]*)"\]/.exec(String(selector || ""));
      if (match && match[1] === "e1") return el;
      return null;
    },
    querySelectorAll(selector) {
      if (selector === "[data-slides-align]") return [];
      if (selector === "[data-slides-style]") return [boldBtn, italicBtn, sizeBtn];
      return [];
    },
    createElement() { return element("tmp"); },
  };

  const windowListeners = {};
  const win = {
    document: doc,
    listeners: windowListeners,
    addEventListener(type, fn) {
      if (!windowListeners[type]) windowListeners[type] = [];
      windowListeners[type].push(fn);
    },
    fire(type, event) {
      (windowListeners[type] || []).slice().forEach(function (fn) { fn(event); });
    },
    getSlidesPresentationId() { return "deck-1"; },
    __SLIDES_PRESENTATION_ID: "deck-1",
    SlideCanvas: { selectedId: "e1", deselectAll() {} },
    GBToasts: { show(title, message, kind) { toasts.push({ title, message, kind }); } },
    gbT(key, fallback) { return fallback === undefined ? key : fallback; },
  };
  win.window = win;

  const sandbox = {
    window: win,
    document: doc,
    console: silent(),
    CSS: { escape(value) { return String(value); } },
    fetch(url, options) {
      let body = {};
      try { body = JSON.parse(options && options.body ? options.body : "{}"); } catch (error) { body = {}; }
      writes.push({ url: url, body: body });
      return settle();
    },
    setTimeout(fn) { if (typeof fn === "function") fn(); return 1; },
    clearTimeout() {},
  };
  vm.createContext(sandbox);
  vm.runInContext(TOOLBAR_SOURCE, sandbox, { filename: "08_toolbar.js" });
  vm.runInContext(UNDO_SOURCE, sandbox, { filename: "09_undo.js" });

  return {
    doc: doc,
    win: win,
    el: el,
    writes: writes,
    toasts: toasts,
    undoBtn: undoBtn,
    redoBtn: redoBtn,
    boldBtn: boldBtn,
    italicBtn: italicBtn,
    sizeBtn: sizeBtn,
    press(init) {
      const event = {
        type: "keydown",
        key: init.key,
        ctrlKey: !!init.ctrlKey,
        metaKey: !!init.metaKey,
        altKey: !!init.altKey,
        shiftKey: !!init.shiftKey,
        target: init.target || null,
        defaultPrevented: false,
        propagationStopped: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this.propagationStopped = true; },
      };
      // The browser path: the event bubbles from the focused element through
      // document to window; either registration sees it exactly once.
      doc.fire("keydown", event);
      if (!event.propagationStopped) win.fire("keydown", event);
      return event;
    },
    depth() { return win.SlidesUndo.depth(); },
    style() {
      return el.style.fontWeight + "|" + el.style.fontStyle + "|" + (el.style.fontSize || "");
    },
  };
}

test("#3878: Bold and Italic each record exactly one entry (no double push)", function () {
  const fx = boot();
  fx.boldBtn.click();
  check(fx.depth().undo === 1, "Bold is one history step", fx.depth());
  check(fx.writes.length === 1, "Bold writes the style once", fx.writes.length);
  fx.italicBtn.click();
  check(fx.depth().undo === 2, "Italic is a second history step", fx.depth());
  check(fx.writes.length === 2, "Italic writes the style once", fx.writes.length);
  check(fx.el.style.fontWeight === "bold", "Bold is applied", fx.el.style.fontWeight);
  check(fx.el.style.fontStyle === "italic", "Italic is applied", fx.el.style.fontStyle);
});

test("#3878: toggling Bold off is one step, not two overlapping writes", function () {
  const fx = boot();
  fx.boldBtn.click();
  fx.boldBtn.click();
  check(fx.el.style.fontWeight === "normal", "the second click really turns Bold off",
    fx.el.style.fontWeight);
  check(fx.depth().undo === 2, "on and off are two entries, not three", fx.depth());
  check(fx.writes.length === 2, "each click writes once", fx.writes.length);
});

test("#3878: Ctrl+Z once restores the state after the first formatting step", function () {
  const fx = boot();
  fx.boldBtn.click();
  fx.italicBtn.click();
  const writes = fx.writes.length;
  const event = fx.press({ key: "z", ctrlKey: true, target: fx.boldBtn });
  check(event.defaultPrevented, "the history handles the chord");
  const depth = fx.depth();
  check(depth.undo === 1 && depth.redo === 1, "exactly one entry moves to redo", depth);
  check(fx.el.style.fontWeight === "bold", "Bold survives", fx.el.style.fontWeight);
  check(fx.el.style.fontStyle === "normal", "Italic is undone", fx.el.style.fontStyle);
  check(fx.writes.length === writes + 1, "one inverse write", fx.writes.length - writes);
  keyboardState = fx.style();
});

test("#3878: one Undo button click restores the same step-1 state", function () {
  const fx = boot();
  fx.boldBtn.click();
  fx.italicBtn.click();
  const writes = fx.writes.length;
  fx.undoBtn.click();
  const depth = fx.depth();
  check(depth.undo === 1 && depth.redo === 1, "exactly one entry moves to redo", depth);
  check(fx.el.style.fontWeight === "bold", "Bold survives", fx.el.style.fontWeight);
  check(fx.el.style.fontStyle === "normal", "Italic is undone", fx.el.style.fontStyle);
  check(fx.writes.length === writes + 1, "one inverse write", fx.writes.length - writes);
  buttonState = fx.style();
  check(buttonState === keyboardState, "the shortcut and the button agree",
    { keyboardState, buttonState });
});

test("#3878: a third independent action is still one entry per undo", function () {
  const fx = boot({ fontSize: "24px" });
  fx.boldBtn.click();
  fx.italicBtn.click();
  fx.sizeBtn.click();
  check(fx.depth().undo === 3, "three actions are three entries", fx.depth());
  check(fx.el.style.fontSize === "48px", "the size action applied", fx.el.style.fontSize);
  fx.press({ key: "z", ctrlKey: true });
  check(fx.depth().undo === 2, "one Ctrl+Z leaves two entries", fx.depth());
  check(fx.el.style.fontSize === "24px", "the size step is undone", fx.el.style.fontSize);
  check(fx.el.style.fontStyle === "italic", "Italic is still applied", fx.el.style.fontStyle);
  fx.undoBtn.click();
  check(fx.depth().undo === 1, "one button click leaves one entry", fx.depth());
  check(fx.el.style.fontStyle === "normal", "Italic is undone", fx.el.style.fontStyle);
});

test("#3878: Ctrl+Y and Ctrl+Shift+Z each redo exactly one step", function () {
  const fx = boot();
  fx.boldBtn.click();
  fx.italicBtn.click();
  fx.press({ key: "z", ctrlKey: true });
  fx.press({ key: "z", ctrlKey: true });
  check(fx.depth().undo === 0 && fx.depth().redo === 2, "two undos", fx.depth());
  fx.press({ key: "y", ctrlKey: true });
  check(fx.depth().undo === 1 && fx.depth().redo === 1, "Ctrl+Y redoes one", fx.depth());
  check(fx.el.style.fontWeight === "bold", "the Bold step is back", fx.el.style.fontWeight);
  check(fx.el.style.fontStyle === "normal", "Italic is still undone", fx.el.style.fontStyle);
  fx.press({ key: "z", ctrlKey: true, shiftKey: true });
  check(fx.depth().undo === 2 && fx.depth().redo === 0, "Ctrl+Shift+Z redoes one", fx.depth());
  check(fx.el.style.fontStyle === "italic", "the Italic step is back", fx.el.style.fontStyle);
});

test("#3878: Meta+Z is the same single step (platform equivalent)", function () {
  const fx = boot();
  fx.boldBtn.click();
  fx.italicBtn.click();
  fx.press({ key: "z", metaKey: true });
  check(fx.depth().undo === 1 && fx.depth().redo === 1, "one step on macOS", fx.depth());
  check(fx.el.style.fontWeight === "bold", "Bold survives", fx.el.style.fontWeight);
  check(fx.el.style.fontStyle === "normal", "Italic is undone", fx.el.style.fontStyle);
});

test("#3878: a text field keeps its native Undo", function () {
  const fx = boot();
  fx.boldBtn.click();
  const depth = fx.depth();
  const writes = fx.writes.length;
  const input = {
    nodeType: 1,
    isContentEditable: false,
    closest() { return {}; },
  };
  const event = fx.press({ key: "z", ctrlKey: true, target: input });
  check(event.defaultPrevented === false, "the editor does not consume the chord");
  check(fx.depth().undo === depth.undo && fx.depth().redo === depth.redo,
    "the slide history is untouched", fx.depth());
  check(fx.writes.length === writes, "nothing is written", fx.writes.length);
});

console.log("\n" + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
