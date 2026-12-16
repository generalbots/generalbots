#!/usr/bin/env node
"use strict";

/*
 * #3877 — Bold/Italic must follow the selected element and send ONE update.
 *
 * The observed bug came from two listeners on the same button: the toggle
 * handler and the fixed `[data-slides-style]` handler each called persist(), so
 * one click sent two writes. The second write always re-applied "bold"/"italic"
 * after the toggle had cleared it, leaving aria-pressed="false" on a bold
 * element and an undo step that silently rewound an earlier change.
 *
 * This regression loads the shipped modules (01_state, 02_handles, 03_canvas,
 * 08_toolbar) in a Node vm with a minimal DOM. No server, browser or cargo.
 *
 *   1. a selection toggles on with one request, one undo entry and a bold mark;
 *   2. the same selection toggles off with one keyboard activation, restores
 *      normal and reports aria-pressed="false";
 *   3. the pressed state is read from the element, so changing the selection
 *      updates the toolbar without a click;
 *   4. a collapsed caret inside the text box formats that element, twice, with
 *      exactly one request and one undo entry per activation.
 *
 * Run: node botui/ui/suite/tests/issue_3877_slides_format_toggle_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const mod = (name) => path.join(ROOT, "botui/ui/suite/slides/modules", name);

/* ---- minimal DOM -------------------------------------------------------- */

