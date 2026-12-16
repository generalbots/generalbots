#!/usr/bin/env node
"use strict";

/*
 * #3723 — offline draft retention, recovery and disposal on a shared device.
 *
 * The shipped offline store (js/offline-draft.js), identity scope
 * (js/session-isolation.js) and the docs recovery prompt (docs/modules/
 * 02_save.js) run in Node vm contexts over in-memory storage and the mini DOM.
 * Two synthetic users share one browser profile:
 *   - the original editor recovers an offline edit after a browser restart;
 *   - the next user cannot read that draft, even if they skip sign-out;
 *   - sign-out disposes local drafts and the original editor is told when a
 *     draft is unavailable because of sign-out/expiry/legacy storage;
 *   - an interrupted upgrade (unscoped legacy record) never crosses users.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3723_offline_draft_retention_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const JS_DIR = path.join(SUITE, "js");
const ISOLATION = path.join(JS_DIR, "session-isolation.js");
const DRAFT = path.join(JS_DIR, "offline-draft.js");
const DOCS_SAVE = path.join(SUITE, "docs/modules/02_save.js");
const DOC_ID = "doc-3723";
const DRAFT_KEY = "gb-offline-draft:docs:" + DOC_ID;
const A = { id: "u1", org_id: "o1", branch_id: "b1" };
const B = { id: "u2", org_id: "o1", branch_id: "b1" };
const A_OTHER_BRANCH = { id: "u1", org_id: "o1", branch_id: "b2" };

let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

class MemoryStorage {
  constructor(initial) {
    this.data = Object.assign({}, initial || {});
  }
  get length() { return Object.keys(this.data).length; }
  key(index) { return Object.keys(this.data)[index] || null; }
  getItem(key) {
    return Object.prototype.hasOwnProperty.call(this.data, key) ? this.data[key] : null;
  }
  setItem(key, value) { this.data[key] = String(value); }
  removeItem(key) { delete this.data[key]; }
}

function draftKeys(storage) {
  return Object.keys(storage.data).filter((key) => key.indexOf("gb-offline-draft:") === 0);
}

function loadTab(local, session, opts) {
  const o = opts || {};
  const document = createDocument();
  const sandbox = {
    window: null,
    document,
    localStorage: local,
    sessionStorage: session,
    console: { log() {}, warn() {}, error() {}, debug() {} },
    navigator: { onLine: o.online !== false },
    setTimeout() { return 0; },
    clearTimeout() {},
    addEventListener() {},
    removeEventListener() {}
  };
  if (o.ttlMs) sandbox.GB_OFFLINE_DRAFT_TTL_MS = o.ttlMs;
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(ISOLATION, "utf8"), sandbox, { filename: ISOLATION });
  if (o.applyIdentity !== false && o.user) {
    sandbox.GBSessionIsolation.applyIdentity(o.user);
  }
  vm.runInContext(fs.readFileSync(DRAFT, "utf8"), sandbox, { filename: DRAFT });
  return sandbox;
}

function bootDocs(local, session, user, ttlMs) {
  const document = createDocument();
  const title = document.createElement("input");
  title.id = "docTitle";
  title.value = "Title 3723";
  document.body.appendChild(title);

  const view = document.createElement("div");
  view.id = "doc-view";
  view.setAttribute("data-id", DOC_ID);
  view.setAttribute("data-title", "Title 3723");
  document.body.appendChild(view);

  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = DOC_ID;
  article.innerHTML = "<p>Server body</p>";
  document.body.appendChild(article);

  const sandbox = {
    window: null,
    document,
    localStorage: local,
    sessionStorage: session,
    console: { log() {}, warn() {}, error() {}, debug() {} },
    navigator: { onLine: true },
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
    Blob,
    setTimeout() { return 0; },
    clearTimeout() {},
    addEventListener() {},
    removeEventListener() {},
    SAVE_DEBOUNCE_MS: 1500,
    SAVE_OK_COLOR: "ok",
    SAVE_ERR_COLOR: "err",
    docsT(key, fallback) { return fallback || key; },
    getActiveArticle() { return article; },
    docsEnsureArticleDocId(node) { return node.dataset.docId; },
    fetch() { return Promise.reject(new Error("offline")); }
  };
  if (ttlMs) sandbox.GB_OFFLINE_DRAFT_TTL_MS = ttlMs;
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(ISOLATION, "utf8"), sandbox, { filename: ISOLATION });
  sandbox.GBSessionIsolation.applyIdentity(user);
  vm.runInContext(fs.readFileSync(DRAFT, "utf8"), sandbox, { filename: DRAFT });
  vm.runInContext(fs.readFileSync(DOCS_SAVE, "utf8"), sandbox, { filename: DOCS_SAVE });
  return sandbox;
}

function bannerText(sandbox) {
  const banner = sandbox.document.getElementById("gb-offline-banner");
  return banner ? banner.textContent.trim() : "";
}

/* 1. The original editor survives a browser restart. */
function originalEditorRecoversAfterRestart() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const first = loadTab(local, session, { user: A });
  check(first.GBOfflineDraft.save("docs:" + DOC_ID, "<p>Offline edit</p>", {
    title: "Renamed offline"
  }) === true, "user A stores an offline draft");

  const stored = JSON.parse(local.getItem(DRAFT_KEY));
  check(stored.v === 2, "the record carries the current schema version");
  check(stored.s === "o1|b1|u1", "the record carries the full identity scope");
  check(typeof stored.t === "number" && stored.t > 0, "the record carries a write time");
  check(stored.title === "Renamed offline", "the pending rename travels with the body");

  // Browser restart: same profile, marker still A, fresh module state.
  const restarted = loadTab(local, session, { user: A });
  const draft = restarted.GBOfflineDraft.load("docs:" + DOC_ID);
  check(!!draft, "user A sees the draft again after a restart");
  check(draft.c === "<p>Offline edit</p>", "the recovered body is the offline edit");
  check(draft.title === "Renamed offline", "the recovered rename is kept");
  check(restarted.GBOfflineDraft.loadState("docs:" + DOC_ID).state === "ok",
    "the recovery is reported as available");
  console.log("  browser restart -> original editor recovers the draft");
}

