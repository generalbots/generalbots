"use strict";
/* #3709 — the canonical model is revisioned and a whole-body update is applied
 * as a block diff, so unchanged pages keep block identity, anchors and measured
 * heights and the caret/scroll anchor survive a remote update. */
var h = require("./00_harness");
var test = h.test;
var assert = h.assert;
var equal = h.equal;
var fixture = h.fixture;
var syntheticDoc = h.syntheticDoc;
var openVirtual = h.openVirtual;
var mounted = h.mounted;

test("RUNTIME #3709: a built model carries revision 1 on the model and every block", function () {
  var fx = fixture();
  var model = fx.V.Model.build(syntheticDoc(3));
  equal(model.revision, 1, "a freshly built model starts at revision 1");
  assert(model.blocks.every(function (block) { return block.rev === 1; }),
    "every indexed block records the revision it was built at");
});

test("RUNTIME #3709: an unchanged snapshot reuses every block object", function () {
  var fx = fixture();
  var html = syntheticDoc(400);
  var model = fx.V.Model.build(html);
  var first = model.blocks[0];
  var last = model.blocks[model.blocks.length - 1];
  model.blocks[5].measuredHeight = 40;
  var summary = fx.V.Model.applySnapshot(model, html, 2);
  equal(summary.reused, model.blocks.length, "all 4399 blocks are reused by reference");
  equal(summary.changed.length, 0, "nothing is re-parsed");
  assert(model.blocks[0] === first, "the first block object is identical");
  assert(model.blocks[model.blocks.length - 1] === last, "the last block object is identical");
  equal(model.blocks[5].measuredHeight, 40, "measured height survives the diff");
  equal(model.revision, 2, "the applied revision is recorded");
});

test("RUNTIME #3709: a remote edit re-parses only the changed page", function () {
  var fx = fixture();
  var html = syntheticDoc(400);
  var model = fx.V.Model.build(html);
  var head = model.blocks[0];
  var tail = model.blocks[model.blocks.length - 1];
  var edited = html.replace("page 300 paragraph 5 report",
    "page 300 paragraph 5 REMOTE report");
  var summary = fx.V.Model.applySnapshot(model, edited, 7);
  equal(summary.revision, 7, "the caller's revision wins");
  equal(summary.changed.length, 1, "one paragraph was rewritten");
  assert(summary.changed[0] > 3260 && summary.changed[0] < 3400,
    "the changed block is on page 300, not at the head");
  assert(model.blocks[0] === head, "page 1 keeps its block object");
  assert(model.blocks[model.blocks.length - 1] === tail, "page 400 keeps its block object");
  equal(model.blocks[summary.changed[0]].text.indexOf("REMOTE") > 0, true,
    "the model carries the remote text");
  assert(model.blocks.every(function (block) { return block.rev === 7; }),
    "every block is stamped with the new revision");
});

test("RUNTIME #3709: typing, undo and redo bump the live model revision", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var start = ctrl.revision;
  equal(start, 1, "the attached controller mirrors model revision 1");
  var node = mounted(opened.article)[2];
  var index = Number(node.getAttribute("data-vblock"));
  ctrl.beginInput("insertText", node);
  node.textContent = (node.textContent || "") + " typed";
  ctrl.commitInput();
  equal(ctrl.model.revision, start + 1, "a committed keystroke bumps the revision");
  equal(ctrl.revision, start + 1, "the controller revision follows the model");
  assert(ctrl.undo(), "undo applies");
  equal(ctrl.model.revision, start + 2, "undo is its own revision");
  assert(ctrl.redo(), "redo applies");
  equal(ctrl.model.revision, start + 3, "redo is its own revision");
  assert(ctrl.model.blocks[index].text.indexOf("typed") >= 0, "redo restored the typed text");
});

