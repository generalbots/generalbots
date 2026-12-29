#!/usr/bin/env node
"use strict";
/*
 * #4282 wave2 — offline regressions for the remaining live blockers:
 *  - Docs failed autosave Retry keeps the exact bold body;
 *  - generic 403 is not reported as an edit-permission denial while a real
 *    ACL denial still is;
 *  - Ctrl+Z history uses the session/CSRF-aware request path and falls back
 *    to local undo instead of leaving the shortcut dead;
 *  - Sheet undo/redo IDs are unique and bindings stay inside the Sheet window;
 *  - Sheet toolbar toggles expose aria-pressed from the selected cell style;
 *  - Mail reports a server-persisted draft as saved, not device-only, while a
 *    failed server save still falls back to the local copy wording.
 * Run: node botui/ui/suite/tests/issue_4282_office_toolbar_live_blockers_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const h = require("./issue_4685_d07_ui_harness");

function tick() { return new Promise((resolve) => setImmediate(resolve)); }
async function settle(n) { for (let i = 0; i < (n || 8); i += 1) await tick(); }

async function testDocsRetryPreservesBoldBody() {
  const page = h.makeDocsPage({
    responses: [
      { status: 503, body: { error: "temporarily unavailable" } },
      { status: 200, body: h.inPlaceResponse(1, 2) },
    ],
  });
  const boldBody = '<p>UAT <span style="font-weight: bold;">alpha</span> beta</p>';
  page.article.innerHTML = boldBody;
  page.sandbox.scheduleSave("doc-1", function () { return page.article.innerHTML; }, "Report");
  await page.sandbox.flushDocSave("doc-1");
  assert.strictEqual(page.calls.length, 1, "first autosave attempted");
  assert.strictEqual(page.saveStatus.getAttribute("data-failure"), "1", "failure status rendered");
  const retry = h.buttonsOf(page.saveStatus).find((button) => button.textContent === "Retry");
  assert.ok(retry, "Retry offered after failed autosave");
  assert.strictEqual(page.article.innerHTML, boldBody, "failed edit stays visible before retry");
  retry.click();
  await page.sandbox.flushDocSave("doc-1");
  assert.strictEqual(page.calls.length, 2, "retry sent one request");
  const retried = h.parseBody(page.calls[1]);
  assert.strictEqual(retried.content, boldBody, "Retry resends the exact bold body");
  assert.ok(retried.content.includes('font-weight: bold'), "bold span survives Retry");
  assert.strictEqual(page.article.innerHTML, boldBody, "DOM keeps the bold edit after Retry");
  assert.strictEqual(page.saveStatus.textContent, "All changes saved", "retry success status");
}

async function testDocsPermissionStatusClassification() {
  const page = h.makeDocsPage({
    responses: [{ status: 403, body: { error: "upstream forbidden" } }],
  });
  const body = '<p><span style="font-weight: bold;">alpha</span></p>';
  await h.schedule(page, body, "Report");
  assert.strictEqual(page.saveStatus.getAttribute("data-failure"), "1");
  assert.ok(page.saveStatus.textContent.includes("draft kept locally"),
    "generic 403 keeps the failed body recoverable: " + page.saveStatus.textContent);
  assert.ok(!/permission/i.test(page.saveStatus.textContent),
    "generic 403 is not mislabelled as permission denied");
  assert.ok(h.buttonsOf(page.saveStatus).some((button) => button.textContent === "Retry"),
    "generic 403 keeps Retry available");

  const aclPage = h.makeDocsPage({
    responses: [{ status: 403, body: { code: "docs_acl_denied", error: "Document not found or access denied" } }],
  });
  await h.schedule(aclPage, body, "Report");
  assert.ok(aclPage.saveStatus.textContent.includes("do not have permission"),
    "real ACL 403 still reports permission denial: " + aclPage.saveStatus.textContent);
}

async function testDocsCtrlZHistoryFallback() {
  const article = {
    dataset: {},
    innerHTML: '<p><span style="font-weight: bold;">alpha</span></p>',
    handlers: {},
    addEventListener(type, fn) { this.handlers[type] = fn; },
    dispatchEvent() {},
  };
  const view = { getAttribute(name) { return name === "data-id" ? "doc-1" : null; } };
  const listeners = {};
  const document = {
    readyState: "complete",
    body: {},
    getElementById(id) { return id === "doc-view" ? view : null; },
    querySelector(selector) { return selector.indexOf("article") >= 0 ? article : null; },
    querySelectorAll() { return []; },
    addEventListener(type, fn) { listeners[type] = fn; },
  };
  let observers = [];
  class MutationObserver {
    constructor(callback) { this.callback = callback; observers.push(this); }
    observe() {}
  }
  const calls = [];
  let localUndo = 0;
  let rawFetch = 0;
  const sandbox = {
    console, Promise, document,
    MutationObserver,
    docsWriteRequest(url, options) {
      calls.push({ url, options });
      return Promise.resolve({ ok: false, status: 403, json: () => Promise.resolve({ code: "csrf_validation_failed" }) });
    },
    fetch() { rawFetch += 1; return Promise.reject(new Error("raw fetch must not be used")); },
    gbFormat(action) { if (action === "undo") localUndo += 1; },
    docsSanitizeHtml(value) { return value; },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/docs/modules/11_history_server.js"), sandbox, { filename: "11_history_server.js" });
  assert.ok(observers.length === 1, "history binds through the mutation observer");
  observers[0].callback();
  assert.ok(typeof article.handlers.keydown === "function", "Ctrl+Z keydown handler bound");
  let prevented = false;
  article.handlers.keydown({ ctrlKey: true, metaKey: false, shiftKey: false, key: "z", preventDefault() { prevented = true; } });
  await settle();
  assert.strictEqual(prevented, true, "Ctrl+Z handled by Docs");
  assert.strictEqual(calls.length, 1, "history request went through docsWriteRequest");
  assert.strictEqual(calls[0].url, "/api/docs/history", "history endpoint used");
  assert.strictEqual(rawFetch, 0, "raw fetch is not used for history writes");
  assert.strictEqual(localUndo, 1, "failed history request falls back to local undo");
  assert.ok(!("permission" in listeners), "no permission status listener side effect");
}

function sheetButton(id) {
  return {
    id, style: {}, attrs: {}, onclick: null, listeners: {},
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    removeAttribute(name) { delete this.attrs[name]; },
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    click() { if (typeof this.onclick === "function") this.onclick({ preventDefault() {} }); },
    focus() {},
  };
}

function testSheetWindowScopedBindingsAndPressedState() {
  const buttons = {
    sheetUndoBtn: sheetButton("sheetUndoBtn"),
    sheetRedoBtn: sheetButton("sheetRedoBtn"),
    boldBtn: sheetButton("boldBtn"),
    italicBtn: sheetButton("italicBtn"),
    underlineBtn: sheetButton("underlineBtn"),
    strikeBtn: sheetButton("strikeBtn"),
    alignLeftBtn: sheetButton("alignLeftBtn"),
    alignCenterBtn: sheetButton("alignCenterBtn"),
    alignRightBtn: sheetButton("alignRightBtn"),
  };
  const docsUndo = sheetButton("docsUndoBtn");
  const docsRedo = sheetButton("docsRedoBtn");
  let docsOwnCalls = 0;
  docsUndo.onclick = function docsOwnUndo() { docsOwnCalls += 1; };
  docsRedo.onclick = function docsOwnRedo() {};
  const sheetApp = {
    id: "sheet-app",
    querySelector(selector) {
      const match = /^#(.+)$/.exec(selector);
      return match && Object.prototype.hasOwnProperty.call(buttons, match[1]) ? buttons[match[1]] : null;
    },
    closest() { return sheetApp; },
  };
  const docListeners = {};
  const document = {
    readyState: "complete",
    getElementById(id) {
      if (id === "sheet-app") return sheetApp;
      if (id === "undoBtn") return docsUndo;
      if (id === "redoBtn") return docsRedo;
      return buttons[id] || null;
    },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    createElement(tag) {
      return {
        tagName: String(tag || "div").toUpperCase(), style: {}, dataset: {}, attrs: {},
        setAttribute(k, v) { this.attrs[k] = String(v); },
        getAttribute(k) { return this.attrs[k] == null ? null : this.attrs[k]; },
        addEventListener() {}, appendChild() {},
      };
    },
  };
  const cells = new Map([["0,0", { value: "42", style: { font_weight: "bold" } }]]);
  const grid = {
    instance: { worksheetIndex: 0 },
    cells: {
      get(k) { return cells.get(k); },
      set(k, v) { cells.set(k, v); },
      delete(k) { cells.delete(k); },
    },
    selectedRow: 0,
    selectedCol: 0,
    bodyInner: { querySelector() { return null; } },
    requestRange() {},
    lastRenderedRange: null,
  };
  const SheetAPI = {
    format() { return Promise.resolve({ success: true }); },
    updateCell() { return Promise.resolve({ success: true }); },
  };
  const timers = [];
  const sandbox = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite,
    Map, Set, encodeURIComponent, decodeURIComponent, document,
    setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    SheetCore: { colName: (i) => String.fromCharCode(65 + i), currentSheetId: () => "sheet-1" },
    SheetAPI,
    SheetVirtualGrid: grid,
    SheetDefaults: {
      WORKSHEET_INDEX: 0,
      currentSheetId: () => "sheet-1",
      getActiveSheetInstance: () => grid.instance,
      getSheetInstance: () => grid.instance,
      SheetAPI,
    },
    gbT: (key, fallback) => fallback || key,
    addEventListener() {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js"), sandbox, { filename: "04_undo.js" });
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04c_undo_format.js"), sandbox, { filename: "04c_undo_format.js" });
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js"), sandbox, { filename: "04a_undo_keys.js" });
  while (timers.length) timers.shift()();
  assert.strictEqual(typeof buttons.sheetUndoBtn.onclick, "function", "Sheet undo has a real click handler");
  assert.strictEqual(typeof buttons.sheetRedoBtn.onclick, "function", "Sheet redo has a real click handler");
  assert.notStrictEqual(buttons.sheetUndoBtn.onclick, sandbox.SheetUndo.undo);
  assert.strictEqual(docsUndo.onclick.name, "docsOwnUndo", "Docs undo handler was not overwritten by Sheet");

  sandbox.SheetUndo.pushEntry("Edit",
    { "0,0": { value: "42", formula: "" } },
    { "0,0": { value: "99", formula: "" } });
  cells.set("0,0", { value: "99", style: { font_weight: "bold" } });
  buttons.sheetUndoBtn.click();
  assert.strictEqual(cells.get("0,0").value, "42", "real Sheet undo click restores the previous value");
  assert.strictEqual(docsOwnCalls, 0, "Sheet undo click did not trigger the Docs handler");

  cells.set("0,0", { value: "42", style: { font_weight: "bold" } });
  const states = sandbox.SheetFormatUndo.syncButtons();
  assert.strictEqual(states.boldBtn, true, "bold cell reports pressed");
  assert.strictEqual(buttons.boldBtn.getAttribute("aria-pressed"), "true", "bold button aria-pressed=true");
  assert.strictEqual(buttons.italicBtn.getAttribute("aria-pressed"), "false", "italic button aria-pressed=false");
  cells.get("0,0").style = { font_weight: "normal" };
  sandbox.SheetFormatUndo.syncButtons();
  assert.strictEqual(buttons.boldBtn.getAttribute("aria-pressed"), "false", "clearing bold updates aria-pressed");
}

function mailSandbox(options) {
  const opts = options || {};
  const attrs = {};
  const fields = {};
  const events = {};
  function el(extra) {
    return Object.assign({
      value: "", innerHTML: "", textContent: "", dataset: {}, style: {}, attrs: {}, children: [],
      addEventListener() {}, setAttribute(k, v) { this.attrs[k] = String(v); },
      getAttribute(k) { return this.attrs[k] == null ? null : this.attrs[k]; },
      removeAttribute(k) { delete this.attrs[k]; },
      appendChild(child) { this.children.push(child); },
      querySelector() { return null; },
    }, extra || {});
  }
  fields["compose-form"] = el({
    getAttribute(k) { return k === "data-draft-id" ? (attrs.draftId || "") : null; },
    setAttribute(k, v) { if (k === "data-draft-id") attrs.draftId = String(v); },
    addEventListener(type, fn) { (this.events = this.events || {})[type] = fn; },
  });
  fields["compose-draft-state"] = el();
  fields["compose-subject"] = el({ value: "Draft subject" });
  fields["compose-body"] = el({ innerHTML: "<strong>alpha</strong>" });
  fields["compose-account"] = el({ value: "account-1" });
  fields["compose-in-reply-to"] = el();
  fields["compose-to"] = el({ value: "to@example.test" });
  fields["compose-modal"] = el({ open: true });
  fields["compose-attachments"] = el();
  const doc = {
    readyState: "complete",
    getElementById(id) { return fields[id] || null; },
    createElement(tag) { return el({ tagName: String(tag || "div").toUpperCase() }); },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener(type, fn) { events[type] = fn; },
  };
  const timers = [];
  const store = {};
  let saves = 0;
  const catalog = {
    "mail-draft-kept": "Rascunho guardado neste dispositivo",
    "mail-draft-saved": "Rascunho salvo",
    "mail-draft-offline": "Não foi possível contactar o servidor. Seu texto foi mantido; tente novamente.",
    "status-saving": "Salvando...",
  };
  const sandbox = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    document: doc,
    localStorage: {
      getItem(k) { return Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null; },
      setItem(k, v) { store[k] = String(v); },
      removeItem(k) { delete store[k]; },
    },
    location: { origin: "https://suite.example.test" },
    gbT: (key, fallback) => catalog[key] || fallback || key,
    mailAuthHeaders: () => ({}),
    mailSuiteToken: () => "",
    GBRecipientChips: { valueFor: () => "to@example.test", reset() {} },
    GBMailDraftRecipients: {
      capture: () => ({ to: { committed: ["to@example.test"], pending: "" }, cc: {}, bcc: {} }),
      project: () => ({ to: "to@example.test", cc: "", bcc: "" }),
      hasPending: () => false,
      restore() {},
      canRestore: () => false,
    },
    GBMailDraftAttachments: { meta: () => Promise.resolve([]), restore() {}, reset() {} },
    GBMailDraftsServer: {
      headers: () => ({}),
      remove: () => Promise.resolve(true),
      save() {
        saves += 1;
        if (opts.fail) return Promise.reject({ status: 503 });
        fields["compose-form"].setAttribute("data-draft-id", "draft-1");
        return Promise.resolve({ row: { id: "draft-1" }, copied: false });
      },
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/mail/modules/02b_drafts.js"), sandbox, { filename: "02b_drafts.js" });
  async function flushLocalTimer() {
    fields["compose-form"].events.input();
    const pending = timers.splice(0);
    pending.forEach((fn) => fn());
    await settle();
  }
  return {
    sandbox, fields, flushLocalTimer,
    get saves() { return saves; },
  };
}

async function testMailServerDraftStatus() {
  const page = mailSandbox();
  const saved = await page.sandbox.GBMailDrafts.save(true);
  assert.strictEqual(saved, true, "Save Draft reports server persistence");
  assert.strictEqual(page.saves, 1, "one server draft save request");
  assert.strictEqual(page.fields["compose-draft-state"].textContent, "Rascunho salvo",
    "server-persisted Save Draft uses saved wording");
  assert.strictEqual(page.fields["compose-draft-state"].dataset.kind, "success");
  await page.flushLocalTimer();
  assert.strictEqual(page.fields["compose-draft-state"].textContent, "Rascunho salvo",
    "debounced local snapshot does not overwrite server status with device-only wording");

  const failed = mailSandbox({ fail: true });
  const failedSave = await failed.sandbox.GBMailDrafts.save(true);
  assert.strictEqual(failedSave, false, "failed server Save Draft reports false");
  await failed.flushLocalTimer();
  const failedText = failed.fields["compose-draft-state"].textContent;
  assert.ok(failedText.indexOf("neste dispositivo") >= 0,
    "failed server save still reports the local device copy: " + failedText);
}

(async function main() {
  await testDocsRetryPreservesBoldBody();
  await testDocsPermissionStatusClassification();
  await testDocsCtrlZHistoryFallback();
  testSheetWindowScopedBindingsAndPressedState();
  await testMailServerDraftStatus();
  console.log("issue 4282 wave2 office toolbar blockers: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
