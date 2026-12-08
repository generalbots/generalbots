"use strict";

var h = require("./00_harness");

var NOTICE = "botui/ui/suite/sheet/js/constants/05a_recalc_warning.js";
var SHEET_API = "botui/ui/suite/sheet/js/constants/05_sheet_api.js";
var SHEET_HTML = "botui/ui/suite/sheet/sheet.html";
var SHEET_CSS = "botui/ui/suite/sheet/css/18_recalc_warning.css";
var CELLS_RS = "botserver/crates/botsheet-core/src/types/requests/cells.rs";
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var KEYS = [
  "sheet-recalc-warning-title",
  "sheet-recalc-warning-body",
  "sheet-recalc-warning-more",
  "sheet-recalc-warning-cap",
  "sheet-recalc-warning-cycle",
  "sheet-recalc-warning-dismiss",
];

function contains(relPath, needle, msg) {
  h.assert(
    h.readRepo(relPath).indexOf(needle) !== -1,
    (msg || "source must contain") + " <" + needle + "> in " + relPath
  );
}

/** Tiny DOM: nodes keep children, ids resolve by walking the body. */
function makeNode(tag) {
  var el = {
    tagName: String(tag || "div").toUpperCase(), id: "", className: "", type: "",
    style: {}, attrs: {}, handlers: {}, childNodes: [], parentNode: null,
    appendChild: function (child) {
      if (child) { child.parentNode = el; el.childNodes.push(child); }
      return child;
    },
    insertBefore: function (child, before) {
      var at = before ? el.childNodes.indexOf(before) : -1;
      if (child) child.parentNode = el;
      if (at < 0) el.childNodes.push(child); else el.childNodes.splice(at, 0, child);
      return child;
    },
    removeChild: function (child) {
      var at = el.childNodes.indexOf(child);
      if (at >= 0) el.childNodes.splice(at, 1);
      if (child) child.parentNode = null;
      return child;
    },
    setAttribute: function (name, value) {
      el.attrs[name] = String(value);
      if (name === "id") el.id = String(value);
    },
    getAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(el.attrs, name) ? el.attrs[name] : null;
    },
    addEventListener: function (name, fn) { el.handlers[name] = fn; },
    click: function () { if (el.handlers.click) el.handlers.click({}); },
    querySelector: function () { return null; },
  };
  Object.defineProperty(el, "textContent", {
    get: function () {
      if (typeof el._text === "string") return el._text;
      return el.childNodes.map(function (child) { return child && child.textContent ? child.textContent : ""; }).join(" ");
    },
    set: function (value) { el._text = String(value == null ? "" : value); },
  });
  Object.defineProperty(el, "firstChild", { get: function () { return el.childNodes[0] || null; } });
  return el;
}

function find(node, id) {
  if (!node) return null;
  if (node.id === id) return node;
  for (var i = 0; i < node.childNodes.length; i += 1) {
    var hit = find(node.childNodes[i], id);
    if (hit) return hit;
  }
  return null;
}

function makeDom() {
  var body = makeNode("body");
  var host = makeNode("div");
  host.id = "sheet-content";
  body.appendChild(host);
  var document = {
    readyState: "complete",
    body: body,
    documentElement: { getAttribute: function () { return "en"; }, setAttribute: function () {} },
    createElement: makeNode,
    getElementById: function (id) { return find(body, id); },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    addEventListener: function () {},
  };
  return { document: document, host: host, body: body };
}

/** A thenable that settles immediately, so the shipped promise chain runs in-test. */
function Sync(value) {
  return {
    then: function (fn) {
      if (value && typeof value.then === "function") return value.then(fn);
      try { return Sync(fn(value)); } catch (error) { return Failed(error); }
    },
    catch: function () { return this; },
  };
}
function Failed(error) {
  return {
    then: function () { return this; },
    catch: function (fn) {
      try { return Sync(fn(error)); } catch (next) { return Failed(next); }
    },
  };
}

function makeSandbox(dom, reply) {
  var sandbox = {
    document: dom.document,
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    addEventListener: function () {},
    console: { error: function () {}, debug: function () {}, log: function () {} },
    gbT: function (key, fallback, params) {
      if (!params) return fallback;
      return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
        return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
      });
    },
    fetch: function (url, options) {
      return Sync({
        ok: /\/api\/sheet\/cell$/.test(String(url)),
        json: function () { return Sync(reply); },
      });
    },
    SheetDefaults: {
      WORKSHEET_INDEX: 0,
      getActiveSheetInstance: function () { return null; },
      currentSheetId: function () { return "sheet-1"; },
      parseCellRef: function (ref) {
        var m = /^([A-Z]+)(\d+)$/.exec(String(ref));
        if (!m) return null;
        var col = 0;
        for (var i = 0; i < m[1].length; i += 1) col = col * 26 + (m[1].charCodeAt(i) - 64);
        return { row: parseInt(m[2], 10) - 1, col: col - 1 };
      },
    },
  };
  sandbox.window = sandbox;
  return sandbox;
}

