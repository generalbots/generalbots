#!/usr/bin/env node
"use strict";

/*
 * #3732 — Docs reported "Save failed — draft kept locally" even when the local
 * draft write failed (quota exceeded, storage disabled, ...). The user was told
 * the changes survived when they had not.
 *
 * Runs the shipped docs save modules in a Node vm over the mini DOM and drives
 * every failure branch of the queue:
 *   - server save fails AND the draft write is rejected: the status says the
 *     changes were not saved and offers retry plus a separate copy,
 *   - the server denies the write: the status says the changes were not saved
 *     and offers the copy path (retry cannot succeed there),
 *   - the server save fails but the draft is stored: only then may the UI
 *     promise a local recovery, and it must not claim "offline" while online,
 *   - retry recovers the same pending revision.
 *
 * It also loads the real js/offline-draft.js so the quota path is exercised
 * against the shipped helper, not a stub: success, a throwing setItem, and the
 * 4,194,304 / 4,194,305 UTF-16 size boundary.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3732_docs_draft_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function FakeBlob(parts, options) {
  this.parts = parts || [];
  this.type = options && options.type;
}

function boot(fetchImpl, draftWritable, opts) {
  const options = opts || {};
  const online = options.online !== false;
  const document = createDocument();
  const span = document.createElement("span");
  span.id = "saveStatus";
  document.body.appendChild(span);

  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3732";
  document.body.appendChild(article);

  const drafts = [];
  const banners = [];
  const downloads = [];
  const fetches = [];

  const sandbox = {
    window: null,
    document,
    console: { log: console.log, warn: console.warn, error: console.error, debug() {} },
    Date,
    JSON,
    Object,
    Array,
    String,
    RegExp,
    Math,
    Number,
    Promise,
    Map,
    Error,
    Blob: FakeBlob,
    setTimeout() { return 0; },
    clearTimeout() {},
    SAVE_DEBOUNCE_MS: 1500,
    SAVE_OK_COLOR: "ok",
    SAVE_ERR_COLOR: "err",
    docsT(key, fallback) { return fallback || key; },
    getActiveArticle() { return article; },
    fetch(url, fetchOptions) {
      fetches.push({ url, body: JSON.parse(fetchOptions.body) });
      return fetchImpl(fetches.length, url, fetchOptions);
    },
    docsWriteRequest(url, fetchOptions) {
      return sandbox.fetch(url, fetchOptions);
    }
  };
  sandbox.window = sandbox;
  sandbox.GBOfflineDraft = {
    save(key, content) {
      drafts.push([key, content]);
      if (typeof draftWritable === "function") return draftWritable();
      return draftWritable;
    },
    isOnline() { return online; },
    clear(key) { drafts.push(["clear", key]); },
    showBanner(text) { banners.push(text); }
  };
  sandbox.gbDocsSaveBlob = function (blob, name) {
    downloads.push({ blob, name });
  };

  vm.createContext(sandbox);
  ["docs/modules/02a_save_conflict.js", "docs/modules/02_save.js"].forEach(function (rel) {
    const file = path.join(SUITE, rel);
    vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
  });

  return { document, span, drafts, banners, downloads, fetches, sandbox, article };
}

function buttons(span) {
  return span.querySelectorAll("button");
}

function action(span, label) {
  return buttons(span).filter(function (button) {
    return button.textContent === label;
  })[0] || null;
}

function refuse(status) {
  return Promise.resolve({ status: status || 500, ok: false });
}

function accept(id) {
  return Promise.resolve({
    status: 200,
    ok: true,
    json() { return Promise.resolve({ success: true, id }); }
  });
}

function assertNoRecoveryPromise(app, label) {
  const text = app.span.textContent;
  check(text.indexOf("draft kept") === -1,
    label + " must not report the draft as kept (got: " + text + ")");
  check(text.toLowerCase().indexOf("not saved") !== -1 ||
    text.toLowerCase().indexOf("not kept") !== -1,
  label + " must say the changes were not saved (got: " + text + ")");
  check(app.span.style.color === "err", label + " is shown as an error");
  check(app.banners.length === 0, label + " raises no 'saved locally' banner");
}

async function rejectedDraftWrite() {
  const app = boot(refuse, false);
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  assertNoRecoveryPromise(app, "a rejected draft write");
  check(app.drafts.length === 1, "the local draft write was attempted once");
  check(app.drafts[0][0] === "docs:doc-3732", "the draft key targets the document");
  check(app.drafts[0][1] === "<p>edited</p>", "the draft holds the edited content");

  const retry = action(app.span, "Retry");
  check(!!retry, "the failure offers a retry action");
  const copy = action(app.span, "Save a copy");
  check(!!copy, "the failure offers a separate copy action");
  copy.click();
  check(app.downloads.length === 1, "the copy action writes one recoverable file");
  check(app.downloads[0].blob.parts.join("").indexOf("<p>edited</p>") !== -1,
    "the recoverable file holds the edited body");
  check(app.downloads[0].name === "document.html", "the recoverable file is named");
  console.log("  rejected draft write -> " + JSON.stringify(app.span.textContent));
}

async function throwingDraftWrite() {
  const app = boot(refuse, () => { throw new Error("QuotaExceededError"); });
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  assertNoRecoveryPromise(app, "a throwing draft write");
  check(!!action(app.span, "Retry"), "a throwing draft write still offers a retry");
  check(!!action(app.span, "Save a copy"), "a throwing draft write still offers a copy");
  console.log("  throwing draft write -> " + JSON.stringify(app.span.textContent));
}

async function deniedWrite() {
  const app = boot((count, url) => refuse(403), false);
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  const text = app.span.textContent;
  check(text.indexOf("permission") !== -1, "a denial names the permission problem (got: " + text + ")");
  check(text.indexOf("not saved") !== -1, "a denial says the changes were not saved (got: " + text + ")");
  check(app.drafts.length === 0, "a denial keeps the existing denial guard (no draft write)");
  check(app.banners.length === 0, "a denial promises no local recovery");
  check(!action(app.span, "Retry"), "a denial does not offer a retry that cannot succeed");
  const copy = action(app.span, "Save a copy");
  check(!!copy, "a denial offers the copy path");
  copy.click();
  check(app.downloads.length === 1, "the denial copy writes one recoverable file");
  check(app.downloads[0].blob.parts.join("").indexOf("<p>edited</p>") !== -1,
    "the denial copy holds the edited body");
  console.log("  denied write -> " + JSON.stringify(text));
}

async function storedDraftWrite() {
  const app = boot(refuse, true, { online: true });
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  check(app.span.textContent === "Save failed — draft kept locally",
    "a stored draft is reported as kept (got: " + app.span.textContent + ")");
  check(!action(app.span, "Retry"), "a kept draft is not offered as a retry");
  check(app.banners.length === 1, "the banner appears only after a stored draft");
  check(app.banners[0].indexOf("local draft") !== -1, "the banner mentions the local copy");
  check(app.banners[0].indexOf("offline") === -1,
    "an online server failure is not reported as an offline browser");
  console.log("  stored draft write -> " + JSON.stringify(app.span.textContent));
}

async function storedDraftOffline() {
  const app = boot(refuse, true, { online: false });
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  check(app.banners.length === 1, "an offline kept draft shows one banner");
  check(app.banners[0].indexOf("offline") !== -1,
    "a genuinely offline browser may say the changes are saved locally");
  console.log("  offline stored draft -> " + JSON.stringify(app.banners[0]));
}

async function retryRecovers() {
  let calls = 0;
  const app = boot((count, url) => {
    calls = count;
    return count === 1 ? refuse() : accept("doc-3732");
  }, false);
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  const retry = action(app.span, "Retry");
  check(!!retry, "the retry action exists before recovering");
  retry.click();
  await app.sandbox.flushDocSave("doc-3732");

  check(calls === 2, "clicking retry sends the save again (got " + calls + " calls)");
  check(app.span.textContent === "All changes saved",
    "a successful retry reports the saved state (got: " + app.span.textContent + ")");
  check(!action(app.span, "Retry"), "the retry action disappears after success");
  check(app.fetches[1].body.content === "<p>edited</p>",
    "the retry resends the same document content");
  console.log("  retry -> " + JSON.stringify(app.span.textContent));
}

// --- the shipped helper: quota, disabled storage and the size boundary ---

function storageWith(map, failKey) {
  const state = { map, failKey, failAll: false };
  return {
    get length() { return map.size; },
    key(index) { return Array.from(map.keys())[index] || null; },
    getItem(key) { return map.has(key) ? map.get(key) : null; },
    setItem(key, value) {
      if (state.failAll || (state.failKey && key.indexOf(state.failKey) !== -1)) {
        const error = new Error("QuotaExceededError");
        error.name = "QuotaExceededError";
        throw error;
      }
      map.set(key, String(value));
    },
    removeItem(key) { map.delete(key); },
    state
  };
}

function loadDrafts(localStorage) {
  const sandbox = {
    window: null,
    document: createDocument(),
    console: { log: console.log, warn: console.warn, error: console.error, debug() {} },
    Date,
    JSON,
    Object,
    Array,
    String,
    Number,
    Math,
    Error,
    localStorage,
    navigator: { onLine: true }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  const file = path.join(SUITE, "js/offline-draft.js");
  vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
  return sandbox.GBOfflineDraft;
}

function helperSuccess() {
  const map = new Map([["gb-local-identity", "scope-3732"]]);
  const drafts = loadDrafts(storageWith(map));
  check(drafts.save("docs:doc-3732", "<p>one</p>") === true, "the helper saves a small draft");
  const record = JSON.parse(map.get("gb-offline-draft:docs:doc-3732"));
  check(record.c === "<p>one</p>", "the helper stores the exact body");
  check(drafts.load("docs:doc-3732").c === "<p>one</p>", "the helper reads the body back");
  console.log("  helper success -> stored and read back");
}

function helperQuota() {
  const map = new Map([["gb-local-identity", "scope-3732"]]);
  const storage = storageWith(map);
  const drafts = loadDrafts(storage);
  check(drafts.save("docs:doc-3732", "<p>older</p>") === true, "the older draft is stored first");
  storage.state.failKey = "gb-offline-draft:";
  check(drafts.save("docs:doc-3732", "<p>newer</p>") === false,
    "a quota rejection returns false instead of a kept draft");
  const record = JSON.parse(map.get("gb-offline-draft:docs:doc-3732"));
  check(record.c === "<p>older</p>",
    "the older valid draft survives the rejected replacement");
  console.log("  helper quota -> rejected, older draft kept");
}

function helperBoundary() {
  const map = new Map([["gb-local-identity", "scope-3732"]]);
  const drafts = loadDrafts(storageWith(map));
  const cap = 4 * 1024 * 1024;
  check(drafts.save("docs:doc-3732", "a".repeat(cap)) === true,
    "the exact 4,194,304 UTF-16 boundary is accepted");
  check(drafts.save("docs:doc-3732", "a".repeat(cap + 1)) === false,
    "the next code unit is rejected without touching the stored draft");
  const record = JSON.parse(map.get("gb-offline-draft:docs:doc-3732"));
  check(record.c.length === cap, "the accepted boundary draft is still intact");
  console.log("  helper boundary -> 4,194,304 accepted, 4,194,305 rejected");
}

(async () => {
  await rejectedDraftWrite();
  await throwingDraftWrite();
  await deniedWrite();
  await storedDraftWrite();
  await storedDraftOffline();
  await retryRecovers();
  helperSuccess();
  helperQuota();
  helperBoundary();
  console.log("issue #3732 docs draft status: " + passed + " checks passed, 0 failed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
