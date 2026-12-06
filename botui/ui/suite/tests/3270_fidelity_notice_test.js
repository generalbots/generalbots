"use strict";
/*
 * #3270 — offline harness for the office save/export outcome notice.
 *
 * Loads `office-save-outcome.js` + `office-save-notice.js` in a tiny DOM and
 * asserts the contract cases: an in-place save, a copy, a degraded save, a
 * failed write (never shown as success), the sheet write-back state, and the
 * aria-live status wiring.
 *
 * Run: node botui/ui/suite/tests/3270_fidelity_notice_test.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE_DIR = path.resolve(__dirname, "..");
var SOURCES = [
  path.join(SUITE_DIR, "js", "office-save-outcome.js"),
  path.join(SUITE_DIR, "js", "office-save-notice.js")
].map(function (file) { return fs.readFileSync(file, "utf8"); });

var PASS = 0;
var FAIL = 0;

function test(name, fn) {
  try {
    fn();
    PASS++;
    console.log("[PASS] " + name);
  } catch (error) {
    FAIL++;
    console.log("[FAIL] " + name + " :: " + error.message);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "Assertion failed");
}

function El(tag) {
  this.tagName = tag || "div";
  this.id = "";
  this.className = "";
  this.hidden = false;
  this.attributes = {};
  this.children = [];
  this.parentNode = null;
  this._text = "";
  this._listeners = {};
}
Object.defineProperty(El.prototype, "textContent", {
  get: function () { return this._text; },
  set: function (value) {
    this._text = String(value);
    this.children = [];
  }
});
Object.defineProperty(El.prototype, "firstChild", {
  get: function () { return this.children.length ? this.children[0] : null; }
});
El.prototype.setAttribute = function (key, value) { this.attributes[key] = String(value); };
El.prototype.getAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
El.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
El.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  if (child.id) registry[child.id] = child;
  return child;
};
El.prototype.removeChild = function (child) {
  var index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  child.parentNode = null;
  return child;
};
El.prototype.addEventListener = function (type, handler) {
  this._listeners[type] = handler;
};
El.prototype.click = function () {
  if (this._listeners.click) this._listeners.click({ target: this });
};

var registry = {};

var document = {
  head: null,
  body: new El("body"),
  createElement: function (tag) { return new El(tag); },
  getElementById: function (id) { return registry[id] || null; }
};
document.head = new El("head");
document.body.parentNode = null;
registry["officeSaveStatus"] = new El("div");
registry["officeSaveStatus"].id = "officeSaveStatus";

var sandbox = {
  window: {
    gbT: function (key, fallback, params) {
      var text = fallback || key;
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    }
  },
  document: document,
  console: console,
  Object: Object,
  Array: Array,
  JSON: JSON,
  Number: Number,
  String: String,
  isFinite: isFinite
};
vm.createContext(sandbox);
SOURCES.forEach(function (source, index) {
  vm.runInContext(source, sandbox, { filename: "office-save-" + index + ".js" });
});

var Notice = sandbox.window.GBOfficeSaveNotice;

function host() {
  return document.getElementById("officeSaveStatus");
}

function textOf(node) {
  var parts = [node._text || ""];
  (node.children || []).forEach(function (child) { parts.push(textOf(child)); });
  return parts.join(" ");
}

function visibleText() {
  var el = host();
  return el.hidden ? "" : textOf(el);
}

test("the module is exposed", function () {
  assert(Notice && typeof Notice.show === "function", "GBOfficeSaveNotice.show missing");
  assert(typeof Notice.fromHeaders === "function", "GBOfficeSaveNotice.fromHeaders missing");
});

test("success in place names the written file and stays a success", function () {
  Notice.show({
    success: true,
    id: "doc-1",
    target: { bucket: "bot.gbai", path: "notes.docx", in_place: true },
    fidelity: "in_place",
    message: "Saved to notes.docx"
  }, { app: "docs" });
  var text = visibleText();
  assert(text.indexOf("Written in place: notes.docx") !== -1, "in-place path missing :: " + text);
  assert(text.indexOf("Fidelity: in place") !== -1, "in-place fidelity missing :: " + text);
  assert(text.indexOf("Save failed") === -1, "a successful save must not say it failed");
  assert(host().className.indexOf("is-ok") !== -1, "success state expected :: " + host().className);
});

test("a copy says the opened file is unchanged", function () {
  Notice.show({
    success: true,
    target: { bucket: "bot.gbai", path: "deck.gbslides.pptx", in_place: false },
    fidelity: "preserved"
  }, { app: "slides" });
  var text = visibleText();
  assert(text.indexOf("Written as a copy: deck.gbslides.pptx") !== -1, "copy path missing :: " + text);
  assert(text.indexOf("the opened file is unchanged") !== -1, "copy must state the original is untouched");
  assert(text.indexOf("Fidelity: preserved") !== -1, "preserved fidelity missing");
  assert(host().className.indexOf("is-ok") !== -1, "copy of a preserved package is a success");
});

test("a regenerated save is degraded and says why", function () {
  Notice.show({
    success: true,
    target: { bucket: "bot.gbai", path: "deck.gbslides.pptx", in_place: false },
    fidelity: "regenerated",
    reason: "structural_change",
    message: "Saved to deck.gbslides.pptx (the opened file was left untouched)"
  }, { app: "slides" });
  var text = visibleText();
  assert(text.indexOf("Saved with a warning") !== -1, "degraded title missing :: " + text);
  assert(text.indexOf("Fidelity: regenerated") !== -1, "regenerated fidelity missing");
  assert(text.indexOf("Why: the slide structure changed") !== -1, "reason missing :: " + text);
  assert(text.indexOf("Some formatting from the source may be lost.") !== -1, "warning line missing");
  assert(host().className.indexOf("is-warn") !== -1, "warn state expected :: " + host().className);
});

test("passthrough counts and typed warnings render", function () {
  Notice.show({
    success: true,
    target: { bucket: "bot.gbai", path: "budget.xlsx", in_place: true },
    fidelity: "preserved",
    cells_preserved: 12,
    cells_reemitted: 1,
    passthrough_warning_count: 2,
    warnings: ["rich_text_flattened", "formula_structure_lost"]
  }, { app: "sheet" });
  var text = visibleText();
  assert(text.indexOf("Cells kept byte-identical: 12") !== -1, "preserved count missing :: " + text);
  assert(text.indexOf("Cells re-emitted: 1") !== -1, "re-emitted count missing :: " + text);
  assert(text.indexOf("Rich text was flattened to plain text.") !== -1, "rich-text warning missing");
  assert(text.indexOf("shared/array structure was lost") !== -1, "formula warning missing");
  assert(host().className.indexOf("is-warn") !== -1, "typed warnings are a degradation");
});

test("a docs save that left the opened file untouched warns about it", function () {
  Notice.show({
    success: true,
    target: { bucket: "bot.gbai", path: "docs/contract.html", in_place: false },
    fidelity: "html",
    message: "Saved to docs/contract.html (the opened file contract.docx was left untouched: the format cannot carry the edit)"
  }, { app: "docs" });
  var text = visibleText();
  assert(text.indexOf("Saved with a warning") !== -1, "untouched source must not read as a clean save :: " + text);
  assert(text.indexOf("only the General Bots copy changed") !== -1, "html-only warning missing");
  assert(host().className.indexOf("is-warn") !== -1, "html-only is a warning");
});

test("a failed write is never a success banner", function () {
  Notice.show({ success: false, message: "HTTP 500" }, { app: "docs" });
  var text = visibleText();
  assert(text.indexOf("Save failed") !== -1, "failure title missing :: " + text);
  assert(text.indexOf("HTTP 500") !== -1, "failure detail missing :: " + text);
  assert(text.indexOf("Fidelity:") === -1, "a failed write reports no fidelity");
  assert(host().className.indexOf("is-error") !== -1, "error state expected :: " + host().className);
  assert(text.indexOf("Saved") === -1, "a failed write must not claim the file was saved");
});

test("a failed write-back marks the editor save as not written", function () {
  Notice.show({
    success: true,
    fidelity: "not_written",
    reason: "write_failed",
    message: "Presentation saved, but the Drive copy was not updated"
  }, { app: "slides" });
  var text = visibleText();
  assert(text.indexOf("Saved with a warning") !== -1, "not-written must not read as a plain success :: " + text);
  assert(text.indexOf("Fidelity: not written to Drive") !== -1, "not-written fidelity missing");
  assert(text.indexOf("the Drive file could not be written") !== -1, "write reason missing");
  assert(text.indexOf("the Drive file was not updated") !== -1, "not-written warning missing");
  assert(host().className.indexOf("is-warn") !== -1, "not-written is a warning");
});

test("the notice is a polite status region and can be dismissed", function () {
  Notice.show({ success: true, target: { path: "notes.docx", in_place: true }, fidelity: "in_place" });
  var el = host();
  assert(el.getAttribute("role") === "status", "role=status missing");
  assert(el.getAttribute("aria-live") === "polite", "aria-live=polite missing");
  assert(el.getAttribute("aria-atomic") === "true", "aria-atomic missing");
  assert(el.hidden === false, "notice must be visible after a save");
  var head = el.children[0];
  var dismiss = head.children[head.children.length - 1];
  assert(dismiss.getAttribute("aria-label") === "Dismiss save notice", "dismiss label missing");
  dismiss.click();
  assert(el.hidden === true, "dismiss must hide the notice");
  assert(el.children.length === 0, "dismiss must clear the notice body");
});

test("a sheet write-back state names the file and a failure stays a failure", function () {
  Notice.show({
    success: true,
    model_saved: true,
    write_back: { state: "ok", path: "budget.xlsx", in_place: true, attempts: 1 },
    message: "Saved to budget.xlsx"
  }, { app: "sheet" });
  var okText = visibleText();
  assert(okText.indexOf("Written in place: budget.xlsx") !== -1, "write_back ok target missing :: " + okText);

  Notice.show({
    success: false,
    model_saved: true,
    write_back: { state: "failed", code: "storage_failed", path: "budget.xlsx", attempts: 3 },
    message: "the write to budget.xlsx failed (storage_failed)"
  }, { app: "sheet" });
  var failedText = visibleText();
  assert(failedText.indexOf("Save failed") !== -1, "write_back failure must not read as saved :: " + failedText);
  assert(failedText.indexOf("the Drive file could not be written") !== -1, "write failure reason missing");
  assert(host().className.indexOf("is-error") !== -1, "write_back failure is an error");
});

test("a bare server message is shown without inventing a target", function () {
  Notice.show({
    success: true,
    message: "Saved as budget.gbsheet.xlsx (the opened file was left untouched: no source workbook was retained)"
  }, { app: "sheet" });
  var text = visibleText();
  assert(text.indexOf("Saved") !== -1, "server message missing :: " + text);
  assert(text.indexOf("budget.gbsheet.xlsx") !== -1, "server message must name the copy");
  assert(text.indexOf("The server did not report") === -1, "must not contradict a message that names the file");
});

test("an export reports the file and the package fidelity", function () {
  Notice.fromHeaders({
    "x-gb-xlsx-fidelity": "regenerated",
    "x-gb-xlsx-fidelity-reason": "non-ooxml-source",
    "x-gb-cells-preserved": "0"
  }, { filename: "budget.xlsx", app: "sheet" });
  var text = visibleText();
  assert(text.indexOf("Exported with a warning") !== -1, "degraded export title missing :: " + text);
  assert(text.indexOf("File: budget.xlsx") !== -1, "export filename missing");
  assert(text.indexOf("Fidelity: regenerated") !== -1, "export fidelity missing");
  assert(text.indexOf("the source file is not an OOXML package") !== -1, "export reason missing");
});

console.log("\nTOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
process.exitCode = FAIL > 0 ? 1 : 0;
