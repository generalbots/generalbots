#!/usr/bin/env node
"use strict";

/*
 * #3896 — Audience tools must render their real fields.
 *
 * Before the fix each panel died at its first form field:
 * `label.control = input` throws "Cannot set property control of
 * #<HTMLLabelElement> which has only a getter", so Q&A, Polls and Export
 * opened as empty shells (only the local-only notice). Modules 71-74 are
 * loaded here over a strict-mode DOM stub whose `control` property is a
 * getter only — the same shape the browser exposes — and each dialog is
 * opened and inspected for its fields, labels and empty states.
 *
 * Offline: no server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3896_slides_analytics_dialogs_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULE_DIR = path.join(SUITE, "slides", "modules");
const MODULES = [
  "66_analytics_state.js",
  "67_analytics_compute.js",
  "68_analytics_qa.js",
  "69_analytics_polls.js",
  "70_analytics_follow.js",
  "71_analytics_dialog.js",
  "72_analytics_panels_a.js",
  "73_analytics_panels_b.js",
  "74_analytics_init.js"
];
const FIELD_MODULES = [
  "71_analytics_dialog.js",
  "72_analytics_panels_a.js",
  "73_analytics_panels_b.js"
];
const CSS_PATH = path.join(SUITE, "slides", "slides-analytics.css");

let passed = 0;
let failed = 0;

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

/* ---------- minimal DOM ---------- */

const LABELABLE = ["INPUT", "SELECT", "TEXTAREA"];

function Element(tag) {
  this.nodeType = 1;
  this.tagName = String(tag || "div").toUpperCase();
  this.className = "";
  this.attributes = {};
  this.children = [];
  this.parentNode = null;
  this.listeners = {};
  this.style = {};
  this.dataset = {};
  this.value = "";
  this.checked = false;
  this.disabled = false;
  this.type = "";
  this.selected = false;
  this.min = "";
  this.max = "";
  this.step = "";
}

Object.defineProperty(Element.prototype, "control", {
  // Read-only, exactly like HTMLLabelElement.control. Assigning throws in
  // strict mode, which is the regression this test locks down.
  get() {
    for (const child of this.children) {
      if (child.nodeType === 1 && LABELABLE.indexOf(child.tagName) >= 0) return child;
    }
    return null;
  }
});

Object.defineProperty(Element.prototype, "textContent", {
  get() {
    return this.children.map(function (child) {
      return child.nodeType === 3 ? child.data : child.textContent;
    }).join("");
  },
  set(value) {
    this.children = [];
    this._text = String(value == null ? "" : value);
    if (this._text) this.children.push({ nodeType: 3, data: this._text });
  }
});

Element.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};

Element.prototype.removeChild = function (child) {
  const at = this.children.indexOf(child);
  if (at >= 0) this.children.splice(at, 1);
  child.parentNode = null;
  return child;
};

Element.prototype.setAttribute = function (name, value) {
  this.attributes[name] = String(value);
};

Element.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name)
    ? this.attributes[name]
    : null;
};

Element.prototype.hasAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name);
};

Element.prototype.addEventListener = function (type, fn) {
  if (!this.listeners[type]) this.listeners[type] = [];
  this.listeners[type].push(fn);
};

Element.prototype.removeEventListener = function (type, fn) {
  const rows = this.listeners[type] || [];
  const at = rows.indexOf(fn);
  if (at >= 0) rows.splice(at, 1);
};

Element.prototype.fire = function (type, event) {
  (this.listeners[type] || []).slice().forEach(function (fn) { fn(event || {}); });
};

Element.prototype.focus = function () {
  document.activeElement = this;
};

Element.prototype.querySelectorAll = function (selector) {
  const out = [];
  const parts = String(selector).split(",").map(function (part) { return part.trim(); });
  (function walk(node) {
    for (const child of node.children) {
      if (child.nodeType !== 1) continue;
      if (parts.some(function (part) { return matchesSimple(child, part); })) out.push(child);
      walk(child);
    }
  })(this);
  return out;
};

Element.prototype.elements = function () {
  const out = [];
  (function walk(node) {
    for (const child of node.children) {
      if (child.nodeType !== 1) continue;
      out.push(child);
      walk(child);
    }
  })(this);
  return out;
};

function attrMatches(el, cond) {
  const match = cond.match(/^([a-zA-Z-]+)(?:="([^"]*)")?$/);
  if (!match) return false;
  const has = el.hasAttribute(match[1]);
  return match[2] === undefined ? has : el.getAttribute(match[1]) === match[2];
}

