#!/usr/bin/env node
"use strict";

/*
 * #3769 — an offline draft kept the body but lost the rename. Restore then
 * wrote the recovered body under the old title.
 *
 * Runs the shipped offline store (js/offline-draft.js), identity scope
 * (js/session-isolation.js) and docs save module in a Node vm over the mini
 * DOM. One editor instance goes offline for a rename plus a body edit; a fresh
 * instance with the same local draft store restores and saves both fields.
 * The quota case proves a refused write stores and promises neither the draft
 * nor its pending rename, including on the conflict recovery path.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3769_docs_draft_title_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const JS_DIR = path.join(SUITE, "js");
const DOC_ID = "doc-3769";
const OLD_TITLE = "Before disconnect";
const NEW_TITLE = "Renamed while offline";
const OLD_BODY = "<p>Server body</p>";
const NEW_BODY = "<p>Body survives</p>";
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

class MemoryStorage {
  constructor(initial) {
    this.data = Object.assign({}, initial || {});
    this.rejectWrites = false;
  }
  get length() { return Object.keys(this.data).length; }
  key(index) { return Object.keys(this.data)[index] || null; }
  getItem(key) {
    return Object.prototype.hasOwnProperty.call(this.data, key) ? this.data[key] : null;
  }
  setItem(key, value) {
    if (this.rejectWrites) {
      const error = new Error("QuotaExceededError");
      error.name = "QuotaExceededError";
      throw error;
    }
    this.data[key] = String(value);
  }
  removeItem(key) { delete this.data[key]; }
}

function boot(opts) {
  const document = createDocument();
  const title = document.createElement("input");
  title.id = "docTitle";
  title.value = opts.oldTitle;
  document.body.appendChild(title);

  const status = document.createElement("span");
  status.id = "saveStatus";
  document.body.appendChild(status);

  const view = document.createElement("div");
  view.id = "doc-view";
  view.setAttribute("data-id", opts.docId || DOC_ID);
  view.setAttribute("data-title", opts.viewTitle === undefined ? opts.oldTitle : opts.viewTitle);
  document.body.appendChild(view);

  const row = document.createElement("button");
  row.setAttribute("data-doc-id", opts.docId || DOC_ID);
  row.textContent = opts.oldTitle;
  document.body.appendChild(row);

  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = opts.docId || DOC_ID;
  article.innerHTML = OLD_BODY;
  document.body.appendChild(article);

  const fetches = [];
  const sandbox = {
    window: null,
    document,
    console: { log: console.log, warn: console.warn, error: console.error, debug() {} },
    localStorage: opts.local,
    sessionStorage: opts.session || new MemoryStorage(),
    navigator: { onLine: opts.online !== false },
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
    setTimeout() { return 0; },
    clearTimeout() {},
    SAVE_DEBOUNCE_MS: 1500,
    SAVE_OK_COLOR: "ok",
    SAVE_ERR_COLOR: "err",
    docsT(key, fallback) { return fallback || key; },
    getActiveArticle() { return article; },
    fetch(url, options) {
      const body = options && options.body ? JSON.parse(options.body) : {};
      fetches.push({ url, body });
      return opts.fetchImpl(fetches.length, url, body);
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(JS_DIR, "session-isolation.js"), "utf8"), sandbox);
  sandbox.GBSessionIsolation.applyIdentity(opts.user || { id: "u1", org_id: "o1" });
  vm.runInContext(fs.readFileSync(path.join(JS_DIR, "offline-draft.js"), "utf8"), sandbox);
  const saveFile = path.join(SUITE, "docs/modules/02_save.js");
  vm.runInContext(fs.readFileSync(saveFile, "utf8"), sandbox, { filename: saveFile });

  return { document, title, view, row, article, status, fetches, sandbox };
}

function refuse() {
  return Promise.reject(new Error("offline"));
}

function accept(count, url, body) {
  return Promise.resolve({
    status: 200,
    ok: true,
    json() { return Promise.resolve({ success: true, id: body.id }); }
  });
}

// #3769 — the recovery prompt is a banner owned by the shipped offline store.
function bannerOf(document) {
  return document.getElementById("gb-offline-banner");
}

function bannerVisible(document) {
  const banner = bannerOf(document);
  return !!banner && banner.style.display !== "none";
}

function bannerText(document) {
  const banner = bannerOf(document);
  return banner ? banner.textContent : "";
}

function bannerButtons(document) {
  return document.querySelectorAll("#gb-offline-banner button");
}

function seedDraft(local, docId, body, meta) {
  const seed = boot({ local, session: new MemoryStorage(), oldTitle: OLD_TITLE, online: false, fetchImpl: refuse });
  return seed.sandbox.GBOfflineDraft.save("docs:" + docId, body, meta);
}

// The prompt must come from the initial mount/deep link, not only an htmx
// swap, and a second pass for the same record must not repeat it.
async function plainLoadOffersRestoreOnce() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  check(seedDraft(local, DOC_ID, NEW_BODY, { title: NEW_TITLE, baseTitle: OLD_TITLE }) === true, "a failed save left the stored draft to recover");

  const app = boot({ local, session, oldTitle: OLD_TITLE, online: true, fetchImpl: accept });
  app.sandbox.checkDocDraftOnLoad();
  // The htmx:afterSwap pass that follows the same mount.
  app.sandbox.checkDocDraftOnLoad();

  check(bannerVisible(app.document), "the plain load shows the recovery prompt");
  check(bannerButtons(app.document).length === 1, "the plain load offers exactly one Restore");
  check(bannerText(app.document).indexOf(NEW_BODY) === -1, "the prompt does not leak the draft body");
  check(bannerText(app.document).indexOf(NEW_TITLE) === -1, "the prompt does not leak the pending rename");

  const restoreButton = bannerButtons(app.document)[0];
  // A duplicate Restore must not schedule the recovered body twice.
  restoreButton.click();
  restoreButton.click();
  await app.sandbox.flushDocSave(DOC_ID);

  check(app.article.innerHTML === NEW_BODY, "the plain-load restore applies the drafted body");
  check(app.title.value === NEW_TITLE, "the plain-load restore applies the drafted rename");
  check(app.fetches.length === 1, "a duplicate Restore only saves once (got " + app.fetches.length + ")");
  check(app.fetches[0].url === "/api/docs/save", "the restore keeps the title-aware save endpoint");
  check(app.fetches[0].body.id === DOC_ID, "the restore saves the document it belongs to");
  check(local.getItem("gb-offline-draft:docs:" + DOC_ID) === null, "a successful restore clears the draft");
  check(!bannerVisible(app.document), "the sticky banner disappears after a successful restore");

  app.sandbox.checkDocDraftOnLoad();
  check(!bannerVisible(app.document), "a settled restore does not prompt again");
  console.log("  plain load -> prompt once, body+rename restored, banner hidden");
}

// A draft that cannot be restored is still explained, but never renders its
// content and never offers an action that could apply it.
async function unavailableDraftsStayExplained() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  check(seedDraft(local, DOC_ID, NEW_BODY, { title: NEW_TITLE }) === true, "a scoped draft exists for the other identity probe");
  const other = boot({
    local, session, user: { id: "u2", org_id: "o1" },
    oldTitle: OLD_TITLE, online: true, fetchImpl: accept
  });
  other.sandbox.checkDocDraftOnLoad();
  check(!bannerVisible(other.document), "another identity is not acknowledged");
  check(bannerButtons(other.document).length === 0, "another identity gets no Restore");
  check(other.sandbox.GBOfflineDraft.load("docs:" + DOC_ID) === null, "another identity cannot read the drafted content");
  other.sandbox.restoreDocDraft();
  await other.sandbox.flushDocSave(DOC_ID);
  check(other.fetches.length === 0, "another identity restores nothing");

  const legacyLocal = new MemoryStorage();
  legacyLocal.setItem("gb-offline-draft:docs:legacy-explain",
    JSON.stringify({ v: 2, t: Date.now(), c: "<p>Legacy secret</p>" }));
  const legacy = boot({
    local: legacyLocal, session: new MemoryStorage(), docId: "legacy-explain",
    oldTitle: "Legacy title", online: true, fetchImpl: accept
  });
  legacy.sandbox.checkDocDraftOnLoad();
  check(bannerVisible(legacy.document), "a legacy draft is explained");
  check(bannerText(legacy.document).indexOf("older version") !== -1, "the legacy explanation names the reason (got: " + bannerText(legacy.document) + ")");
  check(bannerText(legacy.document).indexOf("Legacy secret") === -1, "the legacy explanation never renders the draft body");
  check(bannerButtons(legacy.document).length === 0, "a legacy draft offers no Restore");

  const expiredLocal = new MemoryStorage();
  expiredLocal.setItem("gb-offline-draft:docs:expired-explain", JSON.stringify({
    v: 2, t: Date.now() - (8 * 24 * 60 * 60 * 1000), c: "<p>Expired secret</p>", s: "o1|u1"
  }));
  const expired = boot({
    local: expiredLocal, session: new MemoryStorage(), docId: "expired-explain",
    oldTitle: "Expired title", online: true, fetchImpl: accept
  });
  expired.sandbox.checkDocDraftOnLoad();
  check(bannerVisible(expired.document), "an expired draft is explained");
  check(bannerText(expired.document).indexOf("expired") !== -1, "the expired explanation names the reason (got: " + bannerText(expired.document) + ")");
  check(bannerText(expired.document).indexOf("Expired secret") === -1, "the expired explanation never renders the draft body");
  check(expiredLocal.getItem("gb-offline-draft:docs:expired-explain") === null, "the expired draft is removed");
  check(bannerButtons(expired.document).length === 0, "an expired draft offers no Restore");
  console.log("  other identity / legacy / expired -> explained without content");
}

// Guard the wiring: the plain load and the Drive deep link must run the same
// check as the htmx swap, otherwise the prompt only ever appears after a swap.
function loadPathsRunTheCheck() {
  const bootSource = fs.readFileSync(path.join(SUITE, "docs/modules/00_boot.js"), "utf8");
  check(/checkDocDraftOnLoad\(\)/.test(bootSource), "the plain load/deep-link path runs the draft check");
  const initSource = fs.readFileSync(path.join(SUITE, "docs/modules/99_init.js"), "utf8");
  check(/checkDocDraftOnLoad\(\)/.test(initSource), "the Drive deep-link path runs the draft check");
  const swapSource = fs.readFileSync(path.join(SUITE, "docs/docs-export-helpers.js"), "utf8");
  check(/afterSwap[\s\S]*checkDocDraftOnLoad/.test(swapSource), "the htmx swap still runs the draft check");
  console.log("  wiring -> plain load, deep link and swap all check the draft");
}

async function renameOfflineThenRestore() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();

  // Editor instance 1: both the rename and the body edit fail to reach the
  // server, so the draft keeps the pending title and the newest body.
  const first = boot({ local, session, oldTitle: OLD_TITLE, online: false, fetchImpl: refuse });
  first.sandbox.scheduleSave(DOC_ID, OLD_BODY, NEW_TITLE);
  await first.sandbox.flushDocSave(DOC_ID);
  const afterRename = JSON.parse(local.getItem("gb-offline-draft:docs:" + DOC_ID));
  check(afterRename.title === NEW_TITLE && afterRename.c === OLD_BODY, "a failed title-only save keeps the rename with the current body");
  first.sandbox.scheduleSave(DOC_ID, NEW_BODY);
  await first.sandbox.flushDocSave(DOC_ID);

  const key = "gb-offline-draft:docs:" + DOC_ID;
  const stored = JSON.parse(local.getItem(key));
  check(stored.c === NEW_BODY, "the draft keeps the edited body");
  check(stored.title === NEW_TITLE, "the draft keeps the pending rename");
  check(stored.baseTitle === OLD_TITLE, "the draft remembers the title it started from");
  check(stored.s === "o1|u1", "the draft is still identity-scoped");
  check(first.title.value === OLD_TITLE, "instance 1 did not persist the title server-side");

  // Editor instance 2: fresh module state, same local draft store, online.
  const second = boot({ local, session, oldTitle: OLD_TITLE, online: true, fetchImpl: accept });
  second.sandbox.restoreDocDraft();
  await second.sandbox.flushDocSave(DOC_ID);

  check(second.article.innerHTML === NEW_BODY, "restore recovers the body (got " + second.article.innerHTML + ")");
  check(second.title.value === NEW_TITLE, "restore shows the renamed title in the title field");
  check(second.title.value !== OLD_TITLE, "the old title is not shown after restore");
  check(second.row.textContent === NEW_TITLE, "restore updates the document list title");
  check(second.view.dataset.title === NEW_TITLE, "restore updates the document view title");
  check(second.fetches.length === 1, "restore saves once through the ordered save path");
  check(second.fetches[0].url === "/api/docs/save", "restore uses the title-aware save endpoint");
  check(second.fetches[0].body.id === DOC_ID, "restore saves the correct document id");
  check(second.fetches[0].body.content === NEW_BODY, "restore sends the recovered body");
  check(second.fetches[0].body.title === NEW_TITLE, "restore sends the recovered rename");
  check(second.fetches[0].body.title !== OLD_TITLE, "restore never sends the body under the old title");
  check(local.getItem(key) === null, "a successful restore clears the local draft");
  console.log("  rename + offline edit -> body and title restored together");
}

async function legacyBodyOnlyDraft() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const seed = boot({ local, session, oldTitle: "Legacy title", online: false, fetchImpl: refuse });
  check(seed.sandbox.GBOfflineDraft.save("docs:legacy", "<p>Legacy body</p>") === true, "a legacy body-only draft can be stored");
  const raw = JSON.parse(local.getItem("gb-offline-draft:docs:legacy"));
  check(!Object.prototype.hasOwnProperty.call(raw, "title"), "the legacy draft record has no title to fabricate");

  const app = boot({
    local, session, docId: "legacy", oldTitle: "Legacy title", online: true, fetchImpl: accept
  });
  app.sandbox.restoreDocDraft();
  await app.sandbox.flushDocSave("legacy");

  check(app.article.innerHTML === "<p>Legacy body</p>", "a legacy draft still restores its body");
  check(app.title.value === "Legacy title", "a legacy draft does not invent a rename");
  check(app.fetches[0].url === "/api/docs/autosave", "a legacy draft stays on the body-only path");
  check(!Object.prototype.hasOwnProperty.call(app.fetches[0].body, "title"), "a legacy restore sends no title field");
  console.log("  legacy body-only draft -> body restored, no fabricated rename");
}

async function titlesStayWithTheirDocuments() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const seed = boot({ local, session, oldTitle: "A before", online: false, fetchImpl: refuse });
  check(seed.sandbox.GBOfflineDraft.save("docs:doc-a", "<p>A body</p>", { title: "A renamed" }) === true, "document A drafts its own title");
  check(seed.sandbox.GBOfflineDraft.save("docs:doc-b", "<p>B body</p>", { title: "B renamed" }) === true, "document B drafts its own title");

  const app = boot({
    local, session, docId: "doc-b", oldTitle: "B before", online: true, fetchImpl: accept
  });
  app.sandbox.restoreDocDraft();
  await app.sandbox.flushDocSave("doc-b");

  check(app.title.value === "B renamed", "document B restores its own title");
  check(app.title.value.indexOf("A ") !== 0, "document A's title never appears in document B");
  check(app.article.innerHTML === "<p>B body</p>", "document B restores its own body");
  check(local.getItem("gb-offline-draft:docs:doc-a") !== null, "restoring document B leaves document A's draft untouched");
  console.log("  two open documents -> titles stay with their document id");
}

async function newerServerTitleWins() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const seed = boot({ local, session, oldTitle: OLD_TITLE, online: false, fetchImpl: refuse });
  check(seed.sandbox.GBOfflineDraft.save("docs:doc-3769", NEW_BODY, {
    title: NEW_TITLE,
    baseTitle: OLD_TITLE
  }) === true, "a draft records the server title it started from");

  const app = boot({
    local, session, oldTitle: "Renamed by someone else", online: true, fetchImpl: accept
  });
  app.sandbox.restoreDocDraft();
  await app.sandbox.flushDocSave(DOC_ID);

  check(app.title.value === "Renamed by someone else", "an older draft does not replace a newer accepted rename");
  check(app.fetches[0].body.content === NEW_BODY, "the body is still recovered");
  check(!Object.prototype.hasOwnProperty.call(app.fetches[0].body, "title"), "the stale draft title is not sent with the body");
  console.log("  newer server rename -> stale draft title is not applied");
}

async function identityScopeStillProtectsTheTitle() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const seed = boot({ local, session, oldTitle: OLD_TITLE, online: false, fetchImpl: refuse });
  check(seed.sandbox.GBOfflineDraft.save("docs:doc-3769", NEW_BODY, {
    title: NEW_TITLE
  }) === true, "the draft stores title under the identity scope");
  const raw = JSON.parse(local.getItem("gb-offline-draft:docs:doc-3769"));
  check(raw.s === "o1|u1", "the title and body share the identity scope");
  check(raw.title === NEW_TITLE, "the scoped record carries the rename");

  const other = boot({
    local, session, user: { id: "u2", org_id: "o1" },
    oldTitle: OLD_TITLE, online: true, fetchImpl: accept
  });
  check(other.sandbox.GBOfflineDraft.load("docs:doc-3769") === null, "another identity cannot read the drafted title or body");
  other.sandbox.restoreDocDraft();
  await other.sandbox.flushDocSave(DOC_ID);
  check(other.fetches.length === 0, "another identity restores nothing from the draft");
  check(other.title.value === OLD_TITLE, "another identity keeps its own title");
  console.log("  identity switch -> scoped title is not readable or restorable");
}

// #3769 acceptance — a full store (QuotaExceededError) must neither keep nor
// claim a draft, and the rename it carried may not be shown as recovered.
async function quotaStoresAndClaimsNothing() {
  const local = new MemoryStorage();
  local.rejectWrites = true;
  const first = boot({ local, session: new MemoryStorage(), oldTitle: OLD_TITLE, online: false, fetchImpl: refuse });
  first.sandbox.scheduleSave(DOC_ID, NEW_BODY, NEW_TITLE);
  await first.sandbox.flushDocSave(DOC_ID);
  check(local.getItem("gb-offline-draft:docs:" + DOC_ID) === null, "a quota-rejected write keeps no draft");
  check(!bannerVisible(first.document), "a quota-rejected write raises no kept-draft banner");
  check(first.status.textContent.indexOf("draft kept") === -1 &&
    first.status.textContent.indexOf("not saved") !== -1,
    "a quota-rejected write reports the loss, never 'draft kept'");

  const second = boot({ local, oldTitle: OLD_TITLE, online: true, fetchImpl: accept });
  second.sandbox.checkDocDraftOnLoad();
  check(!bannerVisible(second.document) && second.title.value === OLD_TITLE &&
    second.article.innerHTML === OLD_BODY,
    "a full store leaves no prompt and keeps the server title and body");

  // A merge refusal also promises the local copy; with the store full that
  // promise is false, so the status must name the loss instead of "still kept".
  const conflictLocal = new MemoryStorage();
  conflictLocal.rejectWrites = true;
  const conflict = boot({ local: conflictLocal, oldTitle: OLD_TITLE, online: true, fetchImpl: accept });
  const conflictFile = path.join(SUITE, "docs/modules/02a_save_conflict.js");
  vm.runInContext(fs.readFileSync(conflictFile, "utf8"), conflict.sandbox, { filename: conflictFile });
  conflict.sandbox.DocsConflictGuard = {
    enabled: true, MAX_RETRIES: 2,
    state: () => ({ baseVersion: 1, baseContent: OLD_BODY }),
    reconcile: () => Promise.resolve({ body: NEW_BODY, expectedVersion: 1 }),
    observe: () => ({ mismatch: true }),
    accept() {}, settle() {}, status: () => ""
  };
  conflict.sandbox.scheduleSave(DOC_ID, NEW_BODY, NEW_TITLE);
  await conflict.sandbox.flushDocSave(DOC_ID);
  check(conflictLocal.getItem("gb-offline-draft:docs:" + DOC_ID) === null &&
    conflict.sandbox.docsWrites.has(DOC_ID),
    "a refused conflict draft stores nothing yet stays queued");
  check(conflict.status.textContent.indexOf("still kept") === -1 &&
    conflict.status.textContent.indexOf("not saved") !== -1,
    "a refused conflict draft reports the loss, never 'still kept'");
  console.log("  quota -> nothing stored, no draft or rename claimed");
}

(async () => {
  await renameOfflineThenRestore();
  await legacyBodyOnlyDraft();
  await titlesStayWithTheirDocuments();
  await newerServerTitleWins();
  await identityScopeStillProtectsTheTitle();
  await quotaStoresAndClaimsNothing();
  await plainLoadOffersRestoreOnce();
  await unavailableDraftsStayExplained();
  loadPathsRunTheCheck();
  console.log("issue #3769 docs offline draft title: " + passed + " checks passed, 0 failed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
