"use strict";
/* #3709 — the outline is built from the canonical model, not from the mounted
 * window: all 400 headings are listed, the active heading follows the model
 * anchor and a click mounts the target page. */
var h = require("./00_harness");
var test = h.test;
var assert = h.assert;
var equal = h.equal;
var fixture = h.fixture;
var syntheticDoc = h.syntheticDoc;
var openVirtual = h.openVirtual;
var mounted = h.mounted;

test("RUNTIME #3709: the outline lists headings from all 400 pages", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var sections = fx.V.Outline.sections(opened.article);
  equal(sections.length, 400, "one heading per page");
  equal(sections[0].text, "Page 1 heading", "the first heading comes from the model");
  equal(sections[399].text, "Page 400 heading", "the last heading is unmounted but listed");
  equal(sections[399].level, 1, "the heading level comes from the block kind");
  equal(sections[399].page, 399, "the heading page comes from the page index");
  assert(mounted(opened.article).length < 100, "the DOM still holds only a window");
});

test("RUNTIME #3709: outline ids are the model block anchor ids", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  fx.V.Anchors.ensure(opened.ctrl.model);
  var sections = fx.V.Outline.sections(opened.article);
  var seen = {};
  sections.forEach(function (section) {
    assert(section.id && !seen[section.id], "outline ids are unique");
    seen[section.id] = true;
    equal(section.id, opened.ctrl.model.blocks[section.blockIndex].anchorId,
      "the outline row points at the block anchor, not a transient DOM id");
  });
  var first = fx.V.Outline.signature(opened.article);
  opened.host.scrollTop = 300 * 1123;
  opened.ctrl.render(300 * 1123);
  equal(fx.V.Outline.signature(opened.article), first,
    "scrolling and remounting never renames a section");
});

test("RUNTIME #3709: the active heading follows the reader's model anchor", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  opened.host.scrollTop = 200 * 1123;
  ctrl.render(200 * 1123);
  var index = fx.V.Model.blockAtY(ctrl.model, 200 * 1123);
  var sections = fx.V.Outline.sections(opened.article);
  var expected = sections[0];
  sections.forEach(function (section) {
    if (section.blockIndex <= index) expected = section;
  });
  equal(fx.V.Outline.active(opened.article), expected.id,
    "the active row is the last heading at or above the anchor");
  assert(expected.page >= 198 && expected.page <= 200,
    "the reader is on page 200");
  opened.host.scrollTop = 0;
  ctrl.render(0);
  equal(fx.V.Outline.active(opened.article), sections[0].id,
    "scrolling back to page 1 activates the first heading");
});

test("RUNTIME #3709: jumping to the last heading mounts page 400", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var sections = fx.V.Outline.sections(opened.article);
  var target = sections[399];
  assert(!mounted(opened.article).some(function (node) {
    return Number(node.getAttribute("data-vblock")) === target.blockIndex;
  }), "page 400 is not mounted before the jump");
  assert(fx.V.Outline.goTo(opened.article, target.id), "jump to the last heading succeeds");
  var block = ctrl.model.blocks[target.blockIndex];
  assert(mounted(opened.article).some(function (node) {
    return Number(node.getAttribute("data-vblock")) === target.blockIndex;
  }), "page 400 is mounted after the jump");
  assert(opened.host.scrollTop >= block.startY - 1,
    "the host scrolled to the last page");
  equal(fx.V.Outline.active(opened.article), target.id,
    "the last heading is active after the jump");
});

test("RUNTIME #3709: an edited heading shows its model text in the outline", function () {
  var fx = fixture();
  var html = syntheticDoc(400);
  var opened = openVirtual(fx, html);
  var before = fx.V.Outline.sections(opened.article);
  equal(before[249].text, "Page 250 heading", "page 250 starts as generated");
  var edited = html.replace("<h1>Page 250 heading</h1>",
    "<h1>Page 250 REMOTE heading</h1>");
  fx.V.applyRemote(opened.article, edited, 8);
  var after = fx.V.Outline.sections(opened.article);
  equal(after.length, 400, "the outline keeps every heading");
  equal(after[249].text, "Page 250 REMOTE heading",
    "the outline reads the updated model, not a stale DOM");
  equal(after[249].id, before[249].id, "the section identity is preserved");
});

test("STATIC #3709: the outline panel prefers the model provider", function () {
  var source = h.h.readFile("docs/modules/92_outline.js");
  assert(source.indexOf("virtualOutline") >= 0, "the outline detects the virtual article");
  assert(source.indexOf("provider.sections") >= 0, "headings come from the provider");
  assert(source.indexOf("provider.goTo") >= 0, "a row click jumps through the model");
  assert(source.indexOf("provider.active") >= 0, "the active row comes from the model anchor");
  var html = h.h.readFile("docs/docs.html");
  assert(html.indexOf("/suite/docs/modules/97b_virtual_outline.js") >= 0,
    "the outline provider is loaded by the real Docs page");
});