function matchesSimple(el, part) {
  const tag = (part.match(/^[a-z]+/i) || [null])[0];
  if (tag && el.tagName !== tag.toUpperCase()) return false;
  const nots = [];
  const stripped = part.replace(/:not\(\[([^\]]+)\]\)/g, function (all, cond) {
    nots.push(cond);
    return "";
  });
  const conds = [];
  stripped.replace(/\[([^\]]+)\]/g, function (all, cond) {
    conds.push(cond);
    return all;
  });
  for (const cond of conds) if (!attrMatches(el, cond)) return false;
  for (const cond of nots) if (attrMatches(el, cond)) return false;
  return true;
}

const document = {
  readyState: "complete",
  activeElement: null,
  body: new Element("body"),
  createElement: function (tag) { return new Element(tag); },
  getElementById: function () { return null; },
  addEventListener: function () {},
  removeEventListener: function () {}
};

/* ---------- load the shipped modules ---------- */

function loadAnalytics() {
  const sandbox = {
    window: {},
    document: document,
    console: { log() {}, warn() {}, error() {} }
  };
  sandbox.window.document = document;
  sandbox.window.gbT = function (key, fallback) { return fallback; };
  const context = vm.createContext(sandbox);
  MODULES.forEach(function (rel) {
    vm.runInContext(fs.readFileSync(path.join(MODULE_DIR, rel), "utf8"), context, { filename: rel });
  });
  return sandbox.window.GBSlidesAnalytics;
}

const A = loadAnalytics();

function controlsOf(dialog) {
  return dialog.elements().filter(function (el) {
    return LABELABLE.indexOf(el.tagName) >= 0;
  });
}

function labelsOf(dialog) {
  return dialog.elements().filter(function (el) {
    return el.tagName === "LABEL";
  });
}

function byTag(dialog, tag) {
  return dialog.elements().filter(function (el) { return el.tagName === tag; });
}

function assertFieldSet(dialog, label) {
  const controls = controlsOf(dialog);
  check(controls.length > 0, label + " rendered a shell with no controls");
  for (const control of controls) {
    const wrapper = control.parentNode;
    const aria = control.getAttribute("aria-label");
    if (wrapper && wrapper.tagName === "LABEL") {
      check(wrapper.controlNode === control,
        label + " label.controlNode is not the control", wrapper.className);
      check(wrapper.control === control,
        label + " native label.control does not resolve the control", wrapper.className);
      check(wrapper.textContent.replace(/\s+/g, " ").trim().length > 0,
        label + " control has no visible label text", wrapper.className);
      check(wrapper.getAttribute("data-i18n") === null,
        label + " puts data-i18n on the label (would wipe the control)", wrapper.className);
      if (wrapper.className !== "sa-check") {
        const caption = wrapper.children[0];
        check(caption && caption.tagName === "SPAN" && caption.getAttribute("data-i18n"),
          label + " caption span is missing", wrapper.className);
        check(caption.textContent.replace(/\s+/g, " ").trim().length > 0,
          label + " caption is empty", wrapper.className);
      }
    } else {
      // The read-only CSV output box carries its own accessible name instead
      // of a <label>, which is how it stays out of the field grid.
      check(aria && aria.trim().length > 0,
        label + " control has neither a label nor an aria-label", control.tagName);
    }
  }
  return controls;
}

test("no module assigns the read-only label.control property", function () {
  FIELD_MODULES.forEach(function (rel) {
    const src = fs.readFileSync(path.join(MODULE_DIR, rel), "utf8");
    const assignment = src.match(/\.control\s*=(?!=)/);
    check(!assignment, rel + " still assigns label.control");
  });
});

test("Q&A dialog renders name, email, device, policy and question fields", function () {
  const dialog = A.open.qa().root;
  const controls = assertFieldSet(dialog, "Q&A");
  const inputs = byTag(dialog, "INPUT");
  const selects = byTag(dialog, "SELECT");
  const areas = byTag(dialog, "TEXTAREA");
  check(inputs.length === 3, "Q&A should have 3 text inputs (name, email, device)", inputs.length);
  check(selects.length === 1, "Q&A should have 1 attribution policy select", selects.length);
  check(areas.length === 1, "Q&A should have 1 question textarea", areas.length);
  check(areas[0].getAttribute("data-i18n-placeholder") === "slides-analytics-qa-question-placeholder",
    "question textarea has no placeholder key");
  const caption = areas[0].parentNode.textContent.replace(/\s+/g, " ").trim();
  check(caption.indexOf("Question") >= 0, "question textarea has no label", caption);
  const kinds = controls.map(function (el) { return el.parentNode.className; }).sort();
  check(kinds.join(",") === "sa-field,sa-field,sa-field,sa-field,sa-field",
    "Q&A fields are not all sa-field wrappers", kinds);
});

