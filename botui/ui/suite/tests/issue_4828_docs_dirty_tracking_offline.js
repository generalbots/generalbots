#!/usr/bin/env node
"use strict";
/* #4828 — offline regressions for Docs virtual dirty tracking:
 *  1. opening/assigning derived TOC heading anchors must not schedule a save;
 *  2. transient review/TOC attributes never enter a serialized block;
 *  3. mounted-window sync preserves block saveId/anchorId, so one paragraph
 *     edit sends one tiny op (not a 65-block delete prefix);
 *  4. acknowledged no-op stays changed:false bytes:0, the next edit patches
 *     only its block, and a reloaded model has a clean no-op baseline.
 * Run: node botui/ui/suite/tests/issue_4828_docs_dirty_tracking_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const DOCS = path.join(ROOT, "botui/ui/suite/docs");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function loadVirtual() {
  const context = { console, setTimeout, clearTimeout, Math };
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

function testHeadingIdsDoNotAutosaveOnOpen() {
  let saves = 0;
  const context = {
    console,
    setTimeout,
    clearTimeout,
    document: {
      readyState: "loading",
      addEventListener() {},
      querySelector() { return null; },
      getElementById() { return null; },
      body: {},
      documentElement: {}
    },
    scheduleSave() { saves += 1; }
  };
  context.window = context;
  vm.createContext(context);
  const file = path.join(DOCS, "modules", "14_toc_anchors.js");
  vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
  const heading = {
    attrs: {},
    textContent: "Intro",
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    setAttribute(name, value) { this.attrs[name] = String(value); }
  };
  const article = {
    dataset: { docId: "doc-open" },
    innerHTML: "<h1>Intro</h1>",
    querySelectorAll(selector) {
      return selector.indexOf("h1") >= 0 ? [heading] : [];
    }
  };
  const list = context.window.docsAssignHeadingIds(article);
  assert.equal(list.length, 1);
  assert.equal(heading.attrs.id, "sec-intro");
  assert.equal(heading.attrs["data-gb-toc-anchor"], "sec-intro");
  assert.equal(saves, 0, "assigning derived TOC anchors on open must not schedule autosave");
}

function testTransientAttributesAreStripped() {
  const virtual = loadVirtual();
  const D = virtual.DocsLarge.Virtual.Editor.Dom;
  const node = {
    nodeType: 1,
    tagName: "P",
    __virtualSource: "<p>old</p>",
    __virtualDirty: true,
    getAttribute() { return null; },
    outerHTML: '<p data-vblock="2" data-vid="vb-2" data-vpage="0" ' +
      'data-review-anchor="va-3-abc" data-gb-toc-anchor="sec-intro">edited</p>'
  };
  assert.equal(D.htmlForNode(node, true), "<p>edited</p>",
    "review/TOC/virtual bookkeeping attributes must not enter the model/save HTML");
}

function makeArticle(model, docId, expectedVersion) {
  const article = {
    dataset: { docId, serverVersion: String(expectedVersion) },
    __docsVirtualCtrl: { model, syncMounted: () => false }
  };
  Object.defineProperty(article, "innerHTML", {
    configurable: true,
    get() { return virtualDocs.Model.serialize(model); }
  });
  return article;
}

let virtualDocs = null;

function testWindowSyncKeepsIdentityAndSendsSingleBlockPatch() {
  virtualDocs = loadVirtual();
  const M = virtualDocs.DocsLarge.Virtual.Model;
  const C = virtualDocs.DocsLarge.Virtual.Editor;
  const D = C.Dom;
  const blocks = [];
  for (let i = 0; i < 2000; i += 1) {
    blocks.push("<p>p" + String(i).padStart(5, "0") +
      " filler text that stays untouched in the saved document.</p>");
  }
  const model = M.build(blocks.join(""));
  const article = makeArticle(model, "doc-dirty", 7);
  const initial = C.blockSave(article, { id: "doc-dirty", expectedVersion: 7 });
  assert.equal(initial.changed, false);
  assert.equal(initial.bytes, 0);

  function syncWindow(start, end, dirtyIndex, rawHtml) {
    const entries = [];
    const htmls = [];
    for (let i = start; i < end; i += 1) {
      const node = {
        attrs: {},
        setAttribute(name, value) { this.attrs[name] = String(value); },
        __virtualSource: model.blocks[i].html,
        __virtualSaveId: model.blocks[i].saveId,
        __virtualAnchorId: model.blocks[i].anchorId,
        __virtualDirty: i === dirtyIndex,
        outerHTML: i === dirtyIndex ? rawHtml : model.blocks[i].html
      };
      entries.push({ node });
      htmls.push(D.htmlForNode(node));
    }
    D.replaceMounted(model, start, end - start, entries, htmls);
    for (let i = start; i < end; i += 1) {
      entries[i - start].node.__virtualSource = model.blocks[i].html;
      entries[i - start].node.__virtualSaveId = model.blocks[i].saveId;
    }
  }

  assert.equal(model.blocks[10].saveId != null, true);
  assert.equal(model.blocks[20].saveId != null, true);
  const saveId10 = model.blocks[10].saveId;
  const saveId11 = model.blocks[11].saveId;
  const saveId20 = model.blocks[20].saveId;

  syncWindow(0, 65, 10,
    '<p data-vblock="10" data-review-anchor="va-11-abc">p00010 EDITED_ONE</p>');
  assert.equal(model.blocks[10].saveId, saveId10, "edited block keeps its save identity");
  assert.equal(model.blocks[11].saveId, saveId11, "untouched neighbour keeps its identity");
  assert.equal(new Set(model.blocks.slice(0, 65).map((b) => b.saveId)).size, 65,
    "window sync must not duplicate or lose block identities");
  M.bump(model, "edit");

  const first = C.blockSave(article, { id: "doc-dirty", expectedVersion: 7 });
  assert.equal(first.changed, true);
  assert.equal(first.ops.length, 1, "one paragraph edit is one op");
  assert.equal(first.ops[0].index, 10);
  assert.equal(first.ops[0].delete, 1);
  assert.deepEqual(Array.from(first.ops[0].blocks), ["<p>p00010 EDITED_ONE</p>"]);
  assert.ok(first.bytes < 500, "first edit payload stays tiny: " + first.bytes);
  assert.equal(JSON.stringify(first.payload).includes("p00000"), false);

  assert.equal(C.markBlockSaved(article, { new_version: "8" }, 7, first), true);
  const noop = C.blockSave(article, { id: "doc-dirty", expectedVersion: 8 });
  assert.equal(noop.changed, false, "acknowledged save is a true no-op");
  assert.equal(noop.bytes, 0);
  assert.equal(noop.payload, null);

  syncWindow(0, 65, 20,
    '<p data-vblock="20">p00020 EDITED_TWO</p>');
  assert.equal(model.blocks[20].saveId, saveId20, "next edit keeps its identity");
  M.bump(model, "edit");
  const second = C.blockSave(article, { id: "doc-dirty", expectedVersion: 8 });
  assert.equal(second.changed, true);
  assert.equal(second.ops.length, 1, "next edit patches only the edited block");
  assert.equal(second.ops[0].index, 20);
  assert.equal(second.ops[0].delete, 1, "no 65/73-block delete prefix");
  assert.deepEqual(Array.from(second.ops[0].blocks), ["<p>p00020 EDITED_TWO</p>"]);
  assert.ok(second.bytes < 500, "next edit payload stays tiny: " + second.bytes);
  assert.equal(JSON.stringify(second.payload).includes("p00000"), false);

  assert.equal(C.markBlockSaved(article, { new_version: "9" }, 8, second), true);
  const noopAfterSecond = C.blockSave(article, { id: "doc-dirty", expectedVersion: 9 });
  assert.equal(noopAfterSecond.changed, false);
  assert.equal(noopAfterSecond.bytes, 0);

  const reloadedHtml = M.serialize(model);
  const reloadedModel = M.build(reloadedHtml);
  const reloadedArticle = makeArticle(reloadedModel, "doc-dirty", 9);
  const reloadNoop = C.blockSave(reloadedArticle, { id: "doc-dirty", expectedVersion: 9 });
  assert.equal(reloadNoop.changed, false, "after reload the saved body is a clean no-op");
  assert.equal(reloadNoop.bytes, 0);
  assert.equal(reloadNoop.payload, null);
}

testHeadingIdsDoNotAutosaveOnOpen();
testTransientAttributesAreStripped();
testWindowSyncKeepsIdentityAndSendsSingleBlockPatch();
console.log("issue_4828_docs_dirty_tracking_offline: OK");
