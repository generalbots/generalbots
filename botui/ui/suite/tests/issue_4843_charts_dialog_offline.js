#!/usr/bin/env node
"use strict";
/*
 * #4843 — offline regression for the Charts dialog category removal, the
 * model-persisted new-column notices and the 2-category May/June authoring
 * path. Run:
 *   node botui/ui/suite/tests/issue_4843_charts_dialog_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "slides", "modules");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(name) { return fs.readFileSync(path.join(MODULES, name), "utf8"); }

function Element(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.children = [];
  this.parentNode = null;
  this.attrs = {};
  this.listeners = {};
  this.style = { setProperty: function () {} };
  this.className = "";
  this._text = "";
  this.value = "";
  this.disabled = false;
  this.type = "";
}
Object.defineProperty(Element.prototype, "textContent", {
  get: function () { return this._text; },
  set: function (value) {
    this._text = value === null || value === undefined ? "" : String(value);
    this.children.forEach(function (child) { child.parentNode = null; });
    this.children = [];
  }
});
Element.prototype.appendChild = function (child) {
  if (!child) return child;
  if (child.parentNode && typeof child.parentNode.removeChild === "function") {
    child.parentNode.removeChild(child);
  }
  child.parentNode = this;
  this.children.push(child);
  return child;
};
Element.prototype.removeChild = function (child) {
  const at = this.children.indexOf(child);
  if (at >= 0) this.children.splice(at, 1);
  if (child) child.parentNode = null;
  return child;
};
Element.prototype.setAttribute = function (name, value) {
  this.attrs[name] = String(value);
};
Element.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
};
Element.prototype.addEventListener = function (type, handler) {
  if (!this.listeners[type]) this.listeners[type] = [];
  this.listeners[type].push(handler);
};
Element.prototype.emit = function (type) {
  (this.listeners[type] || []).slice().forEach(function (handler) {
    handler({ type: type, target: this });
  }, this);
};
Element.prototype.click = function () {
  if (this.disabled) return;
  this.emit("click");
};
Element.prototype.focus = function () {};
Element.prototype.querySelectorAll = function () { return []; };
Element.prototype.querySelector = function () { return null; };

const documentStub = {
  cookie: "",
  activeElement: null,
  listeners: {},
  body: new Element("body"),
  createElement: function (tag) { return new Element(tag); },
  addEventListener: function (type, handler) {
    if (!this.listeners[type]) this.listeners[type] = [];
    this.listeners[type].push(handler);
  },
  removeEventListener: function (type, handler) {
    const list = this.listeners[type] || [];
    const at = list.indexOf(handler);
    if (at >= 0) list.splice(at, 1);
  },
  getElementById: function () { return null; },
  querySelector: function () { return null; },
  querySelectorAll: function () { return []; }
};

const savedCalls = [];
const sandbox = {
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Promise: Promise,
  Date: Date,
  isFinite: isFinite,
  decodeURIComponent: decodeURIComponent,
  document: documentStub,
  localStorage: {
    getItem: function () { return null; },
    setItem: function () {}
  }
};
sandbox.window = sandbox;
vm.createContext(sandbox);
["75_charts_state.js", "76_charts_style.js", "81_charts_dialog.js", "82_charts_editor.js"].forEach(function (name) {
  vm.runInContext(read(name), sandbox, { filename: name });
});
const C = sandbox.GBSlidesCharts;
const E = C.editor;
C.columnChart = {
  newElementId: function () { return "el_test_4843"; },
  geometryFor: function () { return { x: 80, y: 80, width: 520, height: 310, rotation: 0 }; },
  saveNew: function (working, holder, api, slideIndex) {
    savedCalls.push({
      slideIndex: slideIndex,
      categories: working.categories.slice(),
      values: working.series[0].values.slice(),
      name: working.series[0].name,
      elementId: holder.elementId
    });
    api.setStatus("slides-charts-status-saved", "Chart saved");
    holder.saved = working;
    return Promise.resolve({ success: true });
  }
};

function descendants(node) {
  let out = [];
  (node.children || []).forEach(function (child) {
    out.push(child);
    out = out.concat(descendants(child));
  });
  return out;
}
function bodyDescendants() { return descendants(documentStub.body); }
function hasClass(node, name) {
  return String(node.className || "").split(/\s+/).indexOf(name) >= 0;
}
function byClass(name) {
  return bodyDescendants().filter(function (node) { return hasClass(node, name); });
}
function byKey(key) {
  return bodyDescendants().filter(function (node) {
    return node.getAttribute("data-i18n") === key;
  });
}
function rows() {
  return byClass("gbch-grid-row").filter(function (row) {
    return !hasClass(row, "gbch-grid-head");
  });
}
function categoryInputs() {
  return rows().map(function (row) {
    return descendants(row).filter(function (node) {
      return node.tagName === "INPUT" && node.type === "text";
    })[0];
  });
}
function valueInputs() {
  return rows().map(function (row) {
    return descendants(row).filter(function (node) {
      return node.tagName === "INPUT" && node.type === "number";
    });
  });
}
function setInput(input, value) {
  input.value = String(value);
  input.emit("input");
  input.emit("change");
}

const dialog = E.open(null, 1);
check(!!dialog, "new chart dialog opens");
check(byClass("gbch-dialog").length === 1, "dialog mounted");
check(rows().length === 3, "new chart starts with 3 categories");
check(byClass("gbch-local-note").length === 0,
  "model-persisted new column chart hides the stale local-only note");
check(byClass("gbch-deferred-note").length === 0,
  "model-persisted new column chart hides the stale deferred-native note");
check(byKey("slides-charts-remove-category").length === 3,
  "each category row exposes a remove-category control");
check(rows().every(function (row) { return row.children.length === 2; }),
  "category cell wrapper keeps one grid child per category plus series");
check(rows().every(function (row) {
  return hasClass(row.children[0], "gbch-grid-cell") &&
    descendants(row.children[0]).some(function (node) { return node.tagName === "INPUT"; }) &&
    descendants(row.children[0]).some(function (node) { return node.tagName === "BUTTON"; });
}), "category input and remove button share the category grid cell");

const cats = categoryInputs();
const vals = valueInputs();
const seriesName = byClass("gbch-grid-head")[0].children
  .map(function (cell) { return descendants(cell); })
  .reduce(function (all, list) { return all.concat(list); }, [])
  .filter(function (node) { return node.tagName === "INPUT" && node.type === "text"; })[0];
check(!!seriesName && seriesName.value === "Series 1", "default series header input found");
setInput(seriesName, "Units");
setInput(cats[0], "May");
setInput(cats[1], "June");
setInput(vals[0][0], "3");
setInput(vals[1][0], "8");
setInput(vals[2][0], "0");
const removeThird = rows()[2].children[0].children
  .filter(function (node) { return node.tagName === "BUTTON"; })[0];
check(!!removeThird && removeThird.getAttribute("data-i18n") === "slides-charts-remove-category" &&
  removeThird.getAttribute("aria-label") === "Remove category 3",
  "third category remove control is labelled with its row number");
removeThird.click();
check(rows().length === 2, "removing a category deletes the second fixture row");
const afterRemoveCats = categoryInputs();
const afterRemoveVals = valueInputs();
check(afterRemoveCats[0].value === "May" && afterRemoveCats[1].value === "June",
  "remaining 2 category labels survive removal");
check(afterRemoveVals.length === 2 && String(afterRemoveVals[0][0].value) === "3" &&
  String(afterRemoveVals[1][0].value) === "8",
  "remaining series values follow the removed category row");
check(byClass("gbch-local-note").length === 0 &&
  byClass("gbch-deferred-note").length === 0,
  "structural redraw keeps the stale notices hidden");

const save = byKey("slides-charts-save")[0];
check(!!save, "Save chart button found");
save.click();
check(savedCalls.length === 1, "new column save uses the model persistence path");
check(savedCalls[0].slideIndex === 1 && savedCalls[0].name === "Units" &&
  JSON.stringify(savedCalls[0].categories) === JSON.stringify(["May", "June"]) &&
  JSON.stringify(savedCalls[0].values) === JSON.stringify([3, 8]),
  "dialog saves exact May/June Units [3,8] without a forced Q3 row");
check(byClass("gbch-dialog-status")[0].textContent === "Chart saved",
  "save status is reported by the model save path");

const remainingRemove = rows()[1].children[0].children
  .filter(function (node) { return node.tagName === "BUTTON"; })[0];
remainingRemove.click();
check(rows().length === 1, "second removal leaves one category");
const lastRemove = rows()[0].children[0].children
  .filter(function (node) { return node.tagName === "BUTTON"; })[0];
check(lastRemove.disabled === true, "last category remove control is disabled");
const beforeLastClick = rows().length;
lastRemove.click();
check(rows().length === beforeLastClick, "last category cannot be removed");

const editorSource = read("82_charts_editor.js");
check(editorSource.indexOf("slides-charts-remove-category-n") >= 0 &&
  editorSource.indexOf("isPersistedColumn") >= 0,
  "editor wires category removal and persisted-column note condition");
const localeRoot = path.join(SUITE, "..", "..", "..", "botlib", "locales");
const localeFiles = fs.readdirSync(localeRoot).map(function (locale) {
  return path.join(localeRoot, locale, "slides-charts.ftl");
}).filter(function (file) { return fs.existsSync(file); });
check(localeFiles.length >= 10 && localeFiles.every(function (file) {
  const text = fs.readFileSync(file, "utf8");
  return text.indexOf("slides-charts-remove-category =") >= 0 &&
    text.indexOf("slides-charts-remove-category-n =") >= 0;
}), "category removal aria labels exist in every locale");

if (failures.length) {
  console.error(`#4843 dialog checks failed: ${failures.length} (passed ${passed})`);
  process.exit(1);
}
console.log(`#4843 dialog checks passed: ${passed}`);
