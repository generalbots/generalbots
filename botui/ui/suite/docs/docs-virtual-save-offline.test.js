"use strict";
/* Offline checks for #4833: a one-paragraph edit in a virtualized Docs body
 * produces a block-aligned save payload instead of sending the whole body. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const modules = path.join(__dirname, "modules");

function loadVirtual() {
  const context = { console };
  context.window = context;
  vm.createContext(context);
  [
    "94_virtual_model.js",
    "95_virtual_dom.js",
    "96_virtual_integration.js",
    "94d_virtual_revision.js"
  ].forEach((name) => {
    const file = path.join(modules, name);
    vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
  });
  return context.DocsLarge.Virtual;
}

function bigDocument(pages, paragraphs) {
  const out = [];
  for (let page = 1; page <= pages; page += 1) {
    out.push("<h1>Page " + page + "</h1>");
    for (let p = 1; p <= paragraphs; p += 1) {
      out.push("<p>page " + page + " paragraph " + p +
        " report text that stays on the server untouched and preserves exact markup.</p>");
    }
  }
  return out.join("");
}

function testOneBlockEditIsSmall() {
  const virtual = loadVirtual();
  const M = virtual.Model;
  const C = virtual.Editor;
  assert.equal(typeof M.savePatch, "function");
  assert.equal(typeof C.blockSave, "function");

  const html = bigDocument(400, 9);
  const model = M.build(html);
  assert.ok(model.blocks.length > 3000, "the fixture is a real virtualized body");
  const article = {
    dataset: { docId: "doc-big", serverVersion: "7" },
    __docsVirtualCtrl: { model: model, syncMounted: function () { return false; } }
  };
  const baselineHtml = M.blockSnapshot(model).map((block) => block.html);
  const initial = C.blockSave(article, { id: "doc-big", title: "Big", expectedVersion: 7 });
  assert.equal(initial.changed, false, "an untouched model has nothing to send");
  assert.equal(initial.payload, null);
  assert.equal(initial.bytes, 0);

  const index = 1501;
  const block = model.blocks[index];
  block.html = block.html.replace("</p>", " EDITED</p>");
  block.text = M.flatText(block.html);
  M.reindex(model);
  M.bump(model, "edit");

  const result = C.blockSave(article, { id: "doc-big", title: "Big", expectedVersion: 7 });
  assert.equal(result.changed, true);
  assert.equal(result.ops.length, 1, "one paragraph produces one splice");
  assert.equal(result.ops[0].index, index);
  assert.equal(result.ops[0].delete, 1);
  assert.match(result.ops[0].blocks[0], /EDITED/);
  assert.equal(result.payload.id, "doc-big");
  assert.equal(result.payload.title, "Big");
  assert.equal(result.payload.expected_version, 7);
  assert.equal(
    JSON.stringify(result.payload.block_patch.ops),
    JSON.stringify(Array.from(result.ops))
  );
  assert.equal(result.payload.block_patch.client_revision, model.revision);
  assert.equal("content" in result.payload, false, "the whole body is not in the payload");
  assert.ok(result.fullBytes > 200000, "the full body is large: " + result.fullBytes);
  assert.ok(result.bytes < 1000, "the delta payload is tiny: " + result.bytes);
  assert.ok(result.bytes < result.fullBytes / 100, "delta is <1% of the body");
  assert.ok(result.savedBytes > result.fullBytes - 1000);
  assert.equal(JSON.stringify(result.payload).includes("Page 399"), false);

  const current = M.blockSnapshot(model).map((item) => item.html);
  const rebuilt = M.applyBlockOps(baselineHtml, result.ops);
  assert.deepEqual(rebuilt, current, "base + ops equals the edited model");

  assert.equal(C.markBlockSaved(article, { new_version: "8" }, 7), true);
  const state = C.blockSaveState(article);
  assert.equal(state.savedVersion, 8);
  assert.equal(state.revision, model.revision);
  const afterAck = C.blockSave(article, { id: "doc-big", expectedVersion: 8 });
  assert.equal(afterAck.changed, false, "the saved edit is the new baseline");
}

function testInsertDeleteAndRemoteBaseline() {
  const virtual = loadVirtual();
  const M = virtual.Model;
  const C = virtual.Editor;
  const html = bigDocument(50, 6);
  const model = M.build(html);
  const article = {
    dataset: { docId: "doc-2", serverVersion: "3" },
    __docsVirtualCtrl: { model: model, syncMounted: function () { return false; } }
  };
  C.blockSave(article, { id: "doc-2", expectedVersion: 3 });

  const inserted = M.build("<p>Inserted paragraph</p>").blocks[0];
  model.blocks.splice(120, 0, inserted);
  M.reindex(model);
  M.bump(model, "insert");
  const insertSave = C.blockSave(article, { id: "doc-2", expectedVersion: 3 });
  assert.equal(insertSave.changed, true);
  assert.equal(insertSave.ops.length, 1, "an inserted block is one insertion op");
  assert.equal(insertSave.ops[0].index, 120);
  assert.equal(insertSave.ops[0].delete, 0);
  assert.deepEqual(Array.from(insertSave.ops[0].blocks), ["<p>Inserted paragraph</p>"]);
  assert.ok(insertSave.bytes < 500);
  C.markBlockSaved(article, null, 3);
  assert.equal(C.blockSaveState(article).savedVersion, 4);

  model.blocks.splice(125, 1);
  M.reindex(model);
  M.bump(model, "delete");
  const deleteSave = C.blockSave(article, { id: "doc-2", expectedVersion: 4 });
  assert.equal(deleteSave.changed, true);
  assert.equal(deleteSave.ops.length, 1);
  assert.equal(deleteSave.ops[0].index, 125);
  assert.equal(deleteSave.ops[0].delete, 1);
  assert.equal(deleteSave.ops[0].blocks.length, 0);
  C.markBlockSaved(article, { new_version: "5" }, 4);

  const remoteHtml = M.serialize(model).replace("Page 20", "Page 20 REMOTE");
  const summary = virtual.applyRemote(article, remoteHtml, 9);
  assert.equal(summary.applied, true);
  assert.equal(model.revision, 9);
  const afterRemote = C.blockSave(article, { id: "doc-2", expectedVersion: 9 });
  assert.equal(afterRemote.changed, false, "a remote revision becomes the new baseline");
  assert.equal(C.blockSaveState(article).savedVersion, 9);
}

function testMissingVersionFallsBack() {
  const virtual = loadVirtual();
  const M = virtual.Model;
  const C = virtual.Editor;
  const model = M.build(bigDocument(40, 6));
  const article = {
    dataset: { docId: "doc-3", serverVersion: "1" },
    __docsVirtualCtrl: { model: model, syncMounted: function () { return false; } }
  };
  C.blockSave(article, { id: "doc-3", expectedVersion: 1 });
  model.blocks[5].html = "<p>changed paragraph</p>";
  M.reindex(model);
  assert.equal(
    C.blockSave(article, { id: "doc-3" }),
    null,
    "a block patch always requires the base version"
  );
  assert.equal(
    M.savePatch(model, { id: "doc-3", expectedVersion: 1.5 }),
    null,
    "a fractional version is not a base revision"
  );
}

testOneBlockEditIsSmall();
testInsertDeleteAndRemoteBaseline();
testMissingVersionFallsBack();
console.log("docs-virtual-save-offline: OK");
