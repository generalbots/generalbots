#!/usr/bin/env node
"use strict";

/*
 * #4122 — after a rename is saved, the toolbar title, the article heading, the
 * file-list row and the Share dialog must all name the same document. The
 * heading used to keep the title the document was mounted with, and the Share
 * dialog read a different copy.
 *
 * Runs the shipped save module, the title helper and the export/share helpers
 * in a Node vm over the mini DOM. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4122_docs_rename_title_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = path.join(SUITE, "docs", "modules");
const DOC_ID = "doc-4122";
const OLD_TITLE = "Untitled Document";
const NEW_TITLE = "qa duo 641";
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function accept() {
  return Promise.resolve({
    status: 200,
    ok: true,
    json() { return Promise.resolve({ success: true, id: DOC_ID }); }
  });
}

function boot(options) {
  const opts = options || {};
  const document = createDocument();

  const title = document.createElement("input");
  title.id = "docTitle";
  title.value = OLD_TITLE;
  document.body.appendChild(title);

  const view = document.createElement("div");
  view.id = "doc-view";
  view.dataset.id = DOC_ID;
  view.dataset.title = OLD_TITLE;
  view.innerHTML =
    '<div class="dc-view-header"><div><h2>' + OLD_TITLE + '</h2></div></div>' +
    '<article id="doc-content" contenteditable="true"><p>Body</p></article>';
  document.body.appendChild(view);

  const article = view.querySelector("#doc-content");
  article.dataset.docId = DOC_ID;

  const row = document.createElement("button");
  row.setAttribute("data-doc-id", DOC_ID);
  row.textContent = OLD_TITLE;
  document.body.appendChild(row);

  const fetches = [];
  let share = null;
  const sandbox = {
    window: null,
    document,
    console: { log: console.log, warn: console.warn, error: console.error, debug() {} },
    Date, JSON, Object, Array, String, RegExp, Math, Number, Promise, Map, Error,
    setTimeout() { return 0; },
    clearTimeout() {},
    SAVE_DEBOUNCE_MS: 1500,
    SAVE_OK_COLOR: "ok",
    SAVE_ERR_COLOR: "err",
    docsT(key, fallback) { return fallback || key; },
    getActiveArticle() { return article; },
    fetch(url, request) {
      const body = request && request.body ? JSON.parse(request.body) : {};
      fetches.push({ url, body });
      return opts.fetchImpl(fetches.length, url, body);
    }
  };
  sandbox.window = sandbox;
  sandbox.GBCollabShare = { open(details) { share = details; }, links() { return Promise.resolve([]); } };
  sandbox.docsIsBlankDocUnsaved = function () { return false; };
  sandbox.docsRefreshSidebar = function () {};
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "02_save.js"), "utf8"), sandbox, {
    filename: "02_save.js"
  });
  vm.runInContext(fs.readFileSync(path.join(MODULES, "02c_title.js"), "utf8"), sandbox, {
    filename: "02c_title.js"
  });
  vm.runInContext(fs.readFileSync(path.join(SUITE, "docs", "docs-export-helpers.js"), "utf8"), sandbox, {
    filename: "docs-export-helpers.js"
  });

  return {
    title,
    view,
    row,
    article,
    fetches,
    sandbox,
    heading() { return view.querySelector(".dc-view-header h2"); },
    share() { return share; }
  };
}

async function renameSaveThenShare() {
  const app = boot({ fetchImpl: accept });
  app.title.value = NEW_TITLE;
  app.sandbox.scheduleSave(DOC_ID, app.article.innerHTML, NEW_TITLE);
  await app.sandbox.flushDocSave(DOC_ID);

  check(app.fetches.length === 1, "the rename is saved once");
  check(app.fetches[0].url === "/api/docs/save", "the title-aware save endpoint is used");
  check(app.fetches[0].body.title === NEW_TITLE, "the saved rename is sent");

  check(app.title.value === NEW_TITLE, "the toolbar keeps the saved title");
  check(app.heading().textContent === NEW_TITLE, "the article heading shows the saved title");
  check(app.row.textContent === NEW_TITLE, "the file-list row shows the saved title");
  check(app.view.dataset.title === NEW_TITLE, "the document view carries the saved title");

  app.sandbox.openDocShare();
  check(app.share() && app.share().resourceId === DOC_ID, "Share opens for the saved document");
  check(app.share().title === "Share " + NEW_TITLE, "the Share dialog names the saved title");
  console.log("  rename -> save -> Share: toolbar, heading, list and dialog agree");
}

async function aFailedRenameDoesNotPaintTheSavedTitle() {
  const app = boot({ fetchImpl() { return Promise.reject(new Error("offline")); } });
  app.title.value = NEW_TITLE;
  app.sandbox.scheduleSave(DOC_ID, app.article.innerHTML, NEW_TITLE);
  await app.sandbox.flushDocSave(DOC_ID);

  check(app.heading().textContent === OLD_TITLE, "a failed save leaves the saved heading");
  check(app.row.textContent === OLD_TITLE, "a failed save leaves the saved file-list row");
  check(app.view.dataset.title === OLD_TITLE, "a failed save leaves the saved view title");
  check(app.title.value === NEW_TITLE, "the toolbar keeps the pending rename for retry");
  console.log("  failed save -> only the toolbar shows the pending rename");
}

async function aLateSaveNeverRenamesAnotherDocument() {
  let release = null;
  const gate = new Promise(function (resolve) { release = resolve; });
  const app = boot({ fetchImpl() { return gate.then(accept); } });
  app.sandbox.scheduleSave(DOC_ID, app.article.innerHTML, NEW_TITLE);
  const pending = app.sandbox.flushDocSave(DOC_ID);

  app.view.dataset.id = "doc-other";
  app.view.dataset.title = "Other saved";
  app.heading().textContent = "Other saved";
  app.article.dataset.docId = "doc-other";
  release();
  await pending;

  check(app.view.dataset.title === "Other saved", "a late save does not rename the open document");
  check(app.heading().textContent === "Other saved", "a late save does not repaint the open heading");
  console.log("  document switch -> a late save leaves the new document named");
}

function theServerModalResolvesTheStoredTitle() {
  const source = fs.readFileSync(
    path.join(ROOT, "botserver/crates/botdocs/src/ui_fragments/modals.rs"),
    "utf8"
  );
  check(/async fn share_title/.test(source), "the intermediate dialog resolves a title");
  check(/load_document_from_drive\(state, user\.id\(\), doc_id\)/.test(source),
    "the intermediate dialog reads the stored title from the document id");
  check(source.indexOf("share_title(&state, &user, doc_id, requested)") >= 0,
    "the intermediate dialog uses the resolved title");
  console.log("  server modal -> title comes from the saved document, not a stale payload");
}

(async () => {
  await renameSaveThenShare();
  await aFailedRenameDoesNotPaintTheSavedTitle();
  await aLateSaveNeverRenamesAnotherDocument();
  theServerModalResolvesTheStoredTitle();
  console.log("issue #4122 docs rename title: " + passed + " checks passed, 0 failed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
