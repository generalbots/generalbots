"use strict";
/* #3709 — comment anchors are block ids + local offsets over the canonical
 * model. They survive scrolling (the block unmounts), a remote update and an
 * edit before the anchor, and reveal remounts the right page. */
var h = require("./00_harness");
var test = h.test;
var assert = h.assert;
var equal = h.equal;
var fixture = h.fixture;
var syntheticDoc = h.syntheticDoc;
var openVirtual = h.openVirtual;
var mounted = h.mounted;

test("RUNTIME #3709: every model block gets a stable, unique anchor id", function () {
  var fx = fixture();
  var model = fx.V.Model.build(syntheticDoc(400));
  equal(fx.V.Model.ensureAnchors(model), 4399, "all blocks are anchored");
  var ids = model.blocks.map(function (block) { return block.anchorId; });
  var seen = {};
  ids.forEach(function (id) {
    assert(id && !seen[id], "anchor ids are present and unique: " + id);
    seen[id] = true;
  });
  var first = model.blocks[100].anchorId;
  fx.V.Anchors.ensure(model);
  equal(model.blocks[100].anchorId, first, "ensuring twice never renames a block");
});

test("RUNTIME #3709: mounted blocks carry the model anchor id", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  opened.host.scrollTop = 300 * 1123;
  opened.ctrl.render(300 * 1123);
  var nodes = mounted(opened.article);
  assert(nodes.length > 3, "a page window is mounted");
  nodes.forEach(function (node) {
    var index = Number(node.getAttribute("data-vblock"));
    equal(node.getAttribute("data-review-anchor"),
      opened.ctrl.model.blocks[index].anchorId,
      "the DOM depends on the same id the model keeps");
  });
});

test("RUNTIME #3709: a selection captures the block id and its local offset", function () {
  var fx = fixture();
  var selection = h.enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  opened.host.scrollTop = 200 * 1123;
  opened.ctrl.render(200 * 1123);
  var block = mounted(opened.article)[2];
  var index = Number(block.getAttribute("data-vblock"));
  var textNode = h.flattenText(block)[0];
  var range = fx.doc.createRange();
  range.setStart(textNode, 5);
  range.setEnd(textNode, 12);
  selection.addRange(range);
  var anchor = fx.V.Anchors.capture(opened.article);
  assert(anchor, "the selection becomes an anchor");
  equal(anchor.anchorId, opened.ctrl.model.blocks[index].anchorId,
    "the anchor is the model block id");
  equal(anchor.offset, 5, "the offset is inside that block");
  equal(anchor.quote, textNode.textContent.slice(5, 12), "the quote travels with the anchor");
  equal(anchor.quote.length, 7, "the quote is the selected text");
});

test("RUNTIME #3709: an anchor resolves while its page is unmounted", function () {
  var fx = fixture();
  var selection = h.enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var top = 200 * 1123;
  opened.host.scrollTop = top;
  ctrl.render(top);
  var block = mounted(opened.article)[3];
  var index = Number(block.getAttribute("data-vblock"));
  var textNode = h.flattenText(block)[0];
  var range = fx.doc.createRange();
  range.setStart(textNode, 4);
  range.setEnd(textNode, 13);
  selection.addRange(range);
  var anchor = fx.V.Anchors.capture(opened.article);
  var expectedGlobal = fx.V.Model.globalOffset(ctrl.model, index, 4);
  opened.host.scrollTop = 0;
  ctrl.render(0);
  assert(!mounted(opened.article).some(function (node) {
    return Number(node.getAttribute("data-vblock")) === index;
  }), "the anchored block is no longer mounted");
  var found = fx.V.Anchors.span(opened.article, anchor);
  assert(found, "the anchor resolves from the model");
  equal(found.blockIndex, index, "it resolves to the same block");
  equal(found.offset, 4, "the local offset is preserved");
  equal(found.startGlobal, expectedGlobal, "the document offset is recomputed from the model");
  equal(found.page, ctrl.model.blocks[index].page, "the page comes from the index");
});

