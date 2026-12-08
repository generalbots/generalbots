"use strict";
/*
 * #3301 — a refused DOCX write-back must be visible in the Docs UI.
 *
 * The server already answers a save whose patch cannot be applied with
 * `success:true`, `fidelity:"model_only"`, `fidelity_reason:
 * "doc_save_fidelity_refused"`, the untouched object in `untouched_source` and
 * the typed per-paragraph reasons in `docx_patch.warnings`
 * (botdocs/src/storage_save_back/payload.rs:127-152). This harness runs the
 * shipped `office-save-outcome.js` + `office-save-notice.js` in a Node vm and
 * asserts what the person actually sees.
 *
 * Run: node botui/ui/suite/tests/3301_docs_refusal_notice_test.js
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

var registry = { officeSaveStatus: new El("div") };
registry.officeSaveStatus.id = "officeSaveStatus";

var document = {
  head: new El("head"),
  body: new El("body"),
  createElement: function (tag) { return new El(tag); },
  getElementById: function (id) { return registry[id] || null; }
};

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
var Outcome = sandbox.window.GBOfficeOutcome;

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

/* The exact shape `describe_unwritten_source` + `SaveBackError::FidelityRefused`
 * produce for a `.docx` whose paragraph list drifted. */
function refusal(overrides) {
  var body = {
    id: "doc-1",
    success: true,
    target: { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: false },
    overwrote: false,
    previous_size: 4096,
    new_size: 2048,
    fidelity: "model_only",
    fidelity_reason: "doc_save_fidelity_refused",
    untouched_source: { bucket: "u.gbai", path: "report.docx", in_place: false },
    docx_patch: {
      preserved: 0,
      re_emitted: 0,
      warnings: [{ code: "paragraph_count_drift", source: 11, model: 12 }]
    },
    message: "Saved to docs/u/doc-1.json (the opened file report.docx was left untouched)"
  };
  if (overrides) Object.keys(overrides).forEach(function (k) { body[k] = overrides[k]; });
  return body;
}

test("a refused write-back is never shown as a green success", function () {
  Notice.show(refusal(), { app: "docs" });
  var text = visibleText();
  assert(host().hidden === false, "the notice must be visible");
  assert(host().className.indexOf("is-ok") === -1, "a refusal must not render as is-ok :: " + host().className);
  assert(host().className.indexOf("is-warn") !== -1, "a refusal must render as is-warn :: " + host().className);
  assert(text.indexOf("Saved with a warning") !== -1, "degraded title missing :: " + text);
  assert(
    text.indexOf("the Drive file was not updated") !== -1,
    "the notice must state that the Drive file was not updated :: " + text
  );
  assert(
    text.indexOf("may be lost") === -1,
    "a refusal does not lose formatting in the file — it was not written :: " + text
  );
});

test("the notice names the file that was left untouched", function () {
  Notice.show(refusal(), { app: "docs" });
  var text = visibleText();
  assert(
    text.indexOf("left untouched: report.docx") !== -1,
    "the untouched Drive file must be named by the notice itself :: " + text
  );
});

test("the refusal reason is a sentence, not a machine code", function () {
  Notice.show(refusal(), { app: "docs" });
  var text = visibleText();
  assert(
    text.indexOf("doc_save_fidelity_refused") === -1,
    "the raw machine code must not reach the reader :: " + text
  );
  assert(text.indexOf("Why:") !== -1, "the reason line missing :: " + text);
});

test("the change that could not be preserved is named with its counts", function () {
  Notice.show(refusal(), { app: "docs" });
  var text = visibleText();
  assert(
    text.indexOf("could not be preserved") !== -1,
    "the section naming the unpreserved change is missing :: " + text
  );
  assert(text.indexOf("11") !== -1 && text.indexOf("12") !== -1, "both paragraph counts missing :: " + text);
  assert(
    text.indexOf("paragraph_count_drift") === -1,
    "the raw warning code must not reach the reader :: " + text
  );
  assert(
    text.indexOf("more warning") === -1,
    "a rendered patch warning must not be counted again :: " + text
  );
});

