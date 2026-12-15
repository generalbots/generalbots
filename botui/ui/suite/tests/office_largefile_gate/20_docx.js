"use strict";

/*
 * #3700 — executable size/limit assertions for the 400-page DOCX fixture.
 *
 * The fixture is a real stored OOXML package (400 pages, 399 page breaks,
 * 4,399 paragraph blocks) with a pinned page height/font manifest. The shipped
 * Docs virtualization model must index all 400 pages while mounting a bounded
 * window, and a full save above the shipped ceiling must be a clean 413.
 */

var h = require("./00_gate");
var f = require("./00_fixtures");
var docs = require("../webtest-docs-large/00_harness");
var dom = require("../webtest-docs-large/01_dom");
var zip = require("../webtest-office-fidelity/02_zip");

var DOCX_MAX_MOUNTED_BLOCKS = 80;
var DOCX_MAX_MOUNTED_NODES = 220;
var DOCX_MAX_BLOCKS = 4400;
var DOCX_MIN_SOURCE_BYTES = 100000;
var DOCX_SAVE_CEILING_BYTES = 2 * 1024 * 1024;

var MODEL_MODULES = [
  "docs/modules/94_virtual_model.js",
  "docs/modules/94b_virtual_search.js",
  "docs/modules/95_virtual_dom.js",
  "docs/modules/95b_virtual_selection.js",
  "docs/modules/95_virtual_editor.js",
  "docs/modules/96_virtual_integration.js",
];

var SAVE_MODULES = [
  "docs/modules/84_large_state.js",
  "docs/modules/87_large_save.js",
];

function syntheticDoc(pages) {
  var parts = [];
  for (var page = 0; page < pages; page += 1) {
    parts.push("<h1>Page " + (page + 1) + " heading</h1>");
    for (var line = 0; line < 9; line += 1) {
      parts.push("<p>page " + (page + 1) + " paragraph " + (line + 1) +
        " report quarter figure appendix summary baseline</p>");
    }
    if (page < pages - 1) parts.push('<div class="docs-page-break"></div>');
  }
  return parts.join("");
}

function sandbox() {
  return {
    window: {
      gbT: function (key, fallback) { return fallback; },
      localStorage: { getItem: function () { return null; }, setItem: function () {} },
    },
    document: dom.makeDocument(),
    console: console,
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
  };
}

h.test("DOCX package is a real 400-page, 4,399-block OOXML archive", function () {
  var manifest = f.docxManifest();
  var pkg = f.buildDocxPackage();
  var documentXml = zip.readXml(pkg.archive.files, "word/document.xml");
  h.equal(manifest.counts.pages, 400, "declared pages");
  h.equal(manifest.counts.blocks, 4399, "declared blocks");
  h.equal(manifest.counts.pageBreaks, 399, "declared page breaks");
  h.equal(manifest.counts.blocks, f.DOCX_BLOCKS, "blocks match the fixture formula");
  h.equal(pkg.archive.entries, 3, "DOCX package parts");
  h.equal(zip.countTag(documentXml, "p"), f.DOCX_BLOCKS, "packaged w:p count");
  h.equal(zip.countTag(documentXml, "br"), f.DOCX_PAGE_BREAKS, "packaged page breaks");
  h.equal(manifest.renderer.pageHeightPx, f.DOCX_PAGE_HEIGHT, "pinned page height");
  h.equal(manifest.renderer.pinned, true, "pinned renderer declared");
  h.atLeast(manifest.compressedBytes, DOCX_MIN_SOURCE_BYTES, "DOCX package bytes");
  h.equal(manifest.sha256.length, 64, "DOCX SHA-256");
  h.metric("docx-400-pages", {
    pages: manifest.counts.pages,
    blocks: manifest.counts.blocks,
    pageBreaks: manifest.counts.pageBreaks,
    packageBytes: manifest.compressedBytes,
    expandedBytes: manifest.expandedBytes,
    sha256: manifest.sha256,
  });
});

h.test("DOCX virtualization indexes 400 pages and bounds the mounted window", function () {
  var ctx = docs.loadModules(MODEL_MODULES, sandbox());
  var V = ctx.window.DocsLarge.Virtual;
  h.assert(V && V.Model, "shipped DocsLarge.Virtual.Model loaded");
  h.equal(V.Model.MAX_MOUNTED_BLOCKS, DOCX_MAX_MOUNTED_BLOCKS, "shipped block cap");
  h.equal(V.Model.MAX_MOUNTED_NODES, DOCX_MAX_MOUNTED_NODES, "shipped node cap");
  var model = V.Model.build(syntheticDoc(400));
  h.equal(model.pageCount, 400, "indexed pages");
  h.equal(model.blocks.length, 4399, "indexed blocks");
  h.equal(model.blocks.length, f.DOCX_BLOCKS, "indexed block formula");
  h.equal(model.totalHeight, 400 * f.DOCX_PAGE_HEIGHT, "indexed page height");
  h.atLeast(model.sourceBytes, DOCX_MIN_SOURCE_BYTES, "source body bytes");
  h.atMost(model.blocks.length, DOCX_MAX_BLOCKS, "block count stays at the 400-page bound");
  var top = V.Model.windowFor(model, 0, 800, {});
  var deep = V.Model.windowFor(model, 200 * f.DOCX_PAGE_HEIGHT, 800, {});
  h.atMost(deep.end - deep.start, DOCX_MAX_MOUNTED_BLOCKS, "deep mounted block cap");
  h.atMost(deep.nodes, DOCX_MAX_MOUNTED_NODES, "deep mounted node cap");
  h.atMost(top.end - top.start, DOCX_MAX_MOUNTED_BLOCKS, "top mounted block cap");
  h.assert(deep.pages[0] >= 198 && deep.pages[1] <= 202, "window covers page 200 plus overscan");
  h.assert(deep.end < model.blocks.length - 1000, "the 400-page tail is not mounted");
  h.metric("docx-virtualize", {
    pages: model.pageCount,
    blocks: model.blocks.length,
    totalHeight: model.totalHeight,
    mountedBlocks: deep.end - deep.start,
    mountedNodes: deep.nodes,
    maxMountedBlocks: DOCX_MAX_MOUNTED_BLOCKS,
    maxMountedNodes: DOCX_MAX_MOUNTED_NODES,
    sourceBytes: model.sourceBytes,
  });
});

h.test("DOCX full save above the shipped ceiling is a clean 413", function () {
  var ctx = docs.loadModules(SAVE_MODULES, sandbox());
  var NS = ctx.window.DocsLarge;
  h.assert(NS && NS.Save, "shipped DocsLarge.Save loaded");
  h.equal(NS.CEILING_BYTES, DOCX_SAVE_CEILING_BYTES, "shipped save ceiling");
  var stateBelow = NS.defaultState();
  stateBelow.fullBytes = NS.CEILING_BYTES;
  var below = NS.Save.plan(stateBelow);
  h.equal(below.ok, true, "save at the ceiling is accepted");
  h.equal(below.status, 200, "save at the ceiling status");
  var stateOver = NS.defaultState();
  stateOver.fullBytes = NS.CEILING_BYTES + 1;
  var over = NS.Save.plan(stateOver);
  h.equal(over.ok, false, "over-ceiling save is refused");
  h.equal(over.status, 413, "over-ceiling save is a 413");
  h.metric("docx-save-limit", {
    ceilingBytes: NS.CEILING_BYTES,
    atCeilingStatus: below.status,
    overCeilingStatus: over.status,
    overCeilingKind: over.kind,
  });
});
