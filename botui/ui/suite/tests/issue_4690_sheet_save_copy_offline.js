#!/usr/bin/env node
"use strict";
/*
 * #4690 — offline regression for the Sheet save-copy button wiring:
 * POST /api/sheet/save-copy with the exact id + sibling destination, success
 * line, typed refusal, network failure and the extension hook.
 * Run: node botui/ui/suite/tests/issue_4690_sheet_save_copy_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
const DEST = "drive/budget.gbsheet.xlsx";
const requested = new Set();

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
  return Array.from(new Set(Array.from(text.matchAll(/\{\s*\$([A-Za-z0-9_]+)\s*\}/g), (m) => m[1]))).sort();
}
function tick() { return new Promise((resolve) => setImmediate(resolve)); }
async function settle() { await tick(); await tick(); await tick(); }

class El {
  constructor(tag, doc) {
    Object.assign(this, {
      tagName: String(tag || "div").toUpperCase(), ownerDocument: doc, id: "", className: "",
      attributes: {}, dataset: {}, children: [], parentNode: null, _text: "", _listeners: {},
      disabled: false,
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
}
function makeSandbox() {
  const doc = {
    createElement: (tag) => new El(tag, doc),
    getElementById: (id) => doc.body.querySelector("#" + id),
    querySelectorAll: (selector) => doc.body.querySelectorAll(selector, []),
    addEventListener() {},
  };
  doc.head = new El("head", doc);
  doc.body = new El("body", doc);
  const catalogs = {};
  for (const locale of LOCALES) {
    catalogs[locale] = parseFtl("botlib/locales/" + locale + "/sheet-save-status.ftl");
  }
  const missing = [];
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite, encodeURIComponent,
    document: doc, setTimeout: () => 1, clearTimeout() {}, addEventListener() {},
    CustomEvent: function (name, init) {
      this.type = name;
      this.detail = init && init.detail;
      this.bubbles = !!(init && init.bubbles);
      this.defaultPrevented = false;
      this.preventDefault = function () { this.defaultPrevented = true; };
    },
    gbT(key, fallback, params) {
      requested.add(key);
      let text = catalogs.en[key];
      if (text === undefined) { missing.push(key); text = fallback || key; }
      if (params) {
        Object.keys(params).forEach((name) => {
          text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
        });
      }
      return text;
    },
  };
  context.window = context;
  context.globalThis = context;
  context.catalogs = catalogs;
  context.missing = missing;
  const host = doc.createElement("div");
  const content = doc.createElement("div");
  content.id = "sheet-content";
  host.appendChild(content);
  doc.body.appendChild(host);
  context.ctx = {
    body: host,
    foreign: false,
    inst: { windowId: "sheet", loadedSheet: { id: "sheet-1" }, sheetId: "sheet-1", body: host },
  };
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/js/constants/05a1_save_status_model.js"), context);
  vm.runInContext(read("botui/ui/suite/sheet/js/constants/05a2_save_status.js"), context);
  return context;
}
function failedPayload() {
  return {
    id: "sheet-1", success: false, model_saved: true,
    source_update: {
      state: "failed", persisted_draft: true, source_updated: false,
      destination: "drive/budget.xlsx",
      retry: { code: "write_denied", attempts: 1, terminal: true },
      copy_action: { action: "save_copy", destination: DEST, reason: "source_read_only" },
    },
    calculation: { state: "no_formulas", verified_fresh: false },
  };
}

(async function main() {
  const s = makeSandbox();
  const notes = [];
  s.sheetNotify = (message, isError) => notes.push({ message, isError });
  const bar = s.SheetSaveStatus.report(failedPayload(), s.ctx);
  const button = bar.querySelector(".sheet-save-status-copy-action");
  assert.ok(button, "copy action button is rendered");
  let eventDetail = null;
  bar.addEventListener("gb-sheet-save-copy", (event) => { eventDetail = event.detail; });
  const fetchCalls = [];
  s.fetch = (url, opts) => {
    fetchCalls.push({ url, opts });
    return Promise.resolve({
      ok: true, status: 200,
      json: () => Promise.resolve({ success: true, copy: { destination: DEST } }),
    });
  };

  button.click();
  assert.ok(button.disabled, "button is disabled while the request is in flight");
  await settle();
  assert.ok(eventDetail, "the copy event still announces the action");
  assert.deepStrictEqual(JSON.parse(JSON.stringify(eventDetail)), JSON.parse(JSON.stringify({
    action: "save_copy", destination: DEST, reason: "source_read_only", sheetId: "sheet-1",
    source_update: s.SheetSaveStatusModel.normalizeSourceUpdate(failedPayload()),
  })));
  assert.strictEqual(fetchCalls.length, 1);
  assert.strictEqual(fetchCalls[0].url, "/api/sheet/save-copy");
  assert.strictEqual(fetchCalls[0].opts.method, "POST");
  assert.strictEqual(fetchCalls[0].opts.credentials, "same-origin");
  assert.strictEqual(fetchCalls[0].opts.headers["Content-Type"], "application/json");
  assert.deepStrictEqual(JSON.parse(fetchCalls[0].opts.body), { id: "sheet-1", destination: DEST });
  assert.strictEqual(button.disabled, false);
  assert.strictEqual(bar.getAttribute("data-copy-saved"), DEST);
  assert.ok(bar.textContent.includes("Saved a copy to " + DEST));
  assert.deepStrictEqual(notes[notes.length - 1], { message: "Saved a copy to " + DEST, isError: false });

  // Server refusal (destination already exists) is shown honestly and re-enables.
  s.fetch = () => Promise.resolve({
    ok: false, status: 409,
    json: () => Promise.resolve({
      success: false, code: "sheet_copy_destination_exists",
      error: "The copy destination already exists: " + DEST,
    }),
  });
  button.click();
  await settle();
  assert.strictEqual(button.disabled, false);
  assert.strictEqual(bar.getAttribute("data-copy-error"), "sheet_copy_destination_exists");
  assert.deepStrictEqual(notes[notes.length - 1], {
    message: "Could not save a copy: the destination already exists (" + DEST + "). Choose a different destination or remove the existing file, then retry.",
    isError: true,
  });

  // Transport failure uses the localized network message.
  s.fetch = () => Promise.reject(new Error("offline"));
  button.click();
  await settle();
  assert.strictEqual(bar.getAttribute("data-copy-error"), "network_error");
  assert.deepStrictEqual(notes[notes.length - 1], {
    message: "Could not reach the server to save the copy.",
    isError: true,
  });

  // GBSheetSaveCopy can still override the built-in request.
  let hooked = null;
  s.GBSheetSaveCopy = (detail) => { hooked = detail; return true; };
  let fetched = false;
  s.fetch = () => { fetched = true; return Promise.reject(new Error("must not fetch")); };
  button.click();
  await settle();
  assert.ok(hooked && hooked.destination === DEST);
  assert.strictEqual(fetched, false);

  assert.deepStrictEqual(s.missing, []);
  for (const key of requested) {
    assert.ok(s.catalogs.en[key], "en catalog missing " + key);
    for (const locale of LOCALES) {
      assert.ok(s.catalogs[locale][key], locale + " missing " + key);
      assert.deepStrictEqual(placeholders(s.catalogs[locale][key]), placeholders(s.catalogs.en[key]));
    }
  }
  console.log("All save-copy UI checks passed.");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
