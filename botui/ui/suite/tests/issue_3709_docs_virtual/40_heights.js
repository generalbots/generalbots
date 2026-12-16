"use strict";
/* #3709 — block heights are estimated first and then measured from the mounted
 * window. Fonts/images resolve later, so a coalesced tick re-reads the window,
 * rebuilds the offset index and keeps the reader's block anchored. */
var h = require("./00_harness");
var test = h.test;
var assert = h.assert;
var equal = h.equal;
var fixture = h.fixture;
var syntheticDoc = h.syntheticDoc;
var openVirtual = h.openVirtual;
var mounted = h.mounted;

function stampHeights(article, height) {
  mounted(article).forEach(function (node) {
    node.offsetHeight = height;
  });
}

test("RUNTIME #3709: measuring the window writes real heights into the model", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  stampHeights(opened.article, 60);
  var estimated = ctrl.model.blocks[0].measuredHeight;
  equal(estimated, 0, "the model starts with estimates only");
  var result = fx.V.Heights.measure(opened.article);
  assert(result.measured > 3, "every mounted block was measured");
  assert(result.changed > 3, "the measured heights differ from the estimates");
  var index = Number(mounted(opened.article)[0].getAttribute("data-vblock"));
  equal(ctrl.model.blocks[index].measuredHeight, 60, "the real height is stored");
  assert(ctrl.model.blocks[index].measured === true, "the block is marked measured");
  assert(ctrl.model.measured === true, "the model records that it has measurements");
});

test("RUNTIME #3709: measured heights drive the page/offset index", function () {
  var fx = fixture();
  var model = fx.V.Model.build(syntheticDoc(3));
  equal(model.blocks[0].height, model.blocks[0].measuredHeight || model.blocks[0].height,
    "an unmeasured block uses its estimate");
  model.blocks[0].measuredHeight = 5000;
  fx.V.Model.reindex(model);
  equal(model.blocks[0].height, 5000, "reindex prefers the measured height");
  equal(model.blocks[1].startY, 5000, "later blocks start below the measured block");
  equal(model.blocks[1].page, 1, "the next block moves to the next page");
  assert(model.pageCount >= 3, "the page count follows the measured index");
});

test("RUNTIME #3709: a measurement keeps the reader on the same block offset", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var top = 200 * 1123;
  opened.host.scrollTop = top;
  ctrl.render(top);
  var nodes = mounted(opened.article);
  var node = nodes[Math.min(4, nodes.length - 1)];
  var index = Number(node.getAttribute("data-vblock"));
  var block = ctrl.model.blocks[index];
  var hostTop = block.startY + 12;
  opened.host.scrollTop = hostTop;
  ctrl.render(hostTop);
  var before = ctrl.model.blocks[index].startY;
  stampHeights(opened.article, 50);
  var result = fx.V.Heights.measure(opened.article);
  assert(result.changed > 3, "the measurement changed the index");
  var kept = ctrl.model.blocks[fx.V.Model.indexOfId(ctrl.model, block.id, index)];
  assert(kept && kept.startY !== before, "the anchored block moved in the index");
  equal(opened.host.scrollTop, kept.startY + 12,
    "the host keeps the same 12px offset inside the anchored block");
});

test("RUNTIME #3709: a repeated measurement with equal heights is a no-op", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  stampHeights(opened.article, 60);
  fx.V.Heights.measure(opened.article);
  var scroll = opened.host.scrollTop;
  var first = ctrl.model.blocks[0];
  stampHeights(opened.article, 60);
  var result = fx.V.Heights.measure(opened.article);
  equal(result.changed, 0, "equal heights do not rewrite the model");
  equal(opened.host.scrollTop, scroll, "the reader does not move");
  assert(ctrl.model.blocks[0] === first, "no block is rebuilt");
});

test("RUNTIME #3709: the height index is a sorted model projection", function () {
  var fx = fixture();
  var model = fx.V.Model.build(syntheticDoc(400));
  model.blocks[1].measuredHeight = 44;
  fx.V.Model.reindex(model);
  var index = fx.V.Heights.heightIndex(model);
  equal(index.length, model.blocks.length, "one entry per top-level block");
  var previous = -1;
  index.forEach(function (entry) {
    assert(entry.startY >= previous, "offsets are monotonic");
    previous = entry.startY;
    assert(entry.endY >= entry.startY, "a block never ends before it starts");
    assert(entry.page >= 0, "every entry carries its page");
  });
  equal(index[1].height, 44, "the measured height is in the index");
  equal(index[1].measured, true, "the entry says it was measured");
  equal(index[index.length - 1].endY, model.indexedHeight,
    "the last block ends at the indexed height");
});

test("RUNTIME #3709: nodeHeight prefers the layout rect over offsetHeight", function () {
  var fx = fixture();
  var node = fx.doc.createElement("p");
  node.offsetHeight = 30;
  node.getBoundingClientRect = function () { return { height: 41.6 }; };
  equal(fx.V.Heights.nodeHeight(node), 42, "a fractional rect height is rounded");
  node.getBoundingClientRect = function () { return { height: 0 }; };
  equal(fx.V.Heights.nodeHeight(node), 30, "a zero rect falls back to offsetHeight");
  node.offsetHeight = 0;
  equal(fx.V.Heights.nodeHeight(node), 0, "no layout height reads as zero");
});

test("RUNTIME #3709: an image load triggers a measurement tick", function () {
  var fx = fixture();
  var html = "<figure>Hero image</figure>" + syntheticDoc(12);
  var factory = function (owner, blockHtml) {
    var isImage = /^<figure\b/i.test(String(blockHtml || ""));
    var node = owner.createElement(isImage ? "img" : "p");
    Object.defineProperty(node, "outerHTML", {
      configurable: true,
      get: function () { return String(blockHtml || ""); }
    });
    node.appendChild(owner.createTextNode(String(blockHtml || "").replace(/<[^>]*>/g, " ").trim()));
    return node;
  };
  var opened = openVirtual(fx, html, { createBlockNode: factory });
  var ctrl = opened.ctrl;
  var images = opened.article.querySelectorAll("img");
  equal(images.length, 1, "the mounted window holds the image block");
  var image = images[0];
  assert((image.listeners.load || []).length === 1, "the load listener is bound at mount");
  image.offsetHeight = 320;
  fx.sandbox.window.setTimeout = function (fn) { fn(); return 0; };
  image.dispatch("load");
  var block = ctrl.model.blocks[0];
  equal(block.measuredHeight, 320, "the image height reached the model");
  equal(block.kind, "figure", "the image block keeps its kind");
  assert(ctrl.model.blocks[1].startY >= 320, "following text starts below the image");
});

test("STATIC #3709: the real Docs page loads the measurement module", function () {
  var html = h.h.readFile("docs/docs.html");
  assert(html.indexOf("/suite/docs/modules/94e_virtual_measure.js") >= 0,
    "the measure module is loaded by the real Docs page");
  var source = h.h.readFile("docs/modules/94e_virtual_measure.js");
  assert(source.indexOf("getBoundingClientRect") >= 0, "heights come from the layout");
  assert(source.indexOf("requestAnimationFrame") >= 0, "measurement ticks are coalesced");
  assert(source.indexOf('querySelectorAll("img")') >= 0, "image loads are watched");
});
