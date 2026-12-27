#!/usr/bin/env node
"use strict";
/*
 * #4690/#4691/#4693 — offline regression for localized Sheets refusal/status
 * reason codes: save-back failures (derived/untraceable references, conflict,
 * write_denied, retry), calculation_not_checked reasons, copy destination
 * errors, admission/resource refusals and the normal save failure notice.
 * Run: node botui/ui/suite/tests/issue_4690_sheet_refusal_ui_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
const DEST = "drive/budget.gbsheet.xlsx";
function parseFtl(rel) {
  const map = {};
  for (const line of read(rel).split(/\r?\n/)) {
    if (!line.trim() || line.trimStart().startsWith("#")) continue;
    const m = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
    if (m) map[m[1]] = m[2].trim();
  }
  return map;
}
function placeholders(text) {
  return Array.from(new Set(Array.from(text.matchAll(/\{\s*\$?([A-Za-z0-9_]+)\s*\}/g), (m) => m[1]))).sort();
}
function plain(value) { return JSON.parse(JSON.stringify(value)); }
function tick() { return new Promise((resolve) => setImmediate(resolve)); }
async function settle() { await tick(); await tick(); await tick(); }

class El {
  constructor(tag, doc) {
    Object.assign(this, {
      tagName: String(tag || "div").toUpperCase(), nodeType: 1, ownerDocument: doc, id: "", className: "",
      attributes: {}, dataset: {}, children: [], parentNode: null, _text: "", _listeners: {},
      disabled: false, hidden: false, isConnected: true,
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
    this.dispatchEvent({ type: "click", target: this, bubbles: true, defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; } });
  }
  _matches(selector) {
    if (selector.includes(",")) return false;
    if (selector.startsWith(".")) return (" " + this.className + " ").includes(" " + selector.slice(1) + " ");
    if (selector.startsWith("#")) return this.id === selector.slice(1);
    if (selector.startsWith("[") && selector.endsWith("]")) {
      return Object.prototype.hasOwnProperty.call(this.attributes, selector.slice(1, -1));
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
function makeDoc() {
  const doc = { _listeners: {}, createElement: (tag) => new El(tag, doc),
    getElementById: (id) => doc.body.querySelector("#" + id),
    querySelectorAll: (selector) => doc.body.querySelectorAll(selector, []),
    addEventListener(type, handler) { (doc._listeners[type] = doc._listeners[type] || []).push(handler); } };
  doc.head = new El("head", doc);
  doc.body = new El("body", doc);
  return doc;
}
function makeSandbox(scripts) {
  const doc = makeDoc();
  const requested = new Set();
  const missing = [];
  const catalogs = {};
  for (const locale of LOCALES) {
    catalogs[locale] = Object.assign({},
      parseFtl("botlib/locales/" + locale + "/sheet-save-status.ftl"),
      parseFtl("botlib/locales/" + locale + "/office-save.ftl"));
  }
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite, encodeURIComponent,
    document: doc, doc, _timers: new Map(), _nextTimer: 1,
    setTimeout(fn, ms) { const id = context._nextTimer++; context._timers.set(id, { fn, ms }); return id; },
    clearTimeout(id) { context._timers.delete(id); },
    _windowListeners: {},
    addEventListener(type, handler) { (context._windowListeners[type] = context._windowListeners[type] || []).push(handler); },
    CustomEvent: function (name, init) {
      this.type = name; this.detail = init && init.detail; this.bubbles = !!(init && init.bubbles);
      this.defaultPrevented = false; this.preventDefault = function () { this.defaultPrevented = true; };
    },
    currentLocale: "en",
    gbT(key, fallback, params) {
      requested.add(key);
      const catalog = catalogs[context.currentLocale] || {};
      let text = catalog[key];
      if (text === undefined) { missing.push(key); text = fallback || key; }
      if (params) {
        Object.keys(params).forEach((name) => {
          text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
        });
      }
      return text;
    },
    catalogs, requested, missing,
  };
  context.window = context;
  context.globalThis = context;
  context.httpx = {};
  vm.createContext(context);
  for (const script of scripts) {
    vm.runInContext(read(script), context, { filename: path.basename(script) });
  }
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
function statusSandbox() {
  return makeSandbox([
    "botui/ui/suite/sheet/js/constants/05a1_save_status_model.js",
    "botui/ui/suite/sheet/js/constants/05a2_save_status.js",
  ]);
}
function noticeSandbox() {
  return makeSandbox([
    "botui/ui/suite/js/office-save-outcome.js",
    "botui/ui/suite/js/office-save-notice.js",
  ]);
}
function failedPayload(code, opts) {
  const options = opts || {};
  const update = Object.assign({
    state: code === "conflict" ? "conflict" : "failed",
    persisted_draft: true, source_updated: false, destination: "drive/budget.xlsx",
    retry: { code, attempts: options.attempts || 1, terminal: true }, copy_action: null,
  }, options.source_update || {});
  if (code === "write_denied" && !options.source_update) {
    update.copy_action = { action: "save_copy", destination: DEST, reason: "source_read_only" };
  }
  return Object.assign({
    id: "sheet-1", success: false, model_saved: true,
    source_update: update,
    calculation: { state: "no_formulas", verified_fresh: false },
    error: options.error || ("Write failed (" + code + ")"),
  }, options.extra || {});
}
function assertReported(s, ctx, payload) {
  return s.SheetSaveStatus.report(payload, ctx);
}

async function testStatusReasons() {
  const s = statusSandbox();
  const { host } = makeHost(s.doc);
  const ctx = { body: host, foreign: false, inst: { windowId: "sheet", loadedSheet: { id: "sheet-1" }, sheetId: "sheet-1", body: host } };
  const M = s.SheetSaveStatusModel;
  const expectations = {
    write_denied: ["read-only", "Save a copy"],
    produce_failed: ["derived or untraceable", "Remove or simplify"],
    link_revoke_failed: ["shared links", "Retry the save"],
    conflict: ["changed on Drive", "Reload the latest Drive file"],
    storage_failed: ["Drive storage", "automatic retry"],
    write_timeout: ["timed out", "automatic retry"],
    retry_exhausted: ["scheduled upload attempts", "automatic retry"],
  };
  for (const [code, needles] of Object.entries(expectations)) {
    const bar = assertReported(s, ctx, failedPayload(code));
    assert.strictEqual(bar.getAttribute("data-source-update"), code === "conflict" ? "conflict" : "failed");
    for (const needle of needles) {
      assert.ok(bar.textContent.includes(needle), code + " missing status reason/next step: " + needle + " :: " + bar.textContent);
    }
  }
  const derived = assertReported(s, ctx, failedPayload("produce_failed", { error: "cell Sheet1!A1 references defined name 'Rate'" }));
  assert.ok(derived.textContent.includes("defined name, structured table, spill/array range"));
  const untraceable = assertReported(s, ctx, failedPayload("produce_failed", { error: "cell Sheet1!A1 references defined name 'Rate', which cannot be traced offline" }));
  assert.ok(untraceable.textContent.includes("cannot be traced offline"));
  const conflict = assertReported(s, ctx, failedPayload("conflict"));
  assert.ok(conflict.textContent.includes("older save"));

  s.currentLocale = "pt-BR";
  const denied = assertReported(s, ctx, failedPayload("write_denied"));
  assert.ok(denied.textContent.includes("somente leitura"));
  assert.ok(denied.textContent.includes("Salvar uma cópia"));
  assert.ok(denied.textContent.includes("Destino da cópia: " + DEST));
  s.currentLocale = "en";

  // calculation_not_checked reasons render localized actionable text.
  const calcCases = [
    ["storage_unavailable", true, "storage is unavailable", "retry after saving again"],
    ["access_denied", false, "cannot read the workbook", "ask the owner for access"],
    ["sheet_not_found", false, "workbook was not found", "reload or save it again"],
    ["workbook_unreadable", false, "could not be read", "contact support"],
    ["source_unavailable", true, "source is unavailable", "retry after saving again"],
  ];
  for (const [reason, retryable, needle, action] of calcCases) {
    const bar = assertReported(s, ctx, {
      id: "sheet-1", success: true, model_saved: true,
      write_back: { state: "ok", path: "drive/budget.xlsx", in_place: true, attempts: 1 },
      source_update: { state: "updated_in_place", persisted_draft: true, source_updated: true, destination: "drive/budget.xlsx", retry: null, copy_action: null },
      calculation: { state: "not_checked", verified_fresh: false, reason, retryable, formula_cells: null, missing_cache: null, error_cells: null },
    });
    const calc = bar.querySelector(".sheet-save-status-calc");
    assert.strictEqual(calc.getAttribute("data-calculation-state"), "not_checked");
    assert.strictEqual(calc.getAttribute("data-calculation-reason"), reason);
    assert.strictEqual(calc.getAttribute("data-calculation-retryable"), retryable ? "true" : "false");
    assert.ok(calc.textContent.includes(needle), reason + " missing reason: " + calc.textContent);
    assert.ok(calc.textContent.toLowerCase().includes(action), reason + " missing next action: " + calc.textContent);
  }
  assert.ok(s.missing.length === 0, "missing sheet keys: " + s.missing.join(", "));

  // Copy destination error specs cover every typed save-copy refusal.
  const copyCodes = {
    sheet_copy_no_source: "no-source", sheet_copy_not_available: "not-available",
    sheet_copy_destination_mismatch: "destination-mismatch", sheet_copy_destination_unsafe: "destination-unsafe",
    sheet_copy_forbidden: "forbidden", sheet_copy_destination_exists: "destination-exists",
    sheet_copy_storage_unavailable: "storage-unavailable", sheet_copy_produce_failed: "produce-failed",
    sheet_copy_candidate_invalid: "candidate-invalid", sheet_copy_upload_failed: "upload-failed",
  };
  for (const [code, suffix] of Object.entries(copyCodes)) {
    const spec = M.copyErrorSpec(code, { destination: DEST }, "raw");
    assert.strictEqual(spec.key, "sheet-save-status-copy-error-" + suffix, code + " maps to localized key");
    assert.ok(s.catalogs.en[spec.key], "en missing " + spec.key);
    for (const locale of LOCALES) assert.ok(s.catalogs[locale][spec.key], locale + " missing " + spec.key);
  }
  const copySpec = M.copyErrorSpec("sheet_copy_destination_exists", { destination: DEST }, "raw");
  assert.ok(s.gbT(copySpec.key, copySpec.fallback, copySpec.params).includes(DEST));
  assert.ok(s.gbT(copySpec.key, copySpec.fallback, copySpec.params).includes("Choose a different destination"));

  // Rendered copy refusal is localized in the strip and toast.
  const notes = [];
  s.sheetNotify = (message, isError) => notes.push({ message, isError });
  const copyBar = assertReported(s, ctx, failedPayload("write_denied"));
  s.fetch = () => Promise.resolve({ ok: false, status: 403, json: () => Promise.resolve({
    success: false, code: "sheet_copy_forbidden", error: "Access denied for this copy destination" }) });
  copyBar.querySelector(".sheet-save-status-copy-action").click();
  await settle();
  assert.strictEqual(copyBar.getAttribute("data-copy-error"), "sheet_copy_forbidden");
  assert.ok(notes[notes.length - 1].isError);
  assert.ok(notes[notes.length - 1].message.includes("this account cannot edit the workbook"));
  assert.ok(copyBar.textContent.includes("this account cannot edit the workbook"));
}

async function testNormalSaveFailureNotice() {
  const s = noticeSandbox();
  const { host: root } = makeHost(s.doc);
  const cases = {
    produce_failed: ["Save failed", "Why:", "derived or untraceable reference", "Next step:", "Remove or simplify"],
    conflict: ["Why:", "changed on Drive", "Next step:", "Reload the latest Drive file"],
    write_denied: ["Why:", "read-only", "Next step:", "Save a copy"],
    storage_failed: ["Why:", "Drive file could not be written", "Next step:", "automatic retry"],
    link_revoke_failed: ["Why:", "shared links", "Next step:", "Retry the save"],
  };
  for (const [code, needles] of Object.entries(cases)) {
    const payload = failedPayload(code, { extra: { code: "sheet_write_back_failed" } });
    payload.write_back = { state: "failed", path: "drive/budget.xlsx", code, attempts: 1 };
    const state = s.GBOfficeSaveNotice.show(payload, { app: "sheet", root });
    assert.strictEqual(state.ok, false);
    for (const needle of needles) {
      assert.ok(root.textContent.includes(needle), code + " notice missing " + needle + " :: " + root.textContent);
    }
    assert.ok(root.textContent.includes("The Drive file was not updated; your edits remain in the working model."));
  }
  // Top-level resource/admission and storage/access/preview refusals.
  const topCases = [
    ["office_payload_too_large", "memory, size or range limit", "Reduce the workbook size"],
    ["office_memory_budget_exceeded", "memory, size or range limit", "Reduce the workbook size"],
    ["office_busy", "server is busy", "Wait a few seconds"],
    ["sheet_storage_unavailable", "temporarily unavailable", "Retry after the connection is restored"],
    ["sheet_acl_denied", "does not have permission", "Ask the workbook owner"],
    ["sheet_preview_incomplete", "first-viewport preview", "Wait for the full workbook"],
    ["sheet_read_only", "does not have permission", "Ask the workbook owner"],
  ];
  for (const [code, reason, action] of topCases) {
    const body = { success: false, error: code, code };
    if (code === "sheet_acl_denied") delete body.code;
    const state = s.GBOfficeSaveNotice.show(body, { app: "sheet", root });
    assert.strictEqual(state.reason !== null, true, code + " mapped to a reason");
    assert.ok(root.textContent.includes(reason), code + " missing reason :: " + root.textContent);
    assert.ok(root.textContent.includes(action), code + " missing action :: " + root.textContent);
  }
  s.currentLocale = "pt-BR";
  const ptPayload = failedPayload("conflict", { extra: { code: "sheet_write_back_failed" } });
  ptPayload.write_back = { state: "failed", path: "drive/budget.xlsx", code: "conflict", attempts: 1 };
  s.GBOfficeSaveNotice.show(ptPayload, { app: "sheet", root });
  assert.ok(root.textContent.includes("Falha ao salvar"));
  assert.ok(root.textContent.includes("modelo de trabalho"));
  assert.ok(root.textContent.includes("Recarregue o arquivo mais recente do Drive"));
  s.currentLocale = "en";
  // Normalizer keeps typed codes and classifies derived references.
  const outcome = s.GBOfficeOutcome;
  const derived = outcome.normalize({ success: false, error: "untraceable defined name", write_back: { state: "failed", code: "produce_failed", path: "drive/budget.xlsx" } });
  assert.strictEqual(derived.reason, "untraceable_reference");
  assert.strictEqual(derived.writeBackCode, "produce_failed");
  assert.strictEqual(outcome.TOP_LEVEL_REASONS.office_payload_too_large, "resource_limit");
  assert.ok(outcome.NEXT_STEP_KEYS.source_conflict);

  // Locale parity for both catalogs, including every requested key.
  const enSheet = parseFtl("botlib/locales/en/sheet-save-status.ftl");
  const enOffice = parseFtl("botlib/locales/en/office-save.ftl");
  for (const key of s.requested) {
    assert.ok(enSheet[key] || enOffice[key], "en catalog missing requested key " + key);
  }
  for (const locale of LOCALES) {
    for (const [name, en] of [["sheet-save-status.ftl", enSheet], ["office-save.ftl", enOffice]]) {
      const catalog = parseFtl("botlib/locales/" + locale + "/" + name);
      for (const key of Object.keys(en)) {
        assert.ok(catalog[key], locale + " " + name + " missing " + key);
        assert.deepStrictEqual(placeholders(catalog[key]), placeholders(en[key]), locale + " placeholder mismatch " + key);
      }
    }
  }
}

(async function main() {
  let passed = 0;
  for (const [name, fn] of [
    ["localized status reasons, calculation and copy errors", testStatusReasons],
    ["normal save failure notice and locale parity", testNormalSaveFailureNotice],
  ]) {
    try {
      await fn();
      passed += 1;
      console.log("[PASS] " + name);
    } catch (error) {
      console.error("[FAIL] " + name + " :: " + (error && error.stack ? error.stack : error));
      process.exitCode = 1;
    }
  }
  if (!process.exitCode) console.log("\nAll " + passed + " refusal UI tests passed.");
})();
