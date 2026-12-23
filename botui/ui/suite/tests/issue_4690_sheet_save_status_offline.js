#!/usr/bin/env node
"use strict";
/*
 * #4690 — offline regression for the Sheets save/source-update/calculation UI.
 *
 * Loads the real model + renderer in a tiny DOM, exercises the save reply and
 * /api/sheet/save-status shapes (in-place, sibling, pending retry, conflict,
 * read-only copy action, honest calculation states), the saveSheet fetch
 * wiring, the shared office-save-outcome conflict mapping and locale parity.
 * Run: node botui/ui/suite/tests/issue_4690_sheet_save_status_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
const requestedKeys = new Set();
const missingKeys = [];

function parseFtl(rel) {
  const map = {};
  for (const line of read(rel).split(/\r?\n/)) {
    if (!line.trim() || line.trimStart().startsWith("#")) continue;
    const m = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
    if (m) map[m[1]] = m[2].trim();
  }
  return map;
}
function plain(value) { return JSON.parse(JSON.stringify(value)); }
function placeholders(text) {
  const found = new Set();
  const rx = /\{\s*\$([A-Za-z0-9_]+)\s*\}/g;
  let m;
  while ((m = rx.exec(text))) found.add(m[1]);
  return Array.from(found).sort();
}

class El {
  constructor(tag, doc) {
    Object.assign(this, {
      tagName: String(tag || "div").toUpperCase(), ownerDocument: doc, id: "", className: "",
      attributes: {}, dataset: {}, children: [], parentNode: null, _text: "", _listeners: {},
    });
  }
  get textContent() { return this._text + this.children.map((c) => c.textContent).join(""); }
  set textContent(value) { this._text = String(value); this.children = []; }
  get firstChild() { return this.children[0] || null; }
  setAttribute(key, value) {
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
    if (key === "class") this.className = String(value);
  }
  getAttribute(key) { return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null; }
  removeAttribute(key) { delete this.attributes[key]; }
  appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
  removeChild(child) {
    const i = this.children.indexOf(child);
    if (i >= 0) this.children.splice(i, 1);
    child.parentNode = null;
    return child;
  }
  insertBefore(child, ref) {
    child.parentNode = this;
    const i = ref ? this.children.indexOf(ref) : -1;
    if (i >= 0) this.children.splice(i, 0, child); else this.children.push(child);
    return child;
  }
  addEventListener(type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); }
  dispatchEvent(event) {
    event.target = event.target || this;
    let node = this;
    while (node) {
      (node._listeners[event.type] || []).forEach((h) => h(event));
      if (!event.bubbles) break;
      node = node.parentNode;
    }
    return !event.defaultPrevented;
  }
  click() {
    this.dispatchEvent({
      type: "click", target: this, bubbles: true, defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
    });
  }
  _matches(selector) {
    if (selector.startsWith(".")) return (" " + this.className + " ").includes(" " + selector.slice(1) + " ");
    if (selector.startsWith("#")) return this.id === selector.slice(1);
    if (selector.startsWith("[") && selector.endsWith("]")) {
      return Object.prototype.hasOwnProperty.call(this.attributes, selector.slice(1, -1).split("=")[0]);
    }
    return false;
  }
  querySelector(selector) {
    for (const child of this.children) {
      if (child._matches(selector)) return child;
      const nested = child.querySelector(selector);
      if (nested) return nested;
    }
    return null;
  }
  querySelectorAll(selector, out) {
    const list = out || [];
    for (const child of this.children) {
      if (child._matches(selector)) list.push(child);
      child.querySelectorAll(selector, list);
    }
    return list;
  }
}
function makeDocument() {
  const doc = {
    _listeners: {},
    createElement: (tag) => new El(tag, doc),
    getElementById: (id) => doc.body.querySelector("#" + id),
    querySelectorAll: (selector) => doc.body.querySelectorAll(selector, []),
    addEventListener(type, handler) { (doc._listeners[type] = doc._listeners[type] || []).push(handler); },
  };
  doc.head = new El("head", doc);
  doc.body = new El("body", doc);
  return doc;
}
function makeSandbox() {
  const doc = makeDocument();
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite, encodeURIComponent,
    document: doc,
    _timers: new Map(), _nextTimer: 1,
    setTimeout(fn, ms) { const id = context._nextTimer++; context._timers.set(id, { fn, ms }); return id; },
    clearTimeout(id) { context._timers.delete(id); },
    _windowListeners: {},
    addEventListener(type, handler) { (context._windowListeners[type] = context._windowListeners[type] || []).push(handler); },
    emitWindow(type, detail) {
      (context._windowListeners[type] || []).forEach((h) => h({ type, detail }));
    },
    CustomEvent: function (name, init) {
      this.type = name;
      this.detail = init && init.detail;
      this.bubbles = !!(init && init.bubbles);
      this.defaultPrevented = false;
      this.preventDefault = function () { this.defaultPrevented = true; };
    },
  };
  context.window = context;
  context.globalThis = context;
  context.httpx = {};
  context.catalogs = {};
  context.gbT = function (key, fallback, params) {
    requestedKeys.add(key);
    const catalog = context.catalogs[context.currentLocale || "en"] || {};
    let text = catalog[key];
    if (text === undefined) {
      missingKeys.push(key);
      text = fallback || key;
    }
    if (params) {
      Object.keys(params).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
    }
    return text;
  };
  for (const locale of LOCALES) {
    context.catalogs[locale] = parseFtl("botlib/locales/" + locale + "/sheet-save-status.ftl");
  }
  context.currentLocale = "en";
  context.doc = doc;
  context.ctx = (host) => ({
    body: host,
    foreign: false,
    inst: { windowId: "sheet", loadedSheet: { id: "sheet-1" }, sheetId: "sheet-1", body: host },
  });
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/js/constants/05a1_save_status_model.js"), context, { filename: "05a1_save_status_model.js" });
  vm.runInContext(read("botui/ui/suite/sheet/js/constants/05a2_save_status.js"), context, { filename: "05a2_save_status.js" });
  return context;
}
function makeHost(doc) {
  const host = doc.createElement("div");
  host.id = "window-body-sheet";
  const content = doc.createElement("div");
  content.id = "sheet-content";
  host.appendChild(content);
  doc.body.appendChild(host);
  return { host, content };
}

async function testModelAndRenderer() {
  const s = makeSandbox();
  const { host, content } = makeHost(s.doc);
  const ctx = s.ctx(host);
  const M = s.SheetSaveStatusModel;

  const inPlace = M.normalize({
    source_update: { state: "updated_in_place", persisted_draft: true, source_updated: true, destination: "drive/budget.xlsx", retry: null, copy_action: null },
    calculation: { state: "cached_unverified", verified_fresh: false, formula_cells: 3, missing_cache: 0 },
  });
  assert.strictEqual(inPlace.source_update.state, "updated_in_place");
  assert.strictEqual(inPlace.source_update.source_updated, true);
  assert.strictEqual(inPlace.calculation.state, "cached_unverified");
  assert.strictEqual(inPlace.calculation.verified_fresh, false);

  const sibling = M.normalizeSourceUpdate({ write_back: { state: "ok", path: "drive/budget.gbsheet.xlsx", in_place: false }, model_saved: true });
  assert.strictEqual(sibling.state, "saved_sibling");
  assert.strictEqual(sibling.source_updated, false);
  assert.strictEqual(sibling.destination, "drive/budget.gbsheet.xlsx");
  assert.strictEqual(M.sourceTone(sibling), "is-warn");
  assert.ok(M.sourceLines(sibling).some((l) => l.key === "sheet-save-status-sibling"));

  const missing = M.normalizeCalculation({ calculation: { state: "missing_cache", missing_cache: 4, verified_fresh: true } });
  assert.strictEqual(missing.state, "missing_cache");
  assert.strictEqual(missing.verified_fresh, false);
  assert.strictEqual(M.calculationSpec(missing).params.count, 4);
  assert.strictEqual(M.normalizeCalculation({}).state, "not_checked");
  assert.strictEqual(M.normalizeCalculation({ calculation: { state: "cached_unverified", verified_fresh: true } }).verified_fresh, false);
  assert.strictEqual(M.isRealSheetId("sheet-1"), true);
  assert.strictEqual(M.isRealSheetId("current"), false);

  const pending = M.normalizeSourceUpdate({ write_back: { state: "pending_retry", path: "drive/budget.xlsx", code: "timed_out", attempts: 2, next_retry_in_ms: 700 }, model_saved: true });
  assert.strictEqual(pending.state, "pending_retry");
  assert.strictEqual(pending.retry.code, "write_timeout");
  assert.strictEqual(pending.retry.next_retry_in_ms, 700);

  const conflict = M.normalizeSourceUpdate({ source_update: { state: "conflict", persisted_draft: true, destination: "drive/budget.xlsx", retry: { code: "conflict", attempts: 1, terminal: true } } });
  assert.strictEqual(M.sourceTitleSpec(conflict).key, "sheet-save-status-title-conflict");
  assert.strictEqual(M.sourceTone(conflict), "is-error");
  assert.strictEqual(conflict.copy_action, null);

  const denied = M.normalizeSourceUpdate({ write_back: { state: "failed", path: "drive/budget.xlsx", code: "write_denied", attempts: 1 }, model_saved: true });
  assert.strictEqual(denied.state, "failed");
  assert.deepStrictEqual(plain(denied.copy_action), { action: "save_copy", destination: "drive/budget.gbsheet.xlsx", reason: "source_read_only" });

  // Refusal payloads without a save state must not render a green "saved" strip.
  assert.strictEqual(s.SheetSaveStatus.report({ success: false, error: "quota" }, ctx), null);
  assert.ok(!host.__sheetSaveStatusBar);

  const bar = s.SheetSaveStatus.report({
    id: "sheet-1",
    success: true,
    model_saved: true,
    source_update: { state: "updated_in_place", persisted_draft: true, source_updated: true, destination: "drive/budget.xlsx", retry: null, copy_action: null },
    calculation: { state: "cached_unverified", verified_fresh: false, formula_cells: 2, missing_cache: 0 },
  }, ctx);
  assert.strictEqual(bar.parentNode, content);
  assert.strictEqual(content.firstChild, bar);
  assert.strictEqual(bar.getAttribute("role"), "status");
  assert.strictEqual(bar.getAttribute("aria-live"), "polite");
  assert.strictEqual(bar.getAttribute("data-source-update"), "updated_in_place");
  assert.strictEqual(bar.getAttribute("data-calculation"), "cached_unverified");
  assert.strictEqual(bar.getAttribute("data-verified-fresh"), "false");
  assert.strictEqual(bar.getAttribute("data-sheet-id"), "sheet-1");
  assert.ok(bar.className.includes("is-ok"));
  assert.ok(bar.textContent.includes("Saved"));
  assert.ok(bar.textContent.includes("Updated opened file: drive/budget.xlsx"));
  assert.ok(bar.textContent.includes("Calculation: formula results are cached and unverified — not freshly calculated."));
  assert.strictEqual(bar.querySelector(".sheet-save-status-copy-action"), null);

  // Read-only source: failed tone, exact copy destination, copy action + hook.
  let noticed = null;
  s.sheetNotify = function (message, isError) { noticed = { message, isError }; };
  s.SheetSaveStatus.report({
    id: "sheet-1",
    success: false,
    model_saved: true,
    source_update: { state: "failed", persisted_draft: true, source_updated: false, destination: "drive/budget.xlsx", retry: { code: "write_denied", attempts: 1, terminal: true }, copy_action: { action: "save_copy", destination: "drive/budget.gbsheet.xlsx", reason: "source_read_only" } },
    calculation: { state: "no_formulas", verified_fresh: false },
  }, ctx);
  assert.ok(bar.className.includes("is-error"));
  assert.ok(bar.textContent.includes("Save failed"));
  assert.ok(bar.textContent.includes("Write to drive/budget.xlsx failed (write_denied); edits remain in the working model"));
  assert.ok(bar.textContent.includes("Copy destination: drive/budget.gbsheet.xlsx"));
  assert.ok(bar.textContent.includes("Calculation: no formulas in this workbook."));
  const copyBtn = bar.querySelector(".sheet-save-status-copy-action");
  assert.ok(copyBtn);
  let copied = null;
  bar.addEventListener("gb-sheet-save-copy", (event) => { copied = event.detail; });
  copyBtn.click();
  const expectedDetail = { action: "save_copy", destination: "drive/budget.gbsheet.xlsx", reason: "source_read_only", sheetId: "sheet-1",
    source_update: M.normalizeSourceUpdate({ source_update: { state: "failed", persisted_draft: true, destination: "drive/budget.xlsx", retry: { code: "write_denied", attempts: 1, terminal: true }, copy_action: { action: "save_copy", destination: "drive/budget.gbsheet.xlsx", reason: "source_read_only" } } }) };
  assert.deepStrictEqual(plain(copied), plain(expectedDetail));
  assert.strictEqual(noticed.message, "Copy destination: drive/budget.gbsheet.xlsx");
  assert.strictEqual(noticed.isError, false);

  // Dismiss removes the strip.
  bar.querySelector(".sheet-save-status-dismiss").click();
  assert.ok(!host.__sheetSaveStatusBar);
  assert.strictEqual(bar.parentNode, null);

  // Pending retry schedules a save-status poll and then shows the real outcome.
  s.fetchCalls = [];
  s.fetch = function (url, opts) {
    s.fetchCalls.push({ url, opts });
    return Promise.resolve({
      ok: true,
      json: () => Promise.resolve({
        id: "sheet-1",
        pending: false,
        write_back: { state: "ok", path: "drive/budget.xlsx", in_place: true, attempts: 2 },
        source_update: { state: "updated_in_place", persisted_draft: true, source_updated: true, destination: "drive/budget.xlsx", retry: null, copy_action: null },
        calculation: { state: "cached_unverified", verified_fresh: false },
      }),
    });
  };
  const pbar = s.SheetSaveStatus.report({
    id: "sheet-1",
    success: false,
    model_saved: true,
    source_update: { state: "pending_retry", persisted_draft: true, source_updated: false, destination: "drive/budget.xlsx", retry: { code: "storage_failed", attempts: 1, next_retry_in_ms: 500 }, copy_action: null },
    calculation: { state: "not_checked", verified_fresh: false },
  }, ctx);
  assert.ok(pbar.className.includes("is-warn"));
  assert.ok(pbar.textContent.includes("Save pending retry"));
  assert.ok(pbar.textContent.includes("Write to drive/budget.xlsx pending retry (storage_failed, attempt 1)"));
  assert.ok(pbar.textContent.includes("Calculation: freshness not checked."));
  assert.strictEqual(s._timers.size, 1);
  const pendingTimer = Array.from(s._timers.values())[0];
  s._timers.clear();
  pendingTimer.fn();
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));
  assert.strictEqual(s.fetchCalls.length, 1);
  assert.strictEqual(s.fetchCalls[0].url, "/api/sheet/save-status?id=sheet-1");
  assert.deepStrictEqual(plain(s.fetchCalls[0].opts), { credentials: "same-origin" });
  assert.strictEqual(pbar.getAttribute("data-source-update"), "updated_in_place");
  assert.strictEqual(pbar.getAttribute("data-calculation"), "cached_unverified");
  assert.strictEqual(pbar.getAttribute("data-verified-fresh"), "false");
  assert.ok(pbar.textContent.includes("Updated opened file: drive/budget.xlsx"));
  assert.strictEqual(s._timers.size, 0);

  // Locale change re-renders every live strip through the same keys.
  s.currentLocale = "pt-BR";
  s.emitWindow("gb-sheet-locale", { locale: "pt-BR" });
  assert.ok(pbar.textContent.includes("Arquivo aberto atualizado: drive/budget.xlsx"));
  assert.ok(pbar.textContent.includes("Cálculo: resultados de fórmulas em cache e não verificados — não recalculados agora."));
}

async function testSaveSheetWiring() {
  const doc = makeDocument();
  const notices = [];
  const reports = [];
  const toasts = [];
  const ctx = { body: new El("div", doc), foreign: false, inst: { loadedSheet: { id: "sheet-1" }, sheetId: "sheet-1" } };
  const context = {
    console, Promise, JSON, Object, Array, String, Number, Error, Date, Math,
    document: doc, window: null, htmx: {},
    _sheetCtx: () => ctx,
    getLiveSheetId: () => "sheet-1",
    _q: () => null,
    sheetNotify: (msg, isError) => toasts.push({ msg, isError }),
    SheetDefaults: { SheetAPI: { flush: () => Promise.resolve() } },
    SheetSaveStatus: { report: (body, c, opts) => reports.push({ body, c, opts }) },
    GBOfficeSaveNotice: { show: (body, opts) => notices.push({ body, opts }) },
    fetch: null,
  };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/sheet-inline/01_sidebar_b.js"), context, { filename: "01_sidebar_b.js" });
  assert.strictEqual(typeof context.saveSheet, "function");

  const pendingReply = {
    id: "sheet-1", success: false, model_saved: true, code: "sheet_write_back_pending",
    error: "the write is pending retry",
    write_back: { state: "pending_retry", path: "drive/budget.xlsx", code: "storage_failed", attempts: 1, next_retry_in_ms: 500 },
    source_update: { state: "pending_retry", persisted_draft: true, source_updated: false, destination: "drive/budget.xlsx", retry: { code: "storage_failed", attempts: 1, next_retry_in_ms: 500 }, copy_action: null },
    calculation: { state: "cached_unverified", verified_fresh: false },
  };
  context.fetch = () => Promise.resolve({ ok: false, status: 502, json: () => Promise.resolve(pendingReply) });
  await context.saveSheet({});
  assert.strictEqual(reports.length, 1);
  assert.strictEqual(reports[0].body, pendingReply);
  assert.strictEqual(reports[0].opts.status, 502);
  assert.strictEqual(notices.length, 1);
  assert.strictEqual(notices[0].body.success, false);
  assert.deepStrictEqual(plain(notices[0].body.source_update), plain(pendingReply.source_update));
  assert.ok(toasts.some((t) => t.isError && t.msg.includes("pending retry")));
  assert.strictEqual(toasts.filter((t) => t.isError).length, 1);

  reports.length = 0; notices.length = 0; toasts.length = 0;
  const okReply = {
    id: "sheet-1", success: true, model_saved: true, message: "Saved",
    write_back: { state: "ok", path: "drive/budget.xlsx", in_place: true, attempts: 1 },
    source_update: { state: "updated_in_place", persisted_draft: true, source_updated: true, destination: "drive/budget.xlsx", retry: null, copy_action: null },
    calculation: { state: "cached_unverified", verified_fresh: false },
  };
  context.fetch = () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(okReply) });
  const saved = await context.saveSheet({});
  assert.strictEqual(saved, true);
  assert.strictEqual(reports.length, 1);
  assert.strictEqual(reports[0].body, okReply);
  assert.strictEqual(reports[0].opts, undefined);
  assert.strictEqual(notices.length, 1);
  assert.strictEqual(notices[0].body, okReply);
  assert.strictEqual(toasts.length, 0);
}

function testOfficeSaveOutcome() {
  const context = { window: null, console };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/js/office-save-outcome.js"), context, { filename: "office-save-outcome.js" });
  const conflict = context.GBOfficeOutcome.normalize({ success: false, write_back: { state: "failed", path: "drive/budget.xlsx", code: "conflict", attempts: 1 } });
  assert.strictEqual(conflict.ok, false);
  assert.strictEqual(conflict.fidelity, "not_written");
  assert.strictEqual(conflict.reason, "source_conflict");
  assert.ok(context.GBOfficeOutcome.REASON_KEYS.source_conflict);
  for (const locale of LOCALES) {
    const ftl = parseFtl("botlib/locales/" + locale + "/office-save.ftl");
    assert.ok(ftl["office-save-reason-source-conflict"], locale + " missing source-conflict reason");
  }
}

function assertLocaleParity() {
  const en = parseFtl("botlib/locales/en/sheet-save-status.ftl");
  for (const key of requestedKeys) {
    assert.ok(en[key], "en catalog missing requested key " + key);
  }
  for (const locale of LOCALES) {
    const catalog = parseFtl("botlib/locales/" + locale + "/sheet-save-status.ftl");
    for (const key of Object.keys(en)) {
      assert.ok(catalog[key], locale + " missing key " + key);
      assert.deepStrictEqual(placeholders(catalog[key]), placeholders(en[key]), locale + " placeholder mismatch for " + key);
    }
  }
}

(async function main() {
  let passed = 0;
  const run = async (name, fn) => {
    try {
      await fn();
      passed += 1;
      console.log("[PASS] " + name);
    } catch (error) {
      console.error("[FAIL] " + name + " :: " + (error && error.stack ? error.stack : error));
      process.exitCode = 1;
    }
  };
  await run("model + renderer status states, copy action, polling, locale", testModelAndRenderer);
  await run("saveSheet reports 502/200 status before notice", testSaveSheetWiring);
  await run("office-save-outcome maps source conflict", testOfficeSaveOutcome);
  await run("requested keys present in every locale with matching placeholders", async () => {
    assert.strictEqual(missingKeys.length, 0, "missing keys: " + missingKeys.join(", "));
    assertLocaleParity();
  });
  if (!process.exitCode) console.log("\nAll " + passed + " tests passed.");
})();
