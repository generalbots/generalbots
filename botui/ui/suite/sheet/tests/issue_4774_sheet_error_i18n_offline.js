#!/usr/bin/env node
"use strict";
/*
 * #4774 — offline regression for localized Sheet load errors:
 * standalone sheet loads/ensures the shared i18n runtime without re-running it
 * inside the desktop shell, 404/error/permission codes map to localized title,
 * hint and retry strings, and the boot loader carries HTTP status/code into the
 * error state so desktop /sheet never shows the raw English server message.
 * Run: node botui/ui/suite/sheet/tests/issue_4774_sheet_error_i18n_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const SHEET = path.join(ROOT, "botui/ui/suite/sheet");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const parseFtl = (rel) => {
  const map = {};
  for (const line of read(rel).split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const index = trimmed.indexOf("=");
    if (index > 0) map[trimmed.slice(0, index).trim()] = trimmed.slice(index + 1).trim();
  }
  return map;
};

class El {
  constructor(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.children = [];
    this.attributes = {};
    this.style = {};
    this.className = "";
    this.id = "";
    this.textContent = "";
    this._listeners = {};
  }
  setAttribute(name, value) {
    this.attributes[name] = String(value);
    if (name === "id") this.id = String(value);
  }
  getAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
  }
  appendChild(child) {
    this.children.push(child);
    return child;
  }
  addEventListener(type, fn) {
    (this._listeners[type] = this._listeners[type] || []).push(fn);
  }
  click() {
    (this._listeners.click || []).forEach((fn) => fn({ target: this }));
  }
}

function makeDocument(readyState) {
  const listeners = {};
  const written = [];
  const doc = {
    readyState: readyState || "complete",
    _written: written,
    _listeners: listeners,
    createElement(tag) { return new El(tag); },
    getElementById() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    removeEventListener(type, fn) {
      const list = listeners[type] || [];
      const index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    },
    write(html) { written.push(String(html)); },
  };
  doc.head = new El("head");
  doc.documentElement = new El("html");
  doc.body = new El("body");
  return doc;
}

function makeWindow(doc) {
  const listeners = {};
  const win = {
    document: doc,
    _listeners: listeners,
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    removeEventListener(type, fn) {
      const list = listeners[type] || [];
      const index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    },
    dispatch(type, detail) {
      (listeners[type] || []).slice().forEach((fn) => fn({ type: type, detail: detail || {} }));
    },
  };
  win.window = win;
  return win;
}

function translator(catalog) {
  return function (key, fallback, params) {
    let text = Object.prototype.hasOwnProperty.call(catalog, key) ? catalog[key] : fallback;
    if (text === undefined || text === null) text = fallback || key;
    text = String(text);
    if (params && typeof params === "object") {
      Object.keys(params).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  };
}

function loadGlobal(win, rel) {
  const sandbox = {
    window: win,
    document: win.document,
    console: console,
    Error: Error,
    Number: Number,
    String: String,
    Object: Object,
    Array: Array,
    RegExp: RegExp,
    parseInt: parseInt,
    CustomEvent: function CustomEvent(name, init) {
      this.type = name;
      this.detail = init && init.detail;
    },
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  return sandbox;
}

// --- all ten locales carry the error/permission/retry/hint keys ---
const enUx = parseFtl("botlib/locales/en/sheet-ux.ftl");
for (const locale of LOCALES) {
  const ux = parseFtl("botlib/locales/" + locale + "/sheet-ux.ftl");
  const common = parseFtl("botlib/locales/" + locale + "/common.ftl");
  const backlog = parseFtl("botlib/locales/" + locale + "/ui-hardcoded-backlog.ftl");
  const runtime = parseFtl("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
  for (const key of ["sheet-load-failed", "sheet-permission-signin", "sheet-permission-denied", "sheet-not-found"]) {
    assert.ok(ux[key], locale + " sheet-ux.ftl defines " + key);
  }
  assert.ok(common["action-retry"], locale + " defines action-retry");
  assert.ok(backlog["sheet-save-nothing-open"], locale + " defines sheet-save-nothing-open");
  assert.ok(runtime["sheet-open-failed-kept"], locale + " defines sheet-open-failed-kept");
  if (locale !== "en") {
    assert.notStrictEqual(ux["sheet-not-found"], enUx["sheet-not-found"],
      locale + " localizes the sheet-not-found title");
  }
}

// --- standalone sheet loads the shared i18n runtime before Sheet modules ---
const html = read("botui/ui/suite/sheet/sheet.html");
const loaderTag = '<script src="/suite/sheet/sheet-inline/00_i18n_runtime.js"></script>';
assert.ok(html.includes(loaderTag), "sheet.html includes the standalone i18n runtime loader");
assert.ok(html.indexOf(loaderTag) < html.indexOf("10_i18n.js"),
  "i18n runtime loader runs before SheetI18n");
assert.ok(html.indexOf(loaderTag) < html.indexOf("01_sidebar_a.js"),
  "i18n runtime loader runs before Sheet error helpers");
assert.ok(!html.includes('<script src="/suite/js/i18n.js'),
  "sheet.html does not re-execute i18n.js inside desktop windows");
assert.ok(!html.includes('<script src="/suite/js/i18n-elements.js'),
  "sheet.html does not re-execute i18n-elements.js inside desktop windows");

const loaderSource = read("botui/ui/suite/sheet/sheet-inline/00_i18n_runtime.js");
assert.ok(loaderSource.includes("/suite/js/i18n.js") &&
  loaderSource.includes("/suite/js/i18n-elements.js"));
assert.ok(loaderSource.includes("window.WindowManager"),
  "loader skips document.write when injected into the desktop shell");

function testRuntimeLoader() {
  // Standalone parse: both shared scripts are written synchronously in order.
  {
    const doc = makeDocument("loading");
    const win = makeWindow(doc);
    loadGlobal(win, "botui/ui/suite/sheet/sheet-inline/00_i18n_runtime.js");
    assert.strictEqual(doc._written.length, 1, "standalone writes the runtime scripts once");
    assert.ok(doc._written[0].indexOf("/suite/js/i18n.js") >= 0);
    assert.ok(doc._written[0].indexOf("/suite/js/i18n-elements.js") >= 0);
    assert.ok(doc._written[0].indexOf("/suite/js/i18n.js") <
      doc._written[0].indexOf("/suite/js/i18n-elements.js"));
    assert.strictEqual(doc.head.children.length, 0, "no dynamic scripts when document.write is used");
  }
  // Desktop shell already has the full runtime: no-op, no duplicate init.
  {
    const doc = makeDocument("complete");
    const win = makeWindow(doc);
    win.i18n = { tOr: () => "", translatePage() {} };
    win.gbT = () => "";
    win.__gbI18nShared = { t: () => "", translatePage() {} };
    loadGlobal(win, "botui/ui/suite/sheet/sheet-inline/00_i18n_runtime.js");
    assert.strictEqual(doc._written.length, 0);
    assert.strictEqual(doc.head.children.length, 0, "desktop runtime is not loaded twice");
  }
  // A window with i18n.js but no element translator repairs only the missing part.
  {
    const doc = makeDocument("complete");
    const win = makeWindow(doc);
    win.i18n = { tOr: () => "" };
    win.gbT = () => "";
    win.__gbI18nShared = { t: () => "" };
    loadGlobal(win, "botui/ui/suite/sheet/sheet-inline/00_i18n_runtime.js");
    assert.strictEqual(doc.head.children.length, 1);
    assert.ok(doc.head.children[0].src.indexOf("i18n-elements.js") >= 0);
  }
  // Late-injected standalone fragment (not parsing) loads i18n.js then elements.
  {
    const doc = makeDocument("complete");
    const win = makeWindow(doc);
    loadGlobal(win, "botui/ui/suite/sheet/sheet-inline/00_i18n_runtime.js");
    assert.strictEqual(doc.head.children.length, 1);
    assert.ok(doc.head.children[0].src.indexOf("i18n.js") >= 0);
    win.i18n = { tOr: () => "" };
    win.gbT = () => "";
    win.__gbI18nShared = { t: () => "" };
    doc.head.children[0].onload();
    assert.strictEqual(doc.head.children.length, 2);
    assert.ok(doc.head.children[1].src.indexOf("i18n-elements.js") >= 0);
  }
}

testRuntimeLoader();

// --- localized error mapping and live re-localization of the error card ---
function testErrorLocalization() {
  const ptCatalog = Object.assign(
    {},
    parseFtl("botlib/locales/pt-BR/sheet-ux.ftl"),
    parseFtl("botlib/locales/pt-BR/common.ftl"),
    parseFtl("botlib/locales/pt-BR/ui-hardcoded-backlog.ftl"),
    parseFtl("botlib/locales/pt-BR/ui-apps-runtime.ftl"),
  );
  const pt = translator(ptCatalog);

  const doc = makeDocument("complete");
  const win = makeWindow(doc);
  loadGlobal(win, "botui/ui/suite/sheet/js/modules-sheet-advanced/10_i18n.js");
  const sheet = loadGlobal(win, "botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js");

  // Without a loaded runtime, codes still map to the English catalog fallback
  // instead of leaking the raw server string "Sheet not found".
  assert.strictEqual(
    sheet.gbSheetLoadErrorMessage({ message: "Sheet not found" }),
    "This workbook was not found.",
    "raw 404 message maps to the sheet-not-found fallback");
  assert.strictEqual(
    sheet.gbSheetLoadErrorMessage({ status: 404 }),
    "This workbook was not found.");
  assert.strictEqual(
    sheet.gbSheetLoadErrorMessage({ status: 401 }),
    "Sign in to open this workbook.");
  assert.strictEqual(
    sheet.gbSheetLoadErrorMessage({ status: 403 }),
    "You do not have permission to open this workbook.");
  assert.strictEqual(
    sheet.gbSheetLoadErrorMessage({ status: 500 }),
    "The spreadsheet could not be loaded.");

  // Standalone runtime initializes later: the card starts with the English
  // fallback, then repaints title/hint/retry when translations become ready.
  const host = new El("div");
  let retries = 0;
  sheet.gbSheetShowLoadError(host, {
    message: "Sheet not found",
    onRetry: function () { retries += 1; },
  });
  assert.strictEqual(host.children.length, 1);
  const box = host.children[0];
  assert.strictEqual(box.getAttribute("role"), "alert");
  const title = box.children[0];
  const hint = box.children[1];
  const retry = box.children[2];
  assert.strictEqual(title.textContent, "This workbook was not found.");
  assert.strictEqual(hint.textContent,
    "Nothing was opened and nothing can be saved. The Drive file is unchanged.");
  assert.strictEqual(retry.textContent, "Retry");

  win.i18n = { tOr: pt, translatePage() {}, setLocale() {}, getLocale: () => "pt-BR" };
  win.gbT = pt;
  win.dispatch("localeChanged", { locale: "pt-BR" });
  assert.strictEqual(title.textContent, ptCatalog["sheet-not-found"]);
  assert.strictEqual(title.textContent, "Esta pasta de trabalho não foi encontrada.");
  assert.strictEqual(hint.textContent, ptCatalog["sheet-save-nothing-open"]);
  assert.strictEqual(retry.textContent, ptCatalog["action-retry"]);
  retry.click();
  assert.strictEqual(retries, 1, "localized Retry keeps the retry action");

  // Status/code mapping uses the same locale for the other load failures.
  assert.strictEqual(sheet.gbSheetLoadErrorMessage({ status: 401 }), ptCatalog["sheet-permission-signin"]);
  assert.strictEqual(sheet.gbSheetLoadErrorMessage({ status: 403 }), ptCatalog["sheet-permission-denied"]);
  assert.strictEqual(sheet.gbSheetLoadErrorMessage({ status: 500 }), ptCatalog["sheet-load-failed"]);
  assert.strictEqual(sheet.gbSheetLoadErrorMessage({ code: "sheet_not_found" }), ptCatalog["sheet-not-found"]);

  // Preserving the previous workbook localizes its kept-open hint too.
  const keptHost = new El("div");
  sheet.gbSheetShowLoadError(keptHost, {
    message: "Sheet not found",
    preserveHost: true,
    onRetry: function () {},
  });
  assert.strictEqual(keptHost.children[0].children[0].textContent, ptCatalog["sheet-not-found"]);
  assert.strictEqual(keptHost.children[0].children[1].textContent, ptCatalog["sheet-open-failed-kept"]);
}

testErrorLocalization();

// --- boot/deeplink carry HTTP status/code into the error card ---
const bootJs = read("botui/ui/suite/sheet/sheet-inline/02_boot.js");
assert.ok(bootJs.includes("function sheetHttpError(r, body)"));
assert.ok(bootJs.includes("err.status = r.status;") && bootJs.includes("err.code = (body && body.code) || '';"));
assert.ok(bootJs.includes("status: (err && err.status) || 0"));
assert.ok(bootJs.includes("code: (err && err.code) || ''"));
assert.ok(bootJs.includes("loadErrorStatus") && bootJs.includes("loadErrorCode"));
const deeplinkJs = read("botui/ui/suite/sheet/sheet-inline/03_deeplink.js");
assert.ok(deeplinkJs.includes("err.status = r.status;") && deeplinkJs.includes("err.code ="));
assert.ok(deeplinkJs.includes("gbSheetLoadErrorMessage"));

console.log("#4774 sheet error i18n checks passed");