test("RUNTIME #3709: a stale remote revision is a no-op", function () {
  var fx = fixture();
  var html = syntheticDoc(20);
  var opened = openVirtual(fx, html);
  var ctrl = opened.ctrl;
  var before = ctrl.model.blocks.slice();
  var summary = fx.V.applyRemote(opened.article, html, ctrl.revision);
  equal(summary.applied, false, "same revision and same body is not applied");
  assert(ctrl.model.blocks[0] === before[0], "no block was touched");
});

test("RUNTIME #3709: a remote edit far away keeps the anchor and the caret", function () {
  var fx = fixture();
  var selection = h.enableSelection(fx);
  var html = syntheticDoc(400);
  var opened = openVirtual(fx, html);
  var ctrl = opened.ctrl;
  var top = 200 * 1123;
  opened.host.scrollTop = top;
  ctrl.render(top);
  var nodes = mounted(opened.article);
  var block = nodes[2];
  var index = Number(block.getAttribute("data-vblock"));
  var textNode = h.flattenText(block)[0];
  var range = fx.doc.createRange();
  range.setStart(textNode, 5);
  range.setEnd(textNode, 9);
  selection.addRange(range);
  var caret = textNode.textContent.slice(5, 9);
  var saved = ctrl.captureSelection();
  ctrl.pendingSelection = saved;
  var anchorBlock = ctrl.model.blocks[index];
  var anchorY = anchorBlock.startY;
  var edited = html.replace("page 350 paragraph 4 report",
    "page 350 paragraph 4 REMOTE report");
  var summary = fx.V.applyRemote(opened.article, edited, 9);
  equal(summary.applied, true, "the remote body is applied");
  equal(ctrl.model.revision, 9, "the model moved to the remote revision");
  var kept = ctrl.model.blocks[fx.V.Model.indexOfId(ctrl.model, anchorBlock.id, index)];
  assert(kept, "the anchor paragraph still resolves by block id");
  assert(Math.abs(opened.host.scrollTop - (kept.startY + (top - anchorY))) <= 1,
    "the reader stays on the same paragraph offset");
  assert(ctrl.restoreSelection(saved),
    "the caret saved before the remote update restores");
  equal(selection.getRangeAt(0).toString(), caret,
    "the caret covers the same characters after the update");
  assert(opened.article.innerHTML.indexOf("REMOTE") >= 0,
    "the saved body carries the remote text");
});

test("RUNTIME #3709: innerHTML assignment goes through the revision diff", function () {
  var fx = fixture();
  var html = syntheticDoc(400);
  var opened = openVirtual(fx, html);
  var ctrl = opened.ctrl;
  var head = ctrl.model.blocks[0];
  var count = ctrl.model.blocks.length;
  ctrl.model.blocks[4].measuredHeight = 55;
  var revision = ctrl.model.revision;
  var edited = html.replace("page 250 paragraph 2 report",
    "page 250 paragraph 2 REMOTE report");
  opened.article.innerHTML = edited;
  assert(ctrl.model.blocks[0] === head, "a whole-body assignment reuses unchanged pages");
  equal(ctrl.model.blocks[4].measuredHeight, 55, "measured heights survive the assignment");
  assert(ctrl.model.revision > revision, "the assignment bumps the revision");
  assert(opened.article.innerHTML.indexOf("REMOTE") >= 0, "the model carries the new body");
  equal(ctrl.model.blocks.length, count, "block count stays indexed");
});

test("STATIC #3709: the real Docs page loads the revision module after the controller", function () {
  var html = h.h.readFile("docs/docs.html");
  var integration = html.indexOf('/suite/docs/modules/96_virtual_integration.js');
  var revision = html.indexOf('/suite/docs/modules/94d_virtual_revision.js');
  assert(integration >= 0 && revision > integration,
    "94d loads after the controller it decorates");
  var source = h.h.readFile("docs/modules/94d_virtual_revision.js");
  assert(source.indexOf("applySnapshot") >= 0, "the diff is exported");
  assert(source.indexOf("applyRemote") >= 0, "the remote feed is exported");
  assert(source.indexOf('Object.defineProperty(ctrl.article, "innerHTML"') >= 0,
    "whole-body assignments route through the diff");
});
