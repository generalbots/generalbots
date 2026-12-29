#!/usr/bin/env node
"use strict";
/*
 * #4833 — first-edit state regressions for the virtualized Docs save path:
 *  1. a loaded document establishes its revision (empty HTMX version is
 *     unknown, never revision 0) and binds it to the virtual model;
 *  2. the default page-setup wrapper from a typing save stays a compact
 *     block_patch, while a changed page layout still saves the wrapper;
 *  3. a real find/replace edit on a fresh 10k virtual model sends one ~160 B
 *     block_patch op with no whole `content` and advances the baseline;
 *  4. a whole-body fallback rebases the virtual model so the next small edit
 *     is still a clean block patch.
 * Run: node botui/ui/suite/tests/issue_4833_docs_first_edit_state_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const DOCS = path.join(ROOT, "botui/ui/suite/docs");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const planner = require(path.join(DOCS, "docs-block-delta-plan.js"));

const DEFAULT_SETUP =
  '<div class="docs-page-setup" contenteditable="false" aria-hidden="true" ' +
  'data-page-size="a4" data-page-orient="portrait" data-page-margin="96" ' +
  'style="display:none"></div>';

function loadVirtual(extra) {
  const context = Object.assign({ console, setTimeout, clearTimeout, Math }, extra || {});
  context.window = context;
  vm.createContext(context);
  [
    "94_virtual_model.js",
    "94b_virtual_search.js",
    "95_virtual_dom.js",
    "95_virtual_editor.js",
    "96_virtual_integration.js",
    "94d_virtual_revision.js"
  ].forEach((name) => {
    const file = path.join(DOCS, "modules", name);
    vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
  });
  return context;
}

function loadConflictGuard() {
  const context = { console };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/docs/docs-conflict-guard.js"), context,
    { filename: "docs-conflict-guard.js" });
  return context;
}

function loadSaveConflict(options) {
  const context = Object.assign({
    console, Promise, JSON, Number, String, Object, Array, Math, isFinite,
    encodeURIComponent, setTimeout, clearTimeout,
    Blob: class Blob { constructor(parts) { this.size = Buffer.byteLength(parts.join("")); } },
    document: { hidden: false },
    docsT: (key, fallback) => fallback || key
  }, options || {});
  context.window = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/docs/modules/02a_save_conflict.js"), context,
    { filename: "02a_save_conflict.js" });
  return context;
}

function testLoadedRevisionState() {
  const guard = loadConflictGuard();
  const article = {
    dataset: { docId: "doc-state", serverVersion: "9", serverBase: "1" },
    innerHTML: "<p>old</p>",
    __docsVirtualCtrl: { model: {} }
  };
  guard.DocsConflictGuard.adopt(article, { id: "doc-state", version: "" });
  const state = guard.DocsConflictGuard.state("doc-state");
  assert.equal(state.baseVersion, null, "an empty view version is unknown, not 0");
  assert.equal(article.dataset.serverVersion, undefined,
    "a view without a version must not inherit the previous document revision");
  assert.equal(article.dataset.serverBase, undefined);

  guard.DocsConflictGuard.adopt(article, { id: "doc-state", version: "4" });
  assert.equal(state.baseVersion, 4);
  assert.equal(article.dataset.serverVersion, "4");
  assert.equal(article.dataset.serverBase, "1");

  // Reconcile without a known base preflights the stored document and adopts
  // the real revision before the first patch is built.
  guard.DocsConflictGuard.adopt(article, { id: "doc-state", version: "" });
  let loads = 0;
  return guard.DocsConflictGuard.reconcile("doc-state", {}, "<p>edited</p>", () => {
    loads += 1;
    return Promise.resolve({ id: "doc-state", version: 5, content: "<p>base</p>" });
  }).then((prepared) => {
    assert.equal(loads, 1, "missing revision triggers one preflight load");
    assert.equal(prepared.expectedVersion, 5);
    assert.equal(prepared.body, "<p>edited</p>");
    assert.equal(prepared.merged, false);
  });
}

function testVirtualLoadedVersionBinding() {
  const virtual = loadVirtual();
  const M = virtual.DocsLarge.Virtual.Model;
  const Revision = virtual.DocsLarge.Virtual.Revision;
  const html = Array.from({ length: 60 }, (_, i) => "<p>p" + i + "</p>").join("");
  const model = M.build(html);
  const article = { __docsVirtualCtrl: { model: model } };
  assert.equal(Revision.bindLoadedVersion(article, ""), null);
  assert.equal(Revision.bindLoadedVersion(article, "5"), 5);
  assert.equal(model.savedVersion, 5);
  assert.equal(virtual.DocsLarge.Virtual.Editor.blockSaveState(article).savedVersion, 5);
}

function testTypingMarkerWrapperStaysCompact() {
  const body = "<p>p00000</p><p>p00001</p><p>p00002</p>";
  const settings = { size: "a4", orientation: "portrait", marginPx: 96 };
  let layoutCalls = 0;
  const requests = [];
  const marked = [];
  const article = {
    dataset: { docId: "doc-wrap", serverVersion: "7" },
    innerHTML: body,
    __docsVirtualCtrl: { model: {} }
  };
  const editor = {
    blockSave: () => {
      layoutCalls += 1;
      return {
        changed: true,
        payload: {
          id: "doc-wrap", expected_version: 7,
          block_patch: { ops: [{ index: 1, delete: 1, blocks: ["<p>mid</p>"] }], client_revision: 2 }
        },
        summary: { actor: "local" }
      };
    },
    markBlockSaved: (...args) => marked.push(args)
  };
  const context = loadSaveConflict({
    getActiveArticle: () => article,
    DocsLarge: { Virtual: { Editor: editor } },
    docsPageLayoutContent: (target, html) => DEFAULT_SETUP + html,
    readPageSettings: () => settings,
    DOCS_PAGE_DEFAULT: { size: "a4", orientation: "portrait", marginPx: 96 },
    docsWriteRequest: (url, init) => {
      requests.push(JSON.parse(init.body));
      return Promise.resolve({
        status: 200, ok: true,
        json: () => Promise.resolve({
          id: "doc-wrap", success: true, previous_version: "7", new_version: "8"
        })
      });
    }
  });

  return context.docsSendSave(
    "doc-wrap",
    { baseVersion: 7 },
    DEFAULT_SETUP + body,
    "/api/docs/autosave"
  ).then(() => {
    assert.equal(requests.length, 1);
    assert.equal("content" in requests[0], false,
      "the default page-setup wrapper must not downgrade a typing save");
    assert.equal(requests[0].block_patch.ops.length, 1);
    assert.equal(marked.length, 1);

    // A changed page layout must still send the wrapper so the setting sticks.
    settings.orientation = "landscape";
    const changedWrapper = DEFAULT_SETUP.replace("portrait", "landscape");
    return context.docsSendSave("doc-wrap", { baseVersion: 8 }, changedWrapper + body,
      "/api/docs/autosave");
  }).then(() => {
    assert.equal(requests.length, 2);
    assert.equal("block_patch" in requests[1], false,
      "a changed page layout keeps the whole-body save with its marker");
    assert.equal(requests[1].content, DEFAULT_SETUP.replace("portrait", "landscape") + body);
    assert.equal(layoutCalls, 1, "the changed layout never builds a stale block patch");
  });
}

function testCapturedVirtualBodySkipsPageWrapper() {
  const context = {
    console, Promise, JSON, Number, String, Object, Array, Math, isFinite,
    encodeURIComponent, setTimeout, clearTimeout,
    document: { hidden: false, getElementById: () => null, addEventListener: () => {},
      querySelectorAll: () => [] },
    Blob: class Blob { constructor(parts) { this.size = Buffer.byteLength(parts.join("")); } },
    getActiveArticle: () => null,
    docsWrites: new Map(),
    setSaveStatus: () => {},
    docsClearSaveReceipt: () => {},
    docsT: (key, fallback) => fallback || key,
    SAVE_DEBOUNCE_MS: 1,
    SAVE_ERR_COLOR: "#b00",
    SAVE_OK_COLOR: "#070",
    docsPageLayoutContent: (article, html) => DEFAULT_SETUP + html
  };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/docs/modules/02_save.js"), context,
    { filename: "02_save.js" });
  const virtualArticle = {
    isConnected: true, dataset: { docId: "doc-provider" }, innerHTML: "<p>edited</p>",
    __docsVirtualCtrl: { model: {} }
  };
  const plainArticle = {
    isConnected: true, dataset: { docId: "doc-provider" }, innerHTML: "<p>edited</p>"
  };
  assert.equal(context.docsArticleContent(virtualArticle, "doc-provider")(), "<p>edited</p>",
    "the virtual body is already the canonical block source");
  assert.equal(context.docsArticleContent(plainArticle, "doc-provider")(),
    DEFAULT_SETUP + "<p>edited</p>",
    "non-virtual documents still carry the page-setup marker");
  // The scheduling path uses the same provider for the first keystroke flush.
  context.docsArticleContent = context.docsArticleContent;
}

function testRealFirstEditOnFresh10kIsSingleOpPatch() {
  const virtual = loadVirtual();
  const M = virtual.DocsLarge.Virtual.Model;
  const C = virtual.DocsLarge.Virtual.Editor;
  const blocks = [];
  for (let i = 0; i < 10000; i += 1) blocks.push("<p>p" + String(i).padStart(5, "0") + "</p>");
  const model = M.build(blocks.join(""));
  const article = {
    dataset: { docId: "doc-first-10k", serverVersion: "1" },
    __docsVirtualCtrl: { model: model, syncMounted: () => false }
  };
  Object.defineProperty(article, "innerHTML", {
    configurable: true,
    get() { return M.serialize(model); }
  });
  const initial = C.blockSave(article, { id: "doc-first-10k", expectedVersion: 1 });
  assert.equal(initial.changed, false, "load establishes the block baseline before the edit");

  const replaced = M.replace(model, "p05000", {}, "mid", "one",
    { blockIndex: 5000, start: 0, end: 6 });
  assert.equal(replaced.count, 1);
  assert.equal(model.revision, 2, "the replace edit advances the model revision");
  assert.equal(model.blocks[5000].html, "<p>mid</p>");

  const requests = [];
  const marked = [];
  const context = loadSaveConflict({
    GBDocsBlockDeltaPlan: planner,
    getActiveArticle: () => article,
    DocsLarge: virtual.DocsLarge,
    docsWriteRequest: (url, init) => {
      requests.push({ url: url, body: JSON.parse(init.body) });
      return Promise.resolve({
        status: 200, ok: true,
        json: () => Promise.resolve({
          id: "doc-first-10k", success: true, previous_version: "1", new_version: "2"
        })
      });
    }
  });
  const originalMark = C.markBlockSaved;
  C.markBlockSaved = function (target, saved, expectedVersion, summary) {
    marked.push({ expectedVersion: expectedVersion, hasSummary: !!summary });
    return originalMark(target, saved, expectedVersion, summary);
  };

  const localBody = article.innerHTML;
  return context.docsSendSave(
    "doc-first-10k",
    { baseVersion: 1 },
    localBody,
    "/api/docs/autosave"
  ).then((result) => {
    assert.equal(requests.length, 1);
    const sent = requests[0].body;
    assert.equal("content" in sent, false, "first edit must not send the whole body");
    assert.deepEqual(Object.keys(sent).sort(), ["block_patch", "expected_version", "id"]);
    assert.equal(sent.expected_version, 1);
    assert.equal(sent.block_patch.ops.length, 1, "one paragraph edit is one op");
    assert.equal(sent.block_patch.ops[0].index, 5000);
    assert.equal(sent.block_patch.ops[0].delete, 1);
    assert.deepEqual(Array.from(sent.block_patch.ops[0].blocks), ["<p>mid</p>"]);
    assert.equal(sent.block_patch.client_revision, 2);
    assert.ok(Buffer.byteLength(JSON.stringify(sent), "utf8") < 300,
      "first patch stays around ~160 B");
    assert.equal(JSON.stringify(sent).includes("p00000"), false);
    assert.equal(JSON.stringify(sent).includes("p09999"), false);
    assert.equal(marked.length, 1);
    assert.equal(marked[0].expectedVersion, 1);
    assert.equal(marked[0].hasSummary, true);
    assert.equal(result.saved.new_version, "2");
    assert.equal(C.blockSaveState(article).savedVersion, 2);
    const after = C.blockSave(article, { id: "doc-first-10k", expectedVersion: 2 });
    assert.equal(after.changed, false, "the acknowledged edit is the new baseline");
  });
}

function testWholeBodyFallbackRebasesModelForNextPatch() {
  const virtual = loadVirtual();
  const M = virtual.DocsLarge.Virtual.Model;
  const C = virtual.DocsLarge.Virtual.Editor;
  const html = Array.from({ length: 200 }, (_, i) =>
    "<p>p" + String(i).padStart(5, "0") + "</p>").join("");
  const model = M.build(html);
  const article = {
    dataset: { docId: "doc-rebase", serverVersion: "1" },
    __docsVirtualCtrl: { model: model, syncMounted: () => false }
  };
  Object.defineProperty(article, "innerHTML", {
    configurable: true,
    get() { return M.serialize(model); }
  });
  C.blockSave(article, { id: "doc-rebase", expectedVersion: 1 });

  const editor = Object.assign({}, C, {
    blockSave: () => null // force the whole-body fallback for this save
  });
  const requests = [];
  const context = loadSaveConflict({
    GBDocsBlockDeltaPlan: planner,
    getActiveArticle: () => article,
    DocsLarge: { Virtual: { Editor: editor, applyRemote: virtual.DocsLarge.Virtual.applyRemote } },
    docsWriteRequest: (url, init) => {
      requests.push(JSON.parse(init.body));
      return Promise.resolve({
        status: 200, ok: true,
        json: () => Promise.resolve({
          id: "doc-rebase", success: true, previous_version: "1", new_version: "2"
        })
      });
    }
  });
  const localBody = model.blocks[10].html.replace("p00010", "edited10");
  model.blocks[10].html = localBody;
  M.reindex(model);
  M.bump(model, "edit");
  const current = article.innerHTML;

  return context.docsSendSave("doc-rebase", { baseVersion: 1 }, current,
    "/api/docs/autosave").then((result) => {
    assert.equal(requests.length, 1);
    assert.equal(requests[0].content, current);
    assert.equal(result.saved.new_version, "2");
    assert.equal(C.blockSaveState(article).savedVersion, 2);
    assert.equal(model.__saveBase.blocks[10].html, localBody,
      "the whole-body save rebases the virtual baseline");

    model.blocks[20].html = "<p>second</p>";
    M.reindex(model);
    M.bump(model, "edit");
    const next = C.blockSave(article, { id: "doc-rebase", expectedVersion: 2 });
    assert.equal(next.changed, true);
    assert.equal(next.ops.length, 1);
    assert.equal(next.ops[0].index, 20,
      "the next patch is built from the rebased baseline, not the load baseline");
  });
}

function testPageSetupWholeSaveRebasesMarkerBlock() {
  const virtual = loadVirtual();
  const M = virtual.DocsLarge.Virtual.Model;
  const C = virtual.DocsLarge.Virtual.Editor;
  const html = Array.from({ length: 200 }, (_, i) =>
    "<p>p" + String(i).padStart(5, "0") + "</p>").join("");
  const model = M.build(html);
  const article = {
    dataset: { docId: "doc-layout", serverVersion: "1" },
    __docsVirtualCtrl: { model: model, syncMounted: () => false }
  };
  Object.defineProperty(article, "innerHTML", {
    configurable: true,
    get() { return M.serialize(model); }
  });
  C.blockSave(article, { id: "doc-layout", expectedVersion: 1 });
  model.blocks[10].html = "<p>edited</p>";
  M.reindex(model);
  M.bump(model, "edit");
  const current = article.innerHTML;
  const landscape = DEFAULT_SETUP.replace("portrait", "landscape");
  const body = landscape + current;
  const requests = [];
  const context = loadSaveConflict({
    GBDocsBlockDeltaPlan: planner,
    getActiveArticle: () => article,
    DocsLarge: virtual.DocsLarge,
    docsPageLayoutContent: (target, source) => landscape + source,
    readPageSettings: () => ({ size: "a4", orientation: "landscape", marginPx: 96 }),
    DOCS_PAGE_DEFAULT: { size: "a4", orientation: "portrait", marginPx: 96 },
    docsWriteRequest: (url, init) => {
      requests.push(JSON.parse(init.body));
      return Promise.resolve({
        status: 200, ok: true,
        json: () => Promise.resolve({
          id: "doc-layout", success: true, previous_version: "1", new_version: "2"
        })
      });
    }
  });
  return context.docsSendSave("doc-layout", { baseVersion: 1 }, body,
    "/api/docs/autosave").then(() => {
    assert.equal(requests.length, 1);
    assert.equal(requests[0].content, body,
      "a changed page layout still persists as whole content");
    assert.equal(model.blocks.length, 201, "the saved marker block enters the model");
    assert.equal(model.blocks[0].html, landscape);
    assert.equal(model.savedVersion, 2);
    model.blocks[21].html = "<p>after layout</p>";
    M.reindex(model);
    M.bump(model, "edit");
    const next = C.blockSave(article, { id: "doc-layout", expectedVersion: 2 });
    assert.equal(next.changed, true);
    assert.equal(next.ops.length, 1);
    assert.equal(next.ops[0].index, 21,
      "the next patch index accounts for the stored page-setup block");
  });
}

Promise.resolve()
  .then(testLoadedRevisionState)
  .then(testVirtualLoadedVersionBinding)
  .then(testTypingMarkerWrapperStaysCompact)
  .then(testCapturedVirtualBodySkipsPageWrapper)
  .then(testRealFirstEditOnFresh10kIsSingleOpPatch)
  .then(testWholeBodyFallbackRebasesModelForNextPatch)
  .then(testPageSetupWholeSaveRebasesMarkerBlock)
  .then(() => {
    console.log("issue_4833_docs_first_edit_state_offline: OK");
  })
  .catch((error) => {
    console.error(error);
    process.exit(1);
  });
