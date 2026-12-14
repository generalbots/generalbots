#!/usr/bin/env node
"use strict";

/*
 * #3732 — Docs reported "Save failed — draft kept locally" even when the local
 * draft write failed (quota exceeded, storage disabled, ...). The user was told
 * the changes survived when they had not.
 *
 * Runs the shipped docs/modules/02_save.js in a Node vm over the mini DOM and
 * drives both failure branches of the save queue:
 *   - the server save fails AND localStorage rejects the draft,
 *   - the server save fails but the draft is stored,
 *   - the explicit failure offers a retry that recovers.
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

function boot(fetchImpl, draftWritable) {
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
    setTimeout() { return 0; },
    clearTimeout() {},
    SAVE_DEBOUNCE_MS: 1500,
    SAVE_OK_COLOR: "ok",
    SAVE_ERR_COLOR: "err",
    docsT(key, fallback) { return fallback || key; },
    getActiveArticle() { return article; },
    fetch(url, options) {
      fetches.push({ url, body: JSON.parse(options.body) });
      return fetchImpl(fetches.length, url, options);
    }
  };
  sandbox.window = sandbox;
  sandbox.GBOfflineDraft = {
    save(key, content) {
      drafts.push([key, content]);
      if (typeof draftWritable === "function") return draftWritable();
      return draftWritable;
    },
    clear(key) { drafts.push(["clear", key]); },
    showBanner(text) { banners.push(text); }
  };

  vm.createContext(sandbox);
  const file = path.join(SUITE, "docs/modules/02_save.js");
  vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });

  return { document, span, drafts, banners, fetches, sandbox, article };
}

function refuse() {
  return Promise.resolve({ status: 500, ok: false });
}

function accept(id) {
  return Promise.resolve({
    status: 200,
    ok: true,
    json() { return Promise.resolve({ success: true, id }); }
  });
}

function retryButton(document) {
  return document.querySelector(".save-status-retry");
}

async function failingDraftWrite() {
  const app = boot(refuse, false);
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  const text = app.span.textContent;
  check(text.indexOf("draft kept") === -1,
    "a failed draft write must not report the draft as kept (got: " + text + ")");
  check(text.indexOf("draft not kept") !== -1,
    "a failed draft write must say the draft was not kept (got: " + text + ")");
  check(app.span.style.color === "err", "the failure is shown as an error");
  check(app.drafts.length === 1, "the local draft write was attempted once");
  check(app.drafts[0][0] === "docs:doc-3732", "the draft key targets the document");
  check(app.drafts[0][1] === "<p>edited</p>", "the draft holds the edited content");
  check(app.banners.length === 0, "no 'saved locally' banner after a failed draft write");

  const retry = retryButton(app.document);
  check(!!retry, "the failure offers a retry action");
  check(retry.textContent === "Retry", "the retry action is labelled");
  console.log("  failed draft write -> " + JSON.stringify(text));
}

async function throwingDraftWrite() {
  const app = boot(refuse, () => { throw new Error("QuotaExceededError"); });
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  const text = app.span.textContent;
  check(text.indexOf("draft kept") === -1,
    "a throwing draft write must not report the draft as kept (got: " + text + ")");
  check(text.indexOf("draft not kept") !== -1,
    "a throwing draft write says the draft was not kept (got: " + text + ")");
  check(!!retryButton(app.document), "a throwing draft write still offers a retry");
  check(app.banners.length === 0, "no 'saved locally' banner after a throwing draft write");
  console.log("  throwing draft write -> " + JSON.stringify(text));
}

async function successfulDraftWrite() {
  const app = boot(refuse, true);
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  const text = app.span.textContent;
  check(text === "Save failed — draft kept locally",
    "a stored draft is reported as kept (got: " + text + ")");
  check(!retryButton(app.document), "a kept draft is not offered as a retry");
  check(app.banners.length === 1, "the offline banner appears only after a stored draft");
  check(app.banners[0].indexOf("saved locally") !== -1, "the banner mentions the local copy");
  console.log("  stored draft write -> " + JSON.stringify(text));
}

async function retryRecovers() {
  let calls = 0;
  const app = boot((count, url) => {
    calls = count;
    return count === 1 ? refuse() : accept("doc-3732");
  }, false);
  app.sandbox.scheduleSave("doc-3732", "<p>edited</p>");
  await app.sandbox.flushDocSave("doc-3732");

  const retry = retryButton(app.document);
  check(!!retry, "the retry action exists before recovering");
  retry.click();
  await app.sandbox.flushDocSave("doc-3732");

  check(calls === 2, "clicking retry sends the save again (got " + calls + " calls)");
  check(app.span.textContent === "All changes saved",
    "a successful retry reports the saved state (got: " + app.span.textContent + ")");
  check(!retryButton(app.document), "the retry action disappears after success");
  check(app.fetches[1].body.content === "<p>edited</p>",
    "the retry resends the same document content");
  console.log("  retry -> " + JSON.stringify(app.span.textContent));
}

(async () => {
  await failingDraftWrite();
  await throwingDraftWrite();
  await successfulDraftWrite();
  await retryRecovers();
  console.log("issue #3732 docs draft status: " + passed + " checks passed, 0 failed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