/* 2. Sign-out disposes local drafts on a shared device. */
function signOutDisposesDrafts() {
  const local = new MemoryStorage({ "gb-theme": "dark" });
  const session = new MemoryStorage();
  const tab = loadTab(local, session, { user: A });
  tab.GBOfflineDraft.save("docs:" + DOC_ID, "<p>Secret A body</p>");

  const cleared = tab.GBSessionIsolation.clearAll();
  check(cleared.indexOf(DRAFT_KEY) !== -1, "sign-out reports the draft it removed");
  check(draftKeys(local).length === 0, "no local draft survives sign-out");
  check(local.getItem("gb-theme") === "dark", "the device theme preference survives");

  const original = loadTab(local, session, { user: A });
  check(original.GBOfflineDraft.load("docs:" + DOC_ID) === null,
    "the original editor cannot recover a draft disposed at sign-out");
  check(original.GBOfflineDraft.loadState("docs:" + DOC_ID).state === "missing",
    "the disposal is reported as missing, not as a corrupt draft");
  console.log("  sign-out -> drafts disposed, no silent resurrection");
}

/* 3. The next user on the device cannot read the previous user's draft. */
function secondUserAfterSignOutIsIsolated() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const userA = loadTab(local, session, { user: A });
  userA.GBOfflineDraft.save("docs:" + DOC_ID, "<p>Secret A body</p>");
  userA.GBSessionIsolation.clearAll();

  const userB = loadTab(local, session, { user: B });
  check(userB.GBOfflineDraft.load("docs:" + DOC_ID) === null,
    "user B reads nothing after user A signed out");
  check(userB.GBOfflineDraft.loadState("docs:" + DOC_ID).state === "missing",
    "user B is not shown an A draft");
  check(userB.GBOfflineDraft.save("docs:" + DOC_ID, "<p>B body</p>") === true,
    "user B writes their own draft");
  check(JSON.parse(local.getItem(DRAFT_KEY)).s === "o1|b1|u2",
    "B's draft is scoped to B");

  check(userA.GBOfflineDraft.load("docs:" + DOC_ID) === null,
    "user A cannot read B's draft");
  check(userA.GBOfflineDraft.loadState("docs:" + DOC_ID).state === "other-user",
    "another identity's draft is reported without exposing content");
  console.log("  shared device -> per-user isolation holds in both directions");
}