const COMPOUND = /([#.]?[\w-]+)|(\[[^\]]+\])/g;

function El(tag) {
  const node = {
    nodeType: 1,
    tagName: String(tag || "").toUpperCase(),
    attrs: {},
    children: [],
    parentNode: null,
    className: "",
    style: {},
    dataset: {},
    isContentEditable: false,
    hidden: false,
    disabled: false,
    value: "",
    _listeners: {},
    getAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
    },
    setAttribute: function (name, value) { node.attrs[name] = String(value); },
    removeAttribute: function (name) { delete node.attrs[name]; },
    hasAttribute: function (name) { return Object.prototype.hasOwnProperty.call(node.attrs, name); },
    appendChild: function (child) {
      if (child.parentNode) child.parentNode.removeChild(child);
      node.children.push(child);
      child.parentNode = node;
      return child;
    },
    removeChild: function (child) {
      const at = node.children.indexOf(child);
      if (at >= 0) node.children.splice(at, 1);
      if (child.parentNode === node) child.parentNode = null;
      return child;
    },
    remove: function () { if (node.parentNode) node.parentNode.removeChild(node); },
    contains: function (other) {
      let current = other;
      while (current) {
        if (current === node) return true;
        current = current.parentNode;
      }
      return false;
    },
    closest: function (selector) {
      const compounds = String(selector).split(",").map((part) => part.trim());
      let current = node;
      while (current && current.nodeType === 1) {
        if (compounds.some((compound) => matches(current, compound))) return current;
        current = current.parentNode;
      }
      return null;
    },
    querySelectorAll: function (selector) { return queryAll(node, selector); },
    querySelector: function (selector) { return queryAll(node, selector)[0] || null; },
    focus: function () { node.ownerDocument.activeElement = node; },
    click: function () { emit(node, "click"); },
    addEventListener: function (type, fn) {
      (node._listeners[type] = node._listeners[type] || []).push(fn);
    },
    removeEventListener: function (type, fn) {
      const list = node._listeners[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  Object.defineProperty(node, "id", {
    get: function () { return node.attrs.id || ""; },
    set: function (value) { node.attrs.id = String(value); },
  });
  Object.defineProperty(node, "textContent", {
    get: function () { return node._text || ""; },
    set: function (value) { node._text = String(value); },
  });
  return node;
}

function matches(node, compound) {
  const tokens = compound.match(COMPOUND) || [];
  return tokens.every(function (token) {
    if (token[0] === "#") return node.id === token.slice(1);
    if (token[0] === ".") return String(node.className || "").split(/\s+/).indexOf(token.slice(1)) >= 0;
    if (token[0] === "[") {
      const body = token.slice(1, -1);
      const eq = body.indexOf("=");
      const name = eq < 0 ? body : body.slice(0, eq);
      const raw = eq < 0 ? null : body.slice(eq + 1).trim().replace(/^["']|["']$/g, "");
      const value = node.getAttribute(name);
      return value !== null && (eq < 0 || value === raw);
    }
    return String(node.tagName || "").toUpperCase() === token.toUpperCase();
  });
}

function descendants(node, out) {
  (node.children || []).forEach(function (child) {
    out.push(child);
    descendants(child, out);
  });
  return out;
}

function queryAll(root, selector) {
  const found = [];
  String(selector).split(",").forEach(function (group) {
    const parts = group.trim().split(/\s+/);
    const last = parts.pop();
    descendants(root, []).forEach(function (node) {
      if (!matches(node, last)) return;
      let ancestor = node.parentNode;
      for (let i = parts.length - 1; i >= 0; i -= 1) {
        while (ancestor && !matches(ancestor, parts[i])) ancestor = ancestor.parentNode;
        if (!ancestor) return;
        ancestor = ancestor.parentNode;
      }
      found.push(node);
    });
  });
  return found;
}

function makeDocument() {
  const body = El("body");
  const doc = {
    nodeType: 9,
    readyState: "complete",
    activeElement: null,
    body: body,
    documentElement: body,
    _listeners: {},
    createElement: function (tag) { return El(tag); },
    getElementById: function (id) {
      return descendants(body, []).filter((node) => node.id === id)[0] || null;
    },
    querySelectorAll: function (selector) { return queryAll(body, selector); },
    querySelector: function (selector) { return queryAll(body, selector)[0] || null; },
    addEventListener: function (type, fn) {
      (doc._listeners[type] = doc._listeners[type] || []).push(fn);
    },
    removeEventListener: function (type, fn) {
      const list = doc._listeners[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  body.parentNode = doc;
  return doc;
}

function emit(node, type, init) {
  const event = Object.assign({
    type: type,
    target: node,
    defaultPrevented: false,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
  }, init || {});
  event.preventDefault = function () { event.defaultPrevented = true; };
  event.stopPropagation = function () {};
  for (let current = node; current; current = current.parentNode) {
    (current._listeners[type] || []).slice().forEach(function (fn) { fn(event); });
  }
  return event;
}

/* ---- fixture ------------------------------------------------------------ */

function build() {
  const doc = makeDocument();
  const canvas = El("div");
  canvas.id = "slide-canvas";
  canvas.className = "sl-canvas";
  canvas.dataset.slideId = "0";
  doc.body.appendChild(canvas);

  function textBox(id) {
    const el = El("div");
    el.className = "sl-element";
    el.setAttribute("data-id", id);
    el.setAttribute("data-type", "text");
    el.dataset.id = id;
    canvas.appendChild(el);
    return el;
  }

  const first = textBox("el_1");
  const paragraph = El("p");
  paragraph.textContent = "Quarterly results";
  first.appendChild(paragraph);
  const caret = { nodeType: 3, parentNode: paragraph, textContent: "Quarterly results" };

  const second = textBox("el_2");

  function button(id, styleSpec, chord) {
    const el = El("button");
    el.className = "btn-icon sl-fmt";
    el.id = id;
    el.setAttribute("data-slides-style", styleSpec);
    el.setAttribute("aria-keyshortcuts", chord);
    el.setAttribute("aria-pressed", "false");
    doc.body.appendChild(el);
    return el;
  }

  // The real markup pairs each button with a fixed data-slides-style spec; it is
  // kept here so a second fixed-style listener would double-write again.
  const bold = button("slBoldBtn", "font_weight:bold", "Control+B");
  const italic = button("slItalicBtn", "font_style:italic", "Control+I");

  return { doc: doc, canvas: canvas, first: first, second: second, caret: caret, bold: bold, italic: italic };
}

function inlineStyle(el) {
  return Object.keys(el.style)
    .filter((key) => el.style[key])
    .map((key) => key.replace(/[A-Z]/g, (letter) => "-" + letter.toLowerCase()) + ":" + el.style[key])
    .join(";");
}

/* ---- run ---------------------------------------------------------------- */

const dom = build();
const requests = [];
const undoEntries = [];
const activity = { edit: 0, snapshot: 0 };

function fakeWindow() {
  const win = {
    _listeners: {},
    addEventListener: function (type, fn) {
      (win._listeners[type] = win._listeners[type] || []).push(fn);
    },
    removeEventListener: function () {},
  };
  return win;
}

const win = fakeWindow();
const sandbox = {
  window: win,
  document: dom.doc,
  console: { log: function () {}, warn: function () {}, error: function () {} },
  fetch: function (url, options) {
    requests.push({ url: url, method: options.method, body: JSON.parse(options.body) });
    return { catch: function () {} };
  },
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  Date: Date,
};

const context = vm.createContext(sandbox);
["01_state.js", "02_handles.js", "03_canvas.js", "08_toolbar.js"].forEach(function (file) {
  vm.runInContext(fs.readFileSync(mod(file), "utf8"), context, { filename: file });
});

/* Module globals created with `var` live on the context, not on `window`. */
win.SlideCanvas = context.SlideCanvas;
win.getSlidesPresentationId = function () { return "deck-1"; };
win.recordSlidesEdit = function () { activity.edit += 1; };
win.recordSlidesSnapshot = function () { activity.snapshot += 1; };
win.SlidesUndo = {
  recordStyleChange: function (id, before, after) {
    undoEntries.push({ id: id, before: before, after: after });
  },
};
context.SlideCanvas.canvas = dom.canvas;
context.SlideCanvas.scale = 1;

let checks = 0;
function check(condition, label, detail) {
  checks += 1;
  assert.ok(condition, label + (detail === undefined ? "" : " — " + JSON.stringify(detail)));
}

function stylesOf(request) {
  return Object.keys(request.body.style || {});
}

function assertOne(styleKey, value, label) {
  const request = requests[requests.length - 1];
  const keys = stylesOf(request);
  check(keys.length === 1 && keys[0] === styleKey, label + ": one style key", keys);
  check(request.body.style[styleKey] === value, label + ": value " + JSON.stringify(value), request.body.style[styleKey]);
}

/* 1. Mouse on a selection: one click, one write, one undo entry, bold mark. */
const selected = dom.first;
context.SlideCanvas.selectElement(selected);
check(dom.bold.getAttribute("aria-pressed") === "false", "selection starts unpressed");
check(requests.length === 0, "selecting an element writes nothing", requests.length);

emit(dom.bold, "click");
check(requests.length === 1, "Bold on sends exactly one request", requests.length);
assertOne("font_weight", "bold", "Bold on");
check(selected.style.fontWeight === "bold", "Bold on marks the element");
check(/font-weight:\s*bold/.test(inlineStyle(selected)), "resulting markup carries font-weight:bold", inlineStyle(selected));
check(dom.bold.getAttribute("aria-pressed") === "true", "Bold on reports pressed");
check(dom.italic.getAttribute("aria-pressed") === "false", "Italic stays unpressed");
check(undoEntries.length === 1, "Bold on records one undo entry", undoEntries.length);
check(undoEntries[0].before.font_weight === "normal" && undoEntries[0].after.font_weight === "bold",
  "undo entry holds the real before/after", undoEntries[0]);

/* 2. Keyboard off: one Ctrl+B, one write, weight returns to normal. */
emit(dom.doc, "keydown", { key: "b", ctrlKey: true });
check(requests.length === 2, "Bold off sends exactly one request", requests.length);
assertOne("font_weight", "normal", "Bold off");
check(selected.style.fontWeight === "normal", "Bold off restores normal weight");
check(/font-weight:\s*normal/.test(inlineStyle(selected)), "resulting markup carries font-weight:normal", inlineStyle(selected));
check(dom.bold.getAttribute("aria-pressed") === "false", "Bold off reports unpressed");
check(undoEntries.length === 2, "Bold off records one undo entry", undoEntries.length);
check(undoEntries[1].before.font_weight === "bold" && undoEntries[1].after.font_weight === "normal",
  "off entry goes bold -> normal", undoEntries[1]);
check(activity.edit === 2 && activity.snapshot === 2, "one activity record per click", activity);

/* 3. Pressed state follows the element, not the last click. */
dom.second.style.fontWeight = "bold";
context.SlideCanvas.selectElement(dom.second);
check(dom.bold.getAttribute("aria-pressed") === "true", "a bold element selects as pressed");
context.SlideCanvas.selectElement(dom.first);
check(dom.bold.getAttribute("aria-pressed") === "false", "a cleared element selects as unpressed");
context.SlideCanvas.deselectAll();
check(dom.bold.getAttribute("aria-pressed") === "false" && dom.italic.getAttribute("aria-pressed") === "false",
  "deselecting clears both pressed states");

/* 4. Collapsed caret inside the text box: one click, one write, per toggle. */
win.getSelection = function () {
  return { anchorNode: dom.caret, focusNode: dom.caret, isCollapsed: true };
};
const beforeCaret = requests.length;
emit(dom.italic, "click");
check(requests.length === beforeCaret + 1, "caret: Italic on sends one request", requests.length - beforeCaret);
assertOne("font_style", "italic", "caret Italic on");
check(dom.first.style.fontStyle === "italic", "caret: Italic marks the element owning the caret");
check(dom.italic.getAttribute("aria-pressed") === "true", "caret: Italic reports pressed");
emit(dom.italic, "click");
check(requests.length === beforeCaret + 2, "caret: Italic off sends one request", requests.length - beforeCaret);
assertOne("font_style", "normal", "caret Italic off");
check(dom.first.style.fontStyle === "normal", "caret: Italic off restores normal style");
check(/font-style:\s*normal/.test(inlineStyle(dom.first)), "caret: resulting markup carries font-style:normal", inlineStyle(dom.first));
check(dom.italic.getAttribute("aria-pressed") === "false", "caret: Italic off reports unpressed");
check(undoEntries.length === 4, "caret: one undo entry per activation", undoEntries.length);
check(dom.bold.getAttribute("aria-pressed") === "false", "caret: Bold stays unpressed");
check(dom.second.style.fontWeight === "bold", "caret: other elements are untouched");

/* No update ever carried both the on and the off value. */
requests.forEach(function (request, index) {
  const keys = stylesOf(request);
  check(keys.length === 1, "request " + index + " is a single coherent change", keys);
});

console.log("issue_3877_slides_format_toggle_offline: " + checks + " checks passed, " +
  requests.length + " requests, " + undoEntries.length + " undo entries");