test("Q&A lists carry explicit empty states for queue, approved and archive", function () {
  const dialog = A.open.qa().root;
  const text = dialog.textContent.replace(/\s+/g, " ");
  check(text.indexOf("No questions here yet.") >= 0, "moderation queue empty state missing");
  check(text.indexOf("No approved questions yet.") >= 0, "approved empty state missing");
  check(text.indexOf("No answered questions yet.") >= 0, "answered archive empty state missing");
});

test("Polls dialog renders question, type and options fields", function () {
  const dialog = A.open.polls().root;
  assertFieldSet(dialog, "Polls");
  const inputs = byTag(dialog, "INPUT");
  const selects = byTag(dialog, "SELECT");
  const areas = byTag(dialog, "TEXTAREA");
  check(inputs.length === 1, "Polls should have 1 question input", inputs.length);
  check(selects.length === 1, "Polls should have 1 poll type select", selects.length);
  check(selects[0].children.length === 2, "poll type select needs both options",
    selects[0].children.map(function (o) { return o.value; }));
  check(areas.length === 1, "Polls should have 1 options textarea", areas.length);
  check(areas[0].getAttribute("data-i18n-placeholder") === "slides-analytics-polls-options-placeholder",
    "options textarea has no placeholder key");
  const text = dialog.textContent.replace(/\s+/g, " ");
  check(text.indexOf("No polls yet.") >= 0, "polls empty state missing");
});

test("Export dialog renders anonymise, retention and export choices", function () {
  const dialog = A.open.export().root;
  assertFieldSet(dialog, "Export");
  const inputs = byTag(dialog, "INPUT");
  check(inputs.length === 2, "Export should have a checkbox and a retention input", inputs.length);
  const box = inputs.filter(function (el) { return el.type === "checkbox"; })[0];
  const retention = inputs.filter(function (el) { return el.type === "number"; })[0];
  check(box, "anonymise checkbox missing");
  check(box.checked === true, "anonymise checkbox should start checked");
  check(box.parentNode.className === "sa-check", "anonymise checkbox wrapper is not sa-check");
  check(box.parentNode.textContent.indexOf("anonymise") >= 0,
    "anonymise checkbox has no label", box.parentNode.textContent);
  check(retention, "retention number input missing");
  check(retention.value === "90", "retention default is not 90", retention.value);
  check(retention.parentNode.textContent.indexOf("Retention") >= 0,
    "retention input has no label", retention.parentNode.textContent);
  const buttons = byTag(dialog, "BUTTON").map(function (el) { return el.textContent; });
  ["Apply retention", "Export viewers CSV", "Export summary CSV"].forEach(function (name) {
    check(buttons.indexOf(name) >= 0, "Export lacks the \"" + name + "\" action", buttons);
  });
});

test("every audience dialog has a labelled dialog container", function () {
  ["qa", "polls", "export"].forEach(function (name) {
    const dialog = A.open[name]();
    check(dialog.root.getAttribute("role") === "dialog", name + " root is not a dialog");
    check(dialog.root.getAttribute("aria-modal") === "true", name + " root is not modal");
    const titleId = dialog.root.getAttribute("aria-labelledby");
    check(titleId, name + " dialog has no aria-labelledby");
    const title = dialog.root.elements().filter(function (el) { return el.id === titleId; })[0];
    check(title && title.textContent.trim().length > 0, name + " dialog title is empty");
    check(dialog.body.children.length > 1, name + " body holds only a notice");
  });
});

test("44px touch targets are declared for the audience fields", function () {
  const css = fs.readFileSync(CSS_PATH, "utf8");
  check(/\.sa-field input[^{]*\{[^}]*min-height:\s*44px/.test(css),
    "text fields have no 44px min-height");
  check(/\.sa-field input[^{]*\{[^}]*max-width:\s*100%/.test(css),
    "text fields can overflow the dialog");
  check(/\.sa-check[^{]*\{[^}]*min-height:\s*44px/.test(css),
    "checkbox row has no 44px min-height");
});

test("a panel redraw receives the dialog API, not the bare body element", function () {
  const dialog = A.open.qa();
  let seen = null;
  A.redraw(dialog, function (api, state) { seen = { api: api, state: state }; });
  check(seen && seen.api === dialog, "redraw passes the body element instead of the dialog API");
  check(seen && seen.api && seen.api.body && seen.api.setStatus,
    "the redraw target has no body/setStatus members");
});

console.log("\nTOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
process.exitCode = failed > 0 ? 1 : 0;
