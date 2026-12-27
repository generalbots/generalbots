#!/usr/bin/env node
"use strict";

/*
 * #4685 — offline proof that a refused edit is kept as an identity-scoped draft
 * and that reopening the document restores the refused draft as editable work.
 *
 * 1. An autosave refused with the shared `office_payload_too_large` machine code
 *    keeps the edited body in `GBOfflineDraft`, labels the write as failed and
 *    does not auto-rebuild or clear the edit.
 * 2. Reopening a fresh page from the same storage offers Restore; restoring puts
 *    the refused body back in the article and saves it through the normal queue.
 * 3. After the reopened draft is restored, another edit schedules and saves
 *    normally, so the recovered document remains editable.
 * Run: node botui/ui/suite/tests/issue_4685_refused_draft_reopen_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { Element, textOf, buttonsOf } = require("./issue_4685_save_dom_harness");

const SUITE = path.resolve(__dirname, "..");
const OFFLINE_DRAFT = path.join(SUITE, "js", "offline-draft.js");
const DOCS_SAVE = path.join(SUITE, "docs", "modules", "02_save.js");
const DOCS_CONFLICT = path.join(SUITE, "docs", "modules", "02a_save_conflict.js");

let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(abs) {
  return fs.readFileSync(abs, "utf8");
}

function makeStorage() {
  const data = Object.create(null);
  return {
    get length() { return Object.keys(data).length; },
    key: function (index) { return Object.keys(data)[index] || null; },
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
  };
}

function findNode(root, predicate) {
  if (!root) return null;
  if (predicate(root)) return root;
  const children = root.children || [];
  for (let i = 0; i < children.length; i += 1) {
    const found = findNode(children[i], predicate);
    if (found) return found;
  }
  return null;
}

function parseBody(call) {
  try {
    return JSON.parse(call.options && call.options.body ? call.options.body : "{}");
  } catch (_) {
    return {};
  }
}

function makePage(storage, initialBody, fetchImpl) {
  const saveStatus = new Element("span");
  saveStatus.id = "saveStatus";
  const docTitle = new Element("input");
  docTitle.id = "docTitle";
  docTitle.value = "Report";
  const article = new Element("article");
  article.id = "doc-content";
  article.dataset = { docId: "doc-1", title: "Report" };
  article.innerHTML = initialBody;
  article.setAttribute("contenteditable", "true");
  const head = new Element("head");
  const body = new Element("body");
  const document = {
    head: head,
    body: body,
    hidden: false,
    activeElement: null,
    getElementById: function (id) {
      if (id === "saveStatus") return saveStatus;
      if (id === "docTitle") return docTitle;
      return null;
    },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function (tag) { return new Element(tag); },
    addEventListener: function () {},
    removeEventListener: function () {},
  };
  const fetchCalls = [];
  const sandbox = {
    console: console,
    Promise: Promise,
    Date: Date,
    Math: Math,
    JSON: JSON,
    Map: Map,
    Blob: Blob,
    document: document,
    localStorage: storage,
    navigator: { onLine: true },
    setTimeout: function () { return 1; },
    clearTimeout: function () {},
    addEventListener: function () {},
    removeEventListener: function () {},
    SAVE_ERR_COLOR: "#b91c1c",
    SAVE_OK_COLOR: "#15803d",
    SAVE_DEBOUNCE_MS: 1500,
    docsT: function (key, fallback, params) {
      let text = fallback || key;
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    },
    docsSanitizeDocHtml: function (html) { return String(html == null ? "" : html); },
    getActiveArticle: function () { return article; },
    docsEnsureArticleDocId: function (target) {
      return target && target.dataset ? target.dataset.docId || "" : "";
    },
    docsIsReadOnly: function () { return false; },
    docsServerTitle: function () { return undefined; },
    docsApplyDocumentTitle: function () {},
    updatePageCount: function () {},
    fetch: function (url, options) {
      const call = { url: url, options: options || {} };
      fetchCalls.push(call);
      return fetchImpl(call, fetchCalls.length);
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(OFFLINE_DRAFT), sandbox, { filename: "offline-draft.js" });
  vm.runInContext(read(DOCS_SAVE), sandbox, { filename: "02_save.js" });
  vm.runInContext(read(DOCS_CONFLICT), sandbox, { filename: "02a_save_conflict.js" });
  return {
    sandbox: sandbox,
    document: document,
    article: article,
    saveStatus: saveStatus,
    fetchCalls: fetchCalls,
  };
}

function response(status, ok, body) {
  return Promise.resolve({
    status: status,
    ok: ok,
    json: function () { return Promise.resolve(body || {}); },
  });
}

(async function run() {
  const storage = makeStorage();
  storage.setItem("gb-local-identity", "user-1/workspace-a");
  const refusedBody = "<p>large edit that could not be saved</p>";

  // --- 1. refused autosave keeps a draft and does not claim success --------
  const page1 = makePage(storage, "<p>old server body</p>", function () {
    return response(413, false, {
      success: false,
      code: "office_payload_too_large",
      error: "Document too large",
    });
  });
  page1.article.innerHTML = refusedBody;
  page1.sandbox.scheduleSave("doc-1", refusedBody);
  await page1.sandbox.flushDocSave("doc-1");

  check(page1.fetchCalls.length === 1, "the refused edit attempted one save request");
  const refusedPayload = parseBody(page1.fetchCalls[0]);
  check(
    refusedPayload.id === "doc-1" && refusedPayload.content === refusedBody,
    "the refused request carried the edited body"
  );
  check(
    refusedPayload.allow_regenerate === undefined,
    "a refused write never sends an automatic rebuild opt-in"
  );
  const savedDraft = page1.sandbox.GBOfflineDraft.load("docs:doc-1");
  check(
    !!savedDraft && savedDraft.c === refusedBody && savedDraft.s === "user-1/workspace-a",
    "the refused body is preserved in an identity-scoped local draft"
  );
  check(
    page1.article.innerHTML === refusedBody && !page1.sandbox.docsIsReadOnly(),
    "the refused edit stays in the editable article"
  );
  check(
    page1.saveStatus.textContent === "Save failed — draft kept locally",
    "the refused write is labelled as a failed save, not Saved"
  );
  const failureBanner = findNode(page1.document.body, function (node) {
    return node.id === "gb-offline-banner";
  });
  check(
    !!failureBanner && failureBanner.style.display === "flex" &&
      textOf(failureBanner).indexOf("local draft is available") !== -1,
    "the failed save explains that a local draft is available"
  );

  // --- 2. reopening offers Restore and restores the refused draft ----------
  const savedUpdates = [
    {
      id: "doc-1",
      success: true,
      target: { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: true },
      fidelity: "in_place",
      previous_version: "1",
      new_version: "2",
      message: "Saved restored draft",
    },
    {
      id: "doc-1",
      success: true,
      target: { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: true },
      fidelity: "in_place",
      previous_version: "2",
      new_version: "3",
      message: "Saved edited draft",
    },
  ];
  const page2 = makePage(storage, "<p>old server body</p>", function (call, index) {
    return response(200, true, savedUpdates[index - 1] || savedUpdates[0]);
  });
  page2.sandbox.checkDocDraftOnLoad();
  const restoreBanner = findNode(page2.document.body, function (node) {
    return node.id === "gb-offline-banner";
  });
  const restoreButtons = buttonsOf(restoreBanner);
  check(
    !!restoreBanner && restoreBanner.style.display === "flex" &&
      textOf(restoreBanner).indexOf("unsaved changes from a previous session") !== -1,
    "reopening the document offers the preserved draft"
  );
  check(
    restoreButtons.length === 1 && restoreButtons[0].textContent === "Restore",
    "the reopened draft has one explicit Restore choice"
  );
  if (restoreButtons.length) restoreButtons[0].click();
  await page2.sandbox.flushDocSave("doc-1");

  check(
    page2.article.innerHTML === refusedBody,
    "Restore puts the refused body back into the article"
  );
  check(page2.fetchCalls.length === 1, "Restore saves the recovered body through the normal queue");
  const restoredPayload = parseBody(page2.fetchCalls[0]);
  check(
    restoredPayload.content === refusedBody && restoredPayload.allow_regenerate === undefined,
    "the restored save sends the preserved body without rebuilding the source"
  );
  check(
    page2.saveStatus.textContent === "All changes saved",
    "the restored draft saves cleanly on reopen"
  );
  check(
    page2.sandbox.GBOfflineDraft.load("docs:doc-1") === null,
    "the stored draft is cleared only after the restored save succeeds"
  );
  check(
    page2.article.getAttribute("contenteditable") === "true" &&
      !page2.sandbox.docsIsReadOnly(),
    "the reopened restored draft remains editable"
  );

  // --- 3. another edit after the reopened restore still saves --------------
  const editedAfterReopen = "<p>continued editing after reopen</p>";
  page2.article.innerHTML = editedAfterReopen;
  page2.sandbox.scheduleSave("doc-1", editedAfterReopen);
  await page2.sandbox.flushDocSave("doc-1");

  check(page2.fetchCalls.length === 2, "an edit after reopening schedules another save");
  const continuedPayload = parseBody(page2.fetchCalls[1]);
  check(
    continuedPayload.id === "doc-1" && continuedPayload.content === editedAfterReopen,
    "the reopened document saves the new edit instead of staying frozen"
  );
  check(
    page2.article.innerHTML === editedAfterReopen &&
      page2.saveStatus.textContent === "All changes saved" &&
      page2.sandbox.GBOfflineDraft.load("docs:doc-1") === null,
    "the continued edit is saved with no stale draft left behind"
  );

  // --- 4. a conflict-refused draft also reopens editable ------------------
  const conflictStorage = makeStorage();
  conflictStorage.setItem("gb-local-identity", "user-1/workspace-a");
  const conflictBody = "<p>conflict draft survives cold reopen</p>";
  const conflictPage = makePage(conflictStorage, "<p>server body</p>", function () {
    return response(409, false, {
      error: "The document changed since you loaded it",
      code: "doc_save_version_conflict",
      id: "doc-1",
      expected_version: 1,
      current_version: 2,
      current_content: "<p>remote body</p>",
      retry_with: { expected_version: 2 },
    });
  });
  conflictPage.article.innerHTML = conflictBody;
  conflictPage.sandbox.scheduleSave("doc-1", conflictBody, "Report");
  await conflictPage.sandbox.flushDocSave("doc-1");
  const conflictDraft = conflictPage.sandbox.GBOfflineDraft.load("docs:doc-1");
  check(
    conflictPage.fetchCalls.length === 1 &&
      !!conflictDraft && conflictDraft.c === conflictBody &&
      conflictPage.saveStatus.textContent === "Save failed — draft kept locally" &&
      conflictPage.article.innerHTML === conflictBody &&
      !conflictPage.sandbox.docsIsReadOnly(),
    "a conflict refusal keeps the edited body as an editable local draft"
  );
  const reopenedConflict = makePage(conflictStorage, "<p>server body</p>", function (call, index) {
    const previous = index === 1 ? 2 : 3;
    return response(200, true, {
      id: "doc-1", success: true,
      target: { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: true },
      fidelity: "in_place",
      previous_version: String(previous),
      new_version: String(previous + 1),
      message: "Saved conflict draft",
    });
  });
  reopenedConflict.sandbox.checkDocDraftOnLoad();
  const conflictBanner = findNode(reopenedConflict.document.body, function (node) {
    return node.id === "gb-offline-banner";
  });
  const conflictRestore = buttonsOf(conflictBanner)[0];
  check(
    !!conflictBanner && conflictBanner.style.display === "flex" &&
      !!conflictRestore && conflictRestore.textContent === "Restore",
    "reopening a conflict-refused document offers the stored draft"
  );
  if (conflictRestore) conflictRestore.click();
  await reopenedConflict.sandbox.flushDocSave("doc-1");
  check(
    reopenedConflict.fetchCalls.length === 1 &&
      parseBody(reopenedConflict.fetchCalls[0]).content === conflictBody &&
      parseBody(reopenedConflict.fetchCalls[0]).allow_regenerate === undefined &&
      reopenedConflict.article.innerHTML === conflictBody &&
      reopenedConflict.saveStatus.textContent === "All changes saved" &&
      reopenedConflict.article.getAttribute("contenteditable") === "true" &&
      reopenedConflict.sandbox.GBOfflineDraft.load("docs:doc-1") === null,
    "the restored conflict draft saves through the normal queue and stays editable"
  );
  const conflictNext = "<p>continued edit after conflict reopen</p>";
  reopenedConflict.article.innerHTML = conflictNext;
  reopenedConflict.sandbox.scheduleSave("doc-1", conflictNext, "Report");
  await reopenedConflict.sandbox.flushDocSave("doc-1");
  check(
    reopenedConflict.fetchCalls.length === 2 &&
      parseBody(reopenedConflict.fetchCalls[1]).content === conflictNext &&
      reopenedConflict.saveStatus.textContent === "All changes saved",
    "a reopened conflict draft remains editable and saves the next edit"
  );

  if (failures.length) {
    console.error("#4685 refused draft reopen checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4685 refused draft reopen checks passed: " + passed);
})().catch(function (error) {
  console.error("FAIL runtime error: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
