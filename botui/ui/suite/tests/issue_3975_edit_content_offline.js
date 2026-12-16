#!/usr/bin/env node
"use strict";

/*
 * #3975 — Edit content must open a dedicated editor bound to the selected
 * approval and revision. Opening, cancelling and saving an unchanged draft
 * send no update; a deliberate save sends exactly the editor text once, and a
 * late load or a failed save never submits the New approval draft or a
 * generated hash.
 *
 * Runs the shipped approvals state and editor modules in a Node vm over the
 * mini DOM. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3975_edit_content_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const MODULES = path.join(SUITE, "approvals/modules");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "approvals-edit-title", "approvals-edit-revision", "approvals-edit-label",
  "approvals-edit-loading", "approvals-edit-unavailable", "approvals-edit-source-bound",
  "approvals-edit-impact-draft", "approvals-edit-impact-routed", "approvals-edit-required",
  "approvals-edit-unchanged", "approvals-edit-saving", "approvals-edit-revision-changed",
  "approvals-edit-failed", "approvals-edit-saved", "approvals-edit-save",
  "approvals-edit-cancel"
];
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function src(rel) { return fs.readFileSync(path.join(SUITE, rel), "utf8"); }
function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
async function flush() {
  for (let i = 0; i < 24; i += 1) await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
  for (let i = 0; i < 8; i += 1) await Promise.resolve();
}
function t(key, fallback) { return fallback == null ? String(key) : String(fallback); }

function record(overrides) {
  return Object.assign({
    id: "X",
    doc_id: "doc-X",
    title: "Contract X",
    owner: "owner",
    status: "in_review",
    version_hash: "hash-X",
    route: [],
    current_step: 0,
    decisions: []
  }, overrides);
}

function boot(options) {
  const opts = options || {};
  const document = createDocument();
  document.body.innerHTML = [
    '<div id="apprStatus"></div>',
    '<dialog id="apprEditDialog" class="gb-appr-edit-dialog">',
    '<form id="apprEditForm">',
    '<header><h2 id="apprEditTitle"></h2><span id="apprEditRevision"></span></header>',
    '<p id="apprEditRecord"></p>',
    '<p id="apprEditImpact"></p>',
    '<label for="apprEditContent"></label>',
    '<textarea id="apprEditContent"></textarea>',
    '<p id="apprEditSource"></p>',
    '<div id="apprEditStatus" role="status" aria-live="polite"></div>',
    '<button type="button" id="apprEditCancel"></button>',
    '<button type="submit" id="apprEditSave"></button>',
    '</form>',
    '</dialog>'
  ].join("");

  const creationDraft = document.createElement("textarea");
  creationDraft.id = "apprContent";
  creationDraft.value = opts.creationDraft || "";
  document.body.appendChild(creationDraft);
  const editButton = document.createElement("button");
  editButton.setAttribute("data-action", "edit");
  editButton.setAttribute("data-id", opts.record.id);
  document.body.appendChild(editButton);

  const calls = { getDocument: [], getRevision: [], getApproval: 0, update: [], refreshes: 0, status: null };
  const storage = { getItem() { return null; }, setItem() {}, removeItem() {} };
  const sandbox = {
    window: null,
    document,
    console,
    Date,
    JSON,
    Object,
    Array,
    String,
    Error,
    Promise,
    Math,
    Number,
    setTimeout(fn) { fn(); return 0; },
    clearTimeout() {},
    addEventListener() {},
    removeEventListener() {},
    sessionStorage: storage,
    localStorage: storage,
    gbT: t
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "01_state.js"), "utf8"), sandbox, {
    filename: "01_state.js"
  });
  const A = sandbox.GBApprovals;
  A.state.record = opts.record;
  A.state.selectedId = opts.record.id;
  A.api = {
    getDocument(id) {
      calls.getDocument.push(id);
      return opts.getDocument ? opts.getDocument(id) : Promise.resolve({ content: "Original content" });
    },
    getRevision(id) {
      calls.getRevision.push(id);
      return opts.getRevision ? opts.getRevision(id)
        : Promise.resolve({ revision: { content: "Bound content" } });
    },
    getApproval(id) {
      calls.getApproval += 1;
      return opts.getApproval ? opts.getApproval(id) : Promise.resolve({ approval: opts.record });
    },
    updateContent(id, body) {
      calls.update.push({ id, body });
      return opts.updateContent ? opts.updateContent(id, body)
        : Promise.resolve({ approval: Object.assign({}, opts.record, { status: "invalidated" }) });
    }
  };
  A.setStatus = function (message, isError) { calls.status = { message, isError: Boolean(isError) }; };
  A.render = { renderAll() {} };
  A.events = { refresh() { calls.refreshes += 1; return Promise.resolve(null); } };
  vm.runInContext(fs.readFileSync(path.join(MODULES, "09_edit.js"), "utf8"), sandbox, {
    filename: "09_edit.js"
  });

  return {
    document,
    sandbox,
    A,
    calls,
    creationDraft,
    editButton,
    dialog: document.getElementById("apprEditDialog"),
    content: document.getElementById("apprEditContent"),
    save: document.getElementById("apprEditSave"),
    cancel: document.getElementById("apprEditCancel"),
    status: document.getElementById("apprEditStatus"),
    impact: document.getElementById("apprEditImpact"),
    source: document.getElementById("apprEditSource"),
    revision: document.getElementById("apprEditRevision")
  };
}

function contracts() {
  LOCALES.forEach((locale) => {
    const ftl = read("botlib/locales/" + locale + "/ui-approvals.ftl");
    KEYS.forEach((key) => {
      check(new RegExp("^" + key + " = .+", "m").test(ftl), locale + " missing " + key);
    });
  });
  const html = src("approvals/approvals.html");
  check(html.indexOf('id="apprEditDialog"') !== -1, "the editor dialog is in the app markup");
  check(html.indexOf("09_edit.js") !== -1, "the app loads the editor module");
  check(html.indexOf("09_edit.js") < html.indexOf("99_init.js"), "the editor binds before init");
  const events = src("approvals/modules/04_events.js");
  const editFn = events.slice(events.indexOf("function edit("), events.indexOf("function delegate("));
  check(editFn.indexOf("updateContent") === -1, "the click handler no longer submits content");
  check(editFn.indexOf("apprContent") === -1, "the click handler no longer reads the creation draft");
  check(editFn.indexOf('"-edited"') === -1, "the generated hash fallback is gone");
  const editor = src("approvals/modules/09_edit.js");
  check(editor.indexOf("apprContent") === -1, "the editor never reads the creation textarea");
  check(editor.indexOf("showModal") !== -1 && editor.indexOf('addEventListener("cancel"') !== -1,
    "the editor opens modally and handles Escape");
  const css = src("approvals/approvals.css");
  check(css.indexOf(".gb-appr-edit-dialog") !== -1, "the dialog has its own styles");
  check(css.indexOf("min-height: 44px") !== -1, "editor actions keep 44 px touch targets");
  check(css.indexOf("var(--id-") !== -1 && css.indexOf("var(--id-focus)") !== -1,
    "the dialog uses identity tokens and the focus ring token");
  check(css.indexOf("@media (max-width: 550px)") !== -1, "phone width gets a full-screen editor");
  console.log("  copy, markup, wiring and styles: contracts hold");
}

async function opensSelectedContentWithoutWriting() {
  const app = boot({ record: record(), creationDraft: "Draft Y" });
  await app.A.edit.open(app.editButton);
  await flush();

  check(app.calls.update.length === 0, "opening sends no update");
  check(app.dialog.hidden === false, "the editor is visible");
  check(app.content.value === "Original content", "the live document is loaded");
  check(app.creationDraft.value === "Draft Y", "the New approval draft is untouched");
  check(app.A.edit.state().id === "X", "the editor is bound to the selected id");
  check(app.A.edit.state().baseHash === "hash-X", "the editor is bound to the routed revision");
  check(app.revision.textContent.indexOf("hash-X") !== -1, "the editor names the revision it edits");
  check(app.impact.textContent.toLowerCase().indexOf("invalidates") !== -1,
    "an active review is told that saving invalidates it");
  check(app.save.disabled === false, "the save action is available once content loads");
  console.log("  open -> live content, bound id/revision, draft Y untouched");
}

async function openCancelAndUnchangedWriteNothing() {
  const app = boot({ record: record(), creationDraft: "" });
  await app.A.edit.open(app.editButton);
  await flush();

  app.content.value = "Original content";
  app.save.click();
  await flush();
  check(app.calls.update.length === 0, "saving an unchanged draft sends no update");
  check(app.calls.getApproval === 0, "saving unchanged does not even re-read the record");
  check(app.dialog.hidden === false, "the editor stays open with no changes");
  check(app.status.textContent.toLowerCase().indexOf("no changes") !== -1,
    "the editor says there is nothing to save");

  app.content.value = "Edited then cancelled";
  app.cancel.click();
  await flush();
  check(app.calls.update.length === 0, "cancel sends no update");
  check(app.calls.getApproval === 0, "cancel sends no record read");
  check(app.dialog.hidden === true, "cancel closes the editor");
  check(app.document.activeElement === app.editButton, "cancel returns focus to the initiating action");
  check(app.creationDraft.value === "", "cancel leaves the creation form alone");
  console.log("  open, cancel and unchanged save: zero update requests");
}

async function deliberateSaveUsesEditorTextOnly() {
  const app = boot({ record: record(), creationDraft: "Draft Y" });
  await app.A.edit.open(app.editButton);
  await flush();

  app.content.value = "Changed X";
  app.save.click();
  await flush();

  check(app.calls.getApproval === 1, "save re-reads the current revision once");
  check(app.calls.update.length === 1, "a deliberate save sends exactly one update");
  check(app.calls.update[0].id === "X", "the update targets the selected record");
  check(JSON.stringify(app.calls.update[0].body) === '{"content":"Changed X"}',
    "the payload carries only the editor text");
  check(app.calls.update[0].body.content !== "Draft Y", "the New approval draft never reaches the server");
  check(app.dialog.hidden === true, "a successful save closes the editor");
  check(app.calls.refreshes === 1, "the queue is refreshed after the save");
  check(app.calls.status && app.calls.status.message.toLowerCase().indexOf("invalidated") !== -1,
    "the invalidated status is announced");
  check(app.creationDraft.value === "Draft Y", "the unrelated draft survives the save");
  console.log("  save once -> payload, revision check, invalidated status, draft Y intact");
}

async function revisionChangeBlocksTheWrite() {
  const app = boot({
    record: record(),
    getApproval() { return Promise.resolve({ approval: record({ version_hash: "hash-Y" }) }); }
  });
  await app.A.edit.open(app.editButton);
  await flush();
  app.content.value = "Changed after a peer edit";
  app.save.click();
  await flush();

  check(app.calls.update.length === 0, "a revision change blocks the write");
  check(app.dialog.hidden === false, "the editor stays open after a revision change");
  check(app.content.value === "Changed after a peer edit", "the typed text is preserved");
  check(app.status.textContent.toLowerCase().indexOf("changed") !== -1,
    "the editor explains that the revision moved");
  console.log("  changed revision -> no update, text preserved");
}

async function failedSavePreservesTheEdit() {
  const app = boot({
    record: record(),
    updateContent() { return Promise.reject(new Error("offline")); }
  });
  await app.A.edit.open(app.editButton);
  await flush();
  app.content.value = "Changed X";
  app.save.click();
  await flush();

  check(app.calls.update.length === 1, "the failed save was attempted once");
  check(app.dialog.hidden === false, "a failed save keeps the editor open");
  check(app.content.value === "Changed X", "a failed save preserves the typed text");
  check(app.save.disabled === false, "the reviewer can retry after a failure");
  check(app.status.textContent.indexOf("offline") !== -1, "the failure reason is shown");
  console.log("  failed save -> editor, text and retry action survive");
}

async function shiftedSelectionNeverSubmits() {
  let release = null;
  const gate = new Promise((resolve) => { release = resolve; });
  const app = boot({ record: record(), getDocument() { return gate; } });
  const pending = app.A.edit.open(app.editButton);
  await flush();
  check(app.dialog.hidden === false, "the editor opens while content is loading");

  app.A.state.selectedId = "B";
  release({ content: "Late X content" });
  await pending;
  await flush();

  check(app.calls.update.length === 0, "a record switch during loading sends no update");
  check(app.dialog.hidden === true, "a record switch during loading closes the editor");
  console.log("  switch during load -> no cross-record submission");
}

async function unavailableAndBoundFallbacks() {
  const denied = boot({
    record: record(),
    getDocument() { return Promise.reject(new Error("denied")); },
    getRevision() { return Promise.reject(new Error("denied")); }
  });
  await denied.A.edit.open(denied.editButton);
  await flush();
  check(denied.content.disabled === true, "an unavailable document leaves the editor read-only");
  check(denied.save.disabled === true, "an unavailable document cannot be saved");
  check(denied.status.textContent.toLowerCase().indexOf("unavailable") !== -1,
    "the editor explains why editing is unavailable");
  check(denied.calls.update.length === 0, "an unavailable document sends no update");

  const bound = boot({
    record: record(),
    getDocument() { return Promise.reject(new Error("missing")); },
    getRevision() { return Promise.resolve({ revision: { content: "Bound X" } }); }
  });
  await bound.A.edit.open(bound.editButton);
  await flush();
  check(bound.content.value === "Bound X", "the captured revision is used when the live document fails");
  check(bound.source.textContent.toLowerCase().indexOf("captured") !== -1,
    "the editor says the captured revision is shown");
  check(bound.save.disabled === false, "the captured revision is editable");
  check(bound.calls.update.length === 0, "loading the fallback sends no update");

  const blank = boot({ record: record() });
  await blank.A.edit.open(blank.editButton);
  await flush();
  blank.content.value = "   ";
  blank.save.click();
  await flush();
  check(blank.calls.update.length === 0, "blank content is never submitted");
  check(blank.status.textContent.toLowerCase().indexOf("empty") !== -1,
    "blank content is explained before any request");
  console.log("  unavailable, captured fallback and blank content: no writes");
}

(async () => {
  contracts();
  await opensSelectedContentWithoutWriting();
  await openCancelAndUnchangedWriteNothing();
  await deliberateSaveUsesEditorTextOnly();
  await revisionChangeBlocksTheWrite();
  await failedSavePreservesTheEdit();
  await shiftedSelectionNeverSubmits();
  await unavailableAndBoundFallbacks();
  console.log("issue #3975 approvals edit content: " + passed + " checks passed, 0 failed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