/* 4. A crash (no sign-out) followed by a new user still purges A's draft. */
function crashThenSecondUserIsIsolated() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const tabA = loadTab(local, session, { user: A });
  tabA.GBOfflineDraft.save("docs:" + DOC_ID, "<p>Secret A body</p>");
  const lateWrite = function () {
    return tabA.GBOfflineDraft.save("docs:" + DOC_ID, "<p>A late queued write</p>");
  };

  const tabB = loadTab(local, session, { user: B });
  check(tabB.GBSessionIsolation.currentScope() === "o1|b1|u2",
    "user B claims the profile after A's interrupted session");
  check(draftKeys(local).length === 0, "the identity switch purges A's draft");
  check(tabB.GBOfflineDraft.load("docs:" + DOC_ID) === null,
    "B cannot read the purged draft");
  check(lateWrite() === false, "A's late queued write is refused");
  check(draftKeys(local).length === 0, "the late write cannot resurrect A's draft");
  console.log("  crash + second user -> draft purged, stale write refused");
}

/* 5. A changed branch/workspace is also a draft boundary. */
function changedScopeDisposesDraft() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const tab = loadTab(local, session, { user: A });
  tab.GBOfflineDraft.save("docs:" + DOC_ID, "<p>Branch one body</p>");

  const switched = tab.GBSessionIsolation.applyIdentity(A_OTHER_BRANCH);
  check(switched.changed === true, "a branch change is an identity change");
  check(switched.cleared.indexOf(DRAFT_KEY) !== -1, "the branch change removes the draft");
  check(tab.GBOfflineDraft.load("docs:" + DOC_ID) === null,
    "the draft from branch one is unavailable in branch two");
  console.log("  changed scope -> draft disposed");
}

/* 6. Policy expiry removes a stale draft and explains it. */
function expiredDraftIsRemovedAndExplained() {
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const old = Date.now() - 60 * 60 * 1000;
  local.setItem(DRAFT_KEY, JSON.stringify({
    v: 2, t: old, c: "<p>Expired body</p>", s: "o1|b1|u1"
  }));
  const tab = loadTab(local, session, { user: A, ttlMs: 1000 });
  check(tab.GBOfflineDraft.ttlMs() === 1000, "a policy TTL can be configured");
  check(tab.GBOfflineDraft.loadState("docs:" + DOC_ID).state === "expired",
    "an old draft is classified as expired");
  check(local.getItem(DRAFT_KEY) === null, "the expired draft is removed");
  check(tab.GBOfflineDraft.load("docs:" + DOC_ID) === null,
    "the expired draft is never restored");

  // The docs prompt gives a precise, non-content explanation.
  const docsLocal = new MemoryStorage();
  docsLocal.setItem(DRAFT_KEY, JSON.stringify({
    v: 2, t: old, c: "<p>Expired body</p>", s: "o1|b1|u1"
  }));
  const docs = bootDocs(docsLocal, new MemoryStorage(), A, 1000);
  docs.checkDocDraftOnLoad();
  check(bannerText(docs).indexOf("expired") !== -1,
    "the docs prompt explains that the local draft expired (got: " + bannerText(docs) + ")");
  check(bannerText(docs).indexOf("Expired body") === -1,
    "the explanation never prints draft content");
  console.log("  policy expiry -> removed and explained without content");
}

/* 7. An interrupted upgrade leaves unscoped legacy records. */
function legacyUpgradeNeverCrossesUsers() {
  const local = new MemoryStorage();
  local.setItem("gb-offline-draft:docs:legacy", JSON.stringify({
    t: Date.now(), c: "<p>Legacy A body</p>"
  }));

  const userA = loadTab(local, new MemoryStorage(), { user: A });
  check(userA.GBOfflineDraft.load("docs:legacy") === null,
    "an unscoped legacy draft is not restored to the first user");
  check(userA.GBOfflineDraft.loadState("docs:legacy").state === "legacy",
    "the legacy record is reported as unavailable");
  check(local.getItem("gb-offline-draft:docs:legacy").indexOf("Legacy A body") !== -1,
    "the unscoped record is kept for a precise explanation, not silently loaded");
  const docs = bootDocs(new MemoryStorage({
    "gb-offline-draft:docs:legacy": JSON.stringify({
      t: Date.now(), c: "<p>Legacy A body</p>"
    })
  }), new MemoryStorage(), A);
  docs.document.querySelector("article").dataset.docId = "legacy";
  docs.checkDocDraftOnLoad();
  check(bannerText(docs).indexOf("older version") !== -1,
    "the docs prompt explains that an older local draft is unavailable");
  check(bannerText(docs).indexOf("Legacy A body") === -1,
    "the legacy explanation never prints draft content");

  const userB = loadTab(local, new MemoryStorage(), { user: B });
  check(userB.GBOfflineDraft.load("docs:legacy") === null,
    "the same legacy record is never handed to the next user");
  check(userB.GBOfflineDraft.loadState("docs:legacy").state !== "ok",
    "the next user never gets a recoverable legacy draft");
  console.log("  interrupted upgrade -> legacy draft stays unavailable to every user");
}

