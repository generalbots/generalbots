"use strict";
/* #3709 — live UAT gap 1: the caret must keep its model block/local offset
 * across a page-window remount, even when text above it is re-serialized. */
var h = require("../webtest-docs-large/00_harness");
var vh = require("./00_virtual_harness");
var test = h.test;
var assert = h.assert;
var equal = h.assertEqual;
var note = h.note;
var fixture = vh.fixture;
var syntheticDoc = vh.syntheticDoc;
var enableSelection = vh.enableSelection;
var openVirtual = vh.openVirtual;
var caretIn = vh.caretIn;
var caretPoint = vh.caretPoint;
var pageTop = vh.pageTop;

test("RUNTIME #3709: selection capture keeps block identity and local offset", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  opened.host.scrollTop = pageTop(200);
  opened.ctrl.render(pageTop(200));
  var block = 2202;
  var local = 12;
  caretIn(fx, opened.article, block, local);
  var saved = opened.ctrl.captureSelection();
  assert(saved, "the caret is captured");
  equal(saved.startBlock, block, "capture keeps the model block index");
  equal(saved.startLocal, local, "capture keeps the local offset");
  equal(saved.startGlobal, fx.V.Model.globalOffset(opened.ctrl.model, block, local),
    "the global offset is still recorded as a fallback");
});

test("RUNTIME #3709: a caret at a page break stays on its page across a remount", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  opened.host.scrollTop = pageTop(200);
  ctrl.render(pageTop(200));
  var block = 2209; // last paragraph before the page-200 break
  var local = ctrl.model.blocks[block].text.length;
  caretIn(fx, opened.article, block, local);
  var saved = ctrl.captureSelection();
  equal(saved.startBlock, block, "the pre-remount block is page 200's last paragraph");

  opened.host.scrollTop = 0;
  ctrl.render(0);
  opened.host.scrollTop = pageTop(200);
  ctrl.render(pageTop(200));
  assert(ctrl.restoreSelection(saved), "the selection restores after the remount");
  var after = caretPoint(fx, ctrl);
  equal(after.block, block, "the caret is still in the same model block");
  equal(after.local, local, "the caret is still at the same local offset");
});

test("RUNTIME #3709: a selection saved on an unmounted page is remounted and restored", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  opened.host.scrollTop = pageTop(200);
  ctrl.render(pageTop(200));
  caretIn(fx, opened.article, 2202, 12);
  var saved = ctrl.captureSelection();
  assert(ctrl.restoreSelection(saved), "restore succeeds while the block is mounted");

  opened.host.scrollTop = 0;
  ctrl.render(0);
  equal(opened.article.querySelector('[data-vblock="2202"]'), null,
    "the focused block left the DOM window");
  assert(ctrl.restoreSelection(saved), "restore remounts the window around the saved block");
  assert(opened.article.querySelector('[data-vblock="2202"]'), "the saved block is mounted again");
  var after = caretPoint(fx, ctrl);
  equal(after.block, 2202, "the caret returns to the saved block");
  equal(after.local, 12, "the caret returns to the saved local offset");
});

test("RUNTIME #3709: a caret keeps its block/local offset when text above shifts", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  opened.host.scrollTop = pageTop(200);
  ctrl.render(pageTop(200));
  caretIn(fx, opened.article, 2202, 12);
  var saved = ctrl.captureSelection();

  /* A collaborator edit (or a normalized remount) above the viewport changes the
   * canonical text length, so every textStart before the caret moves. */
  ctrl.model.blocks[10].html = "<p>" + ctrl.model.blocks[10].text +
    " extra words that shift the offset index</p>";
  ctrl.model.blocks[10].text = null;
  fx.V.Model.reindex(ctrl.model);
  var shifted = fx.V.Model.globalOffset(ctrl.model, 2202, 12);
  assert(shifted !== saved.startGlobal, "the global offset really moved");

  opened.host.scrollTop = 0;
  ctrl.render(0);
  opened.host.scrollTop = pageTop(200);
  ctrl.render(pageTop(200));
  assert(ctrl.restoreSelection(saved), "the selection restores after the shift");
  var after = caretPoint(fx, ctrl);
  equal(after.block, 2202, "the caret stays attached to its block");
  equal(after.local, 12, "the caret stays at the same local offset");
  equal(after.global, shifted, "the global offset follows the shifted index");
});

note("GAP #3709 live UAT: caret identity across a remount is covered here; a live browser pass on the 400-page DOCX is still required.");