var CAP_REPLY = {
  id: "sheet-1", success: true, seq: 4,
  recalc: {
    evaluated: 1000, hit_cap: true,
    skipped: [
      { key: "1,1", row: 1, col: 1, reason: "cap" },
      { key: "2,2", row: 2, col: 2, reason: "cap" },
      { key: "0,3", row: 0, col: 3, sheet: "Sheet2", reason: "cycle" }
    ]
  }
};

h.test("#3309 a capped recalculation renders the skipped cells and the reply is not a refusal", function () {
  var dom = makeDom();
  var sandbox = makeSandbox(dom, CAP_REPLY);
  h.loadModules([
    "sheet/js/constants/05_sheet_api.js",
    "sheet/js/constants/05a_recalc_warning.js",
  ], sandbox);

  var out = sandbox.SheetDefaults.SheetAPI.updateCell("B2", "=SUM(A1:A10)");
  h.assert(out && typeof out.then === "function", "updateCell still returns a promise-like reply");

  var banner = dom.document.getElementById("sheet-recalc-warning");
  h.assert(banner, "the skipped report must reach the page as a warning");
  h.assertEqual(banner.getAttribute("role"), "status", "the warning is a status region");
  h.assertEqual(banner.getAttribute("aria-live"), "polite", "the warning is announced politely");

  var text = banner.textContent;
  h.assert(text.indexOf("3") !== -1, "the warning carries the count :: <" + text + ">");
  h.assert(text.indexOf("B2") !== -1 && text.indexOf("C3") !== -1,
    "the warning names the skipped edited-sheet cells :: <" + text + ">");
  h.assert(text.indexOf("Sheet2!D1") !== -1,
    "a skipped cell on another worksheet keeps its sheet name :: <" + text + ">");
  h.assert(text.indexOf("BOTSHEET_MAX_RECALC_CELLS") !== -1,
    "the cap hint names the setting that raises it :: <" + text + ">");
  h.assert(text.indexOf("reference cycle") !== -1,
    "a cycle member is reported with its own reason :: <" + text + ">");
  h.assertEqual(banner.parentNode, dom.host, "the warning sits above the grid, not off-page");
});

h.test("#3309 the warning clears on a complete pass and survives a refusal", function () {
  var dom = makeDom();
  var replied = CAP_REPLY;
  var sandbox = makeSandbox(dom, replied);
  sandbox.fetch = function () {
    return Sync({
      ok: replied.success === true,
      json: function () { return Sync(replied); },
    });
  };
  h.loadModules([
    "sheet/js/constants/05_sheet_api.js",
    "sheet/js/constants/05a_recalc_warning.js",
  ], sandbox);
  var api = sandbox.SheetDefaults.SheetAPI;

  api.updateCell("B2", "=SUM(A1:A10)");
  h.assert(dom.document.getElementById("sheet-recalc-warning"), "cap warning shown");

  replied = { ok: false, error: "Recalculation refused: too many dependent formulas" };
  api.updateCell("B3", "=SUM(A1:A10)");
  h.assert(dom.document.getElementById("sheet-recalc-warning"),
    "a refused edit must not erase the previous pass's warning");

  replied = { id: "sheet-1", success: true, seq: 5, recalc: { evaluated: 12, hit_cap: false, skipped: [] } };
  api.updateCell("B4", "=SUM(A1:A10)");
  h.assert(!dom.document.getElementById("sheet-recalc-warning"),
    "a complete pass removes the warning");
});

h.test("#3309 the shipped page loads the report renderer and the API reads the wire field", function () {
  contains(SHEET_HTML, "js/constants/05a_recalc_warning.js",
    "sheet.html must load the recalculation report module");
  contains(SHEET_HTML, "css/18_recalc_warning.css", "sheet.html must load its stylesheet");
  contains(SHEET_API, "window.SheetRecalcWarning.report(out)",
    "the single cell-write path must surface the report");
  contains(NOTICE, "recalc.skipped", "the renderer documents the wire field it reads");
  contains(CELLS_RS, "pub recalc: RecalcReport,", "the wire field is always serialised");
  contains(CELLS_RS, "pub skipped: Vec<SkippedCell>,", "the reply names every skipped cell");
  contains(CELLS_RS, "success: true,", "the capped edit is accepted, not refused");
  var css = h.readRepo(SHEET_CSS);
  h.assert(!/:\s*#[0-9a-fA-F]{3,8}/.test(css), "the warning stylesheet uses --id-* tokens, not raw hex");
  h.assert(css.indexOf("var(--id-warn)") !== -1, "the warning uses the warn token");
});

h.staticTest("#3309 every locale carries the recalculation warning strings", function () {
  LOCALES.forEach(function (locale) {
    var rel = "botlib/locales/" + locale + "/ui-apps-runtime.ftl";
    var catalog = h.readRepo(rel);
    KEYS.forEach(function (key) {
      h.assert(new RegExp("^" + key + "\\s*=\\s*\\S", "m").test(catalog),
        rel + " must define " + key);
    });
  });
});

h.note("#3309: the cap is a report, not a refusal — botsheet-core keeps the cell at its " +
  "previous value and answers success:true with recalc.skipped; the sheet names those " +
  "cells in a warning strip. The refusal path that restores the old value is the " +
  "memory-budget preflight (400), a different condition.");

module.exports = {};