/* 8. Existing scoped records from the previous release still recover. */
function previousVersionScopedRecordRecovers() {
  const local = new MemoryStorage();
  local.setItem("gb-offline-draft:docs:v1", JSON.stringify({
    t: Date.now(), c: "<p>v1 body</p>", s: "o1|b1|u1"
  }));
  const tab = loadTab(local, new MemoryStorage(), { user: A });
  const draft = tab.GBOfflineDraft.load("docs:v1");
  check(!!draft && draft.c === "<p>v1 body</p>",
    "a scoped record written before the version field still recovers");
  console.log("  previous release -> scoped record still recovers");
}

/* 9. A draft cannot be written without a verified owner. */
function unscopedWriteIsRefused() {
  const local = new MemoryStorage();
  const tab = loadTab(local, new MemoryStorage(), { applyIdentity: false });
  check(tab.GBOfflineDraft.save("docs:" + DOC_ID, "<p>No owner</p>") === false,
    "a draft without a verified identity is refused");
  check(draftKeys(local).length === 0, "no ownerless draft is stored");
  check(tab.GBOfflineDraft.loadState("docs:" + DOC_ID).state === "missing",
    "the refused write is reported as missing");
  console.log("  no identity -> no ownerless draft");
}

/* 10. Corrupt and newer records never paint a false recovery. */
function corruptAndNewerRecordsAreHonest() {
  const local = new MemoryStorage();
  local.setItem("gb-offline-draft:docs:bad", "{not json");
  local.setItem("gb-offline-draft:docs:future", JSON.stringify({
    v: 99, t: Date.now(), c: "<p>Future body</p>", s: "o1|b1|u1"
  }));
  const tab = loadTab(local, new MemoryStorage(), { user: A });
  check(tab.GBOfflineDraft.loadState("docs:bad").state === "corrupt",
    "an unreadable record is classified as corrupt");
  check(local.getItem("gb-offline-draft:docs:bad") === null,
    "the unreadable record is removed");
  check(tab.GBOfflineDraft.load("docs:future") === null,
    "a newer-version record is not restored by this build");
  check(tab.GBOfflineDraft.loadState("docs:future").state === "newer",
    "a newer-version record is reported as newer");
  check(local.getItem("gb-offline-draft:docs:future") !== null,
    "a newer-version record is preserved for a later upgrade");
  console.log("  corrupt/newer records -> no false recovery");
}

/* 11. The docs prompt never acknowledges another identity's draft. */
function otherUserDraftIsNotAcknowledged() {
  const local = new MemoryStorage();
  local.setItem(DRAFT_KEY, JSON.stringify({
    v: 2, t: Date.now(), c: "<p>B secret body</p>", s: "o1|b1|u2"
  }));
  const docs = bootDocs(local, new MemoryStorage(), A);
  docs.checkDocDraftOnLoad();
  check(bannerText(docs) === "", "user A gets no prompt about user B's draft");
  check(local.getItem(DRAFT_KEY).indexOf("B secret body") !== -1,
    "the other user's draft is not deleted by A's read");
  console.log("  other identity -> no prompt and no read");
}

/* 12. Static wiring: both editors use the classified store. */
function editorsUseTheClassifiedStore() {
  const docs = fs.readFileSync(DOCS_SAVE, "utf8");
  const slides = fs.readFileSync(path.join(SUITE, "slides/slides-collab.js"), "utf8");
  check(docs.indexOf("loadState") !== -1,
    "the docs loader asks the store for the draft state");
  check(slides.indexOf("loadState") !== -1,
    "the slides loader asks the store for the draft state");
  check(docs.indexOf("older version") !== -1,
    "the docs loader has an explanation for legacy drafts");
  check(slides.indexOf("older version") !== -1,
    "the slides loader has an explanation for legacy drafts");
}

(async () => {
  originalEditorRecoversAfterRestart();
  signOutDisposesDrafts();
  secondUserAfterSignOutIsIsolated();
  crashThenSecondUserIsIsolated();
  changedScopeDisposesDraft();
  expiredDraftIsRemovedAndExplained();
  legacyUpgradeNeverCrossesUsers();
  previousVersionScopedRecordRecovers();
  unscopedWriteIsRefused();
  corruptAndNewerRecordsAreHonest();
  otherUserDraftIsNotAcknowledged();
  editorsUseTheClassifiedStore();
  console.log("issue #3723 offline draft retention: " + passed + " checks passed, 0 failed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
