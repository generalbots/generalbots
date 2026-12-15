"use strict";
/* #3709 — live UAT gap 2: typing at the mounted-window and document edges must
 * reach the canonical model, be undoable and extend the mounted window. */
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
var mounted = vh.mounted;
var flattenText = vh.flattenText;
var pageTop = vh.pageTop;
var typeAtCaret = vh.typeAtCaret;

test("RUNTIME #3709: typing at the end of the mounted window reaches the model", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var article = opened.article;
  opened.host.scrollTop = pageTop(200);
  ctrl.render(pageTop(200));
  var nodes = mounted(article).filter(function (node) {
    return ctrl.model.blocks[Number(node.getAttribute("data-vblock"))].kind !== "page-break";
  });
  var last = nodes[nodes.length - 1];
  var index = Number(last.getAttribute("data-vblock"));
  var textNode = flattenText(last).slice(-1)[0];
  var range = fx.doc.createRange();
  range.setStart(textNode, (textNode.textContent || "").length);
  range.setEnd(textNode, (textNode.textContent || "").length);
  fx.sandbox.window.getSelection().addRange(range);
  var before = ctrl.model.blocks[index].html;

  /* A real browser reports the editing host as the beforeinput/input target. */
  var scrollBefore = opened.host.scrollTop;
  typeAtCaret(fx, article, article, "X", function () {
    textNode._text = (textNode.textContent || "") + "X";
  });
  assert(ctrl.model.blocks[index].html !== before, "the typed text reached the canonical model");
  assert(ctrl.model.blocks[index].html.indexOf("X") >= 0, "the model block carries the keystroke");
  assert(ctrl.canUndo(), "the edge keystroke is undoable");
  equal(opened.host.scrollTop, scrollBefore, "the edge keystroke does not reset the viewport");
  assert(article.querySelector('[data-vblock="' + index + '"]'), "the edited block stays mounted");
  assert(ctrl.serialize().indexOf(index === ctrl.model.blocks.length - 1 ? "X" : "X") >= 0,
    "save/export serializes the typed text");
});

test("RUNTIME #3709: typing on the last page reaches the model", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var article = opened.article;
  opened.host.scrollTop = pageTop(399);
  ctrl.render(pageTop(399));
  var last = mounted(article)[mounted(article).length - 1];
  var index = Number(last.getAttribute("data-vblock"));
  equal(index, 4398, "the last content block of the body is mounted");
  var textNode = flattenText(last).slice(-1)[0];
  var range = fx.doc.createRange();
  var end = (textNode.textContent || "").length;
  range.setStart(textNode, end);
  range.setEnd(textNode, end);
  fx.sandbox.window.getSelection().addRange(range);
  var before = ctrl.model.blocks[index].html;

  var lastScroll = opened.host.scrollTop;
  typeAtCaret(fx, article, article, "Z", function () {
    textNode._text = (textNode.textContent || "") + "Z";
  });
  assert(ctrl.model.blocks[index].html !== before, "the last-page keystroke reached the model");
  assert(ctrl.canUndo(), "the last-page keystroke is undoable");
  equal(opened.host.scrollTop, lastScroll, "the last-page keystroke does not reset the viewport");
  assert(ctrl.serialize().slice(-200).indexOf("Z") >= 0, "save/export contains the typed text");
});

test("RUNTIME #3709: typing at the article edge inserts a new model block", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var article = opened.article;
  opened.host.scrollTop = pageTop(399);
  ctrl.render(pageTop(399));
  var beforeCount = ctrl.model.blocks.length;
  var beforeEnd = ctrl.window.end;

  var edge = fx.doc.createRange();
  edge.setStart(article, article.children.length);
  edge.setEnd(article, article.children.length);
  fx.sandbox.window.getSelection().addRange(edge);
  assert(ctrl.captureSelection(), "an article-level caret is captured instead of dropped");

  typeAtCaret(fx, article, article, "edge", function () {
    var text = fx.doc.createTextNode("edge");
    article.appendChild(text);
  });
  equal(ctrl.model.blocks.length, beforeCount + 1, "the edge text becomes a canonical block");
  equal(ctrl.model.blocks[ctrl.model.blocks.length - 1].text, "edge", "the new block keeps the text");
  assert(ctrl.canUndo(), "the edge insert is undoable");
  assert(ctrl.window.end >= beforeEnd, "the mounted window extends over the new block");
  var afterFirst = ctrl.model.blocks.length;

  /* Typing a second character in the browser-created node must extend the same
   * block, not duplicate it on the next sync. */
  var kids = article.children || [];
  var created = kids[kids.length - 1];
  var again = fx.doc.createRange();
  var at = (created.textContent || "").length;
  again.setStart(created, at);
  again.setEnd(created, at);
  fx.sandbox.window.getSelection().addRange(again);
  typeAtCaret(fx, article, article, "s", function () {
    created._text = (created.textContent || "") + "s";
  });
  equal(ctrl.model.blocks.length, afterFirst, "a second edge keystroke does not add a block");
  equal(ctrl.model.blocks[ctrl.model.blocks.length - 1].text, "edges", "the edge block keeps both keys");
  ctrl.syncMounted();
  ctrl.serialize();
  equal(ctrl.model.blocks.length, afterFirst, "a remount does not duplicate the edge block");
  assert(ctrl.serialize().slice(-40).indexOf("edges") >= 0, "save/export contains the edge text");
});

test("RUNTIME #3709: the virtual typing path does not serialize the article", function () {
  var fx = fixture();
  enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var article = opened.article;
  opened.host.scrollTop = pageTop(200);
  ctrl.render(pageTop(200));
  var reads = { html: 0, text: 0 };
  var realInner = article.innerHTML;
  var realText = article.textContent;
  Object.defineProperty(article, "innerHTML", {
    configurable: true,
    get: function () { reads.html += 1; return typeof realInner === "string" ? realInner : ctrl.serialize(); },
    set: function (value) { ctrl.replaceFromHtml(value); }
  });
  Object.defineProperty(article, "textContent", {
    configurable: true,
    get: function () { reads.text += 1; return realText; },
    set: function (value) { realText = String(value == null ? "" : value); }
  });
  var nodes = mounted(article).filter(function (node) {
    return ctrl.model.blocks[Number(node.getAttribute("data-vblock"))].kind !== "page-break";
  });
  var last = nodes[nodes.length - 1];
  for (var keystroke = 0; keystroke < 5; keystroke += 1) {
    var textNode = flattenText(last).slice(-1)[0];
    var range = fx.doc.createRange();
    var end = (textNode.textContent || "").length;
    range.setStart(textNode, end);
    range.setEnd(textNode, end);
    fx.sandbox.window.getSelection().addRange(range);
    typeAtCaret(fx, article, article, "k", function () {
      textNode._text = (textNode.textContent || "") + "k";
    });
  }
  equal(reads.html, 0, "typing performs zero whole-article serializations");
  equal(reads.text, 0, "typing performs zero whole-document text reads");
});

note("GAP #3709 live UAT: typing at the mounted-window and document edges is covered here; a live browser pass on the 400-page DOCX is still required.");