test("an unpatchable paragraph is named by number", function () {
  Notice.show(
    refusal({
      docx_patch: {
        preserved: 0,
        re_emitted: 0,
        warnings: [{ code: "unpatchable_paragraph", paragraph: 4 }]
      }
    }),
    { app: "docs" }
  );
  var text = visibleText();
  assert(text.indexOf("4") !== -1, "the paragraph number missing :: " + text);
  assert(text.indexOf("unpatchable_paragraph") === -1, "raw code leaked :: " + text);
});

test("an unreadable package says so instead of naming a paragraph", function () {
  Notice.show(
    refusal({
      docx_patch: {
        preserved: 0,
        re_emitted: 0,
        warnings: [{ code: "package_unreadable", detail: "docx_patch_not_a_package" }]
      }
    }),
    { app: "docs" }
  );
  var text = visibleText();
  assert(text.indexOf("package_unreadable") === -1, "raw code leaked :: " + text);
  assert(text.indexOf("could not be read") !== -1, "the unreadable package missing :: " + text);
});

test("an in-place DOCX patch is still a plain success", function () {
  Notice.show({
    id: "doc-2",
    success: true,
    target: { bucket: "u.gbai", path: "report.docx", in_place: true },
    fidelity: "in_place",
    docx_patch: { preserved: 9, re_emitted: 2, warnings: [] },
    message: "Saved to report.docx"
  }, { app: "docs" });
  var text = visibleText();
  assert(text.indexOf("Written in place: report.docx") !== -1, "in-place path missing :: " + text);
  assert(host().className.indexOf("is-ok") !== -1, "a clean patch stays a success :: " + host().className);
  assert(text.indexOf("could not be preserved") === -1, "nothing was refused :: " + text);
});

test("a document with no Drive file is not a refusal", function () {
  Notice.show({ id: "doc-3", success: true, fidelity: "model_only", message: "Saved" }, { app: "docs" });
  var text = visibleText();
  assert(host().className.indexOf("is-warn") === -1, "no untouched object means no refusal :: " + host().className);
  assert(text.indexOf("left untouched") === -1, "nothing was left untouched :: " + text);
});

test("every refusal code that reaches a 200 is a sentence", function () {
  ["docx_patch_refused", "doc_save_not_representable", "doc_save_regenerate_failed"].forEach(function (code) {
    Notice.show(refusal({ fidelity_reason: code }), { app: "docs" });
    var text = visibleText();
    assert(text.indexOf("Why:") !== -1, "reason line missing for " + code + " :: " + text);
    assert(text.indexOf(code) === -1, "raw code " + code + " leaked :: " + text);
    assert(host().className.indexOf("is-warn") !== -1, code + " must warn :: " + host().className);
  });
});

test("a rebuild reports its forcing warning as a sentence, not a code", function () {
  Notice.show({
    success: true,
    target: { bucket: "u.gbai", path: "report.docx", in_place: false },
    fidelity: "regenerated",
    reason: "paragraph_count_drift",
    docx_patch: {
      preserved: 0,
      re_emitted: 0,
      warnings: [{ code: "paragraph_count_drift", source: 11, model: 12 }]
    }
  }, { app: "docs" });
  var text = visibleText();
  assert(text.indexOf("paragraph_count_drift") === -1, "raw code leaked :: " + text);
  assert(text.indexOf("The file has 11") !== -1, "the drift is named with its counts :: " + text);
});

test("isDegraded reports the refusal to the editor status line", function () {
  var state = Outcome.normalize(refusal(), { app: "docs" });
  assert(state.untouched && state.untouched.path === "report.docx", "untouched_source not normalised");
  assert(Outcome.isDegraded(state) === true, "a refusal is a degraded save");
});

console.log("\n" + PASS + " passed, " + FAIL + " failed");
if (FAIL > 0) process.exit(1);