test("RUNTIME #3709: reveal mounts the page and selects the anchored quote", function () {
  var fx = fixture();
  var selection = h.enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var top = 200 * 1123;
  opened.host.scrollTop = top;
  ctrl.render(top);
  var block = mounted(opened.article)[3];
  var index = Number(block.getAttribute("data-vblock"));
  var textNode = h.flattenText(block)[0];
  var range = fx.doc.createRange();
  range.setStart(textNode, 4);
  range.setEnd(textNode, 13);
  selection.addRange(range);
  var anchor = fx.V.Anchors.capture(opened.article);
  opened.host.scrollTop = 0;
  ctrl.render(0);
  var found = fx.V.Anchors.reveal(opened.article, anchor);
  assert(found, "reveal resolves the anchor");
  assert(mounted(opened.article).some(function (node) {
    return Number(node.getAttribute("data-vblock")) === index;
  }), "reveal mounts the block's page");
  assert(opened.host.scrollTop >= ctrl.model.blocks[index].startY,
    "the host scrolls to the anchored page");
  equal(selection.getRangeAt(0).toString(), anchor.quote,
    "the anchored quote is selected again");
});

test("RUNTIME #3709: an edit before the anchor shifts it via the quote", function () {
  var fx = fixture();
  var selection = h.enableSelection(fx);
  var html = syntheticDoc(400);
  var opened = openVirtual(fx, html);
  var ctrl = opened.ctrl;
  var top = 200 * 1123;
  opened.host.scrollTop = top;
  ctrl.render(top);
  var block = mounted(opened.article)[3];
  var textNode = h.flattenText(block)[0];
  var range = fx.doc.createRange();
  range.setStart(textNode, 8);
  range.setEnd(textNode, 15);
  selection.addRange(range);
  var anchor = fx.V.Anchors.capture(opened.article);
  var expected = textNode.textContent.slice(8, 15);
  var sourceText = ctrl.model.blocks[Number(block.getAttribute("data-vblock"))].text;
  var edited = html.replace(sourceText, "NEW " + sourceText);
  fx.V.applyRemote(opened.article, edited, 5);
  var found = fx.V.Anchors.span(opened.article, anchor);
  assert(found, "the anchor still resolves after the edit");
  equal(found.text, expected, "the quote is still the anchored text");
  equal(found.offset, anchor.offset + 4, "the offset moved with the inserted text");
  equal(found.anchorId, anchor.anchorId, "the block id is preserved by the diff");
});

test("RUNTIME #3709: a remote head edit keeps the tail anchors resolvable", function () {
  var fx = fixture();
  var html = syntheticDoc(400);
  var opened = openVirtual(fx, html);
  var ctrl = opened.ctrl;
  var target = ctrl.model.blocks[4000];
  var anchor = {
    anchorId: target.anchorId,
    offset: 3,
    endOffset: 10,
    quote: target.text.slice(3, 10),
    blockIndex: 4000
  };
  fx.V.Anchors.ensure(ctrl.model);
  anchor.anchorId = target.anchorId;
  var before = fx.V.Anchors.span(opened.article, anchor);
  var edited = html.replace("<h1>Page 1 heading</h1>", "<h1>Page 1 RENAMED</h1>");
  fx.V.applyRemote(opened.article, edited, 6);
  var after = fx.V.Anchors.span(opened.article, anchor);
  assert(after, "the tail anchor resolves after a head edit");
  equal(after.anchorId, before.anchorId, "the block identity survived the head edit");
  equal(after.startGlobal, before.startGlobal, "the tail text did not move");
  equal(after.text, anchor.quote, "the quote is intact");
});

test("STATIC #3709: the review and comment chip paths use the virtual anchors", function () {
  var review = h.h.readFile("docs/modules/52_review_comments.js");
  assert(review.indexOf("dataset.reviewAnchor") >= 0,
    "review threads anchor by the block id the model syncs onto the DOM");
  var anchors = h.h.readFile("docs/modules/97_virtual_anchors.js");
  assert(anchors.indexOf("data-review-anchor") >= 0,
    "the anchors module writes the model id onto every mounted block");
  var chip = h.h.readFile("docs/modules/08_comments.js");
  assert(chip.indexOf("anchors.capture") >= 0, "the comment chip captures the model anchor");
  assert(chip.indexOf("anchorId") >= 0, "the comment resource is keyed by the block id");
  var html = h.h.readFile("docs/docs.html");
  assert(html.indexOf("/suite/docs/modules/97_virtual_anchors.js") >= 0,
    "the anchors module is loaded by the real Docs page");
});
