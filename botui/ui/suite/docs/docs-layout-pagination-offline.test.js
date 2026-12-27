"use strict";
/* Offline checks for #4832: explicit page breaks and keep-with-next agree
 * between the Docs layout preview and the PDF flow. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const modules = path.join(__dirname, "modules");

function loadLayout() {
  const context = { console };
  context.window = context;
  vm.createContext(context);
  [
    "75_layout_state.js",
    "76_layout_geometry.js",
    "77_layout_rules.js",
    "78_layout_paginate.js"
  ].forEach((name) => {
    const file = path.join(modules, name);
    vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
  });
  return context.DocsLayout;
}

function pageSetup(layout) {
  const setup = layout.defaultSetup();
  setup.marginTop = 0;
  setup.marginBottom = 0;
  setup.marginLeft = 0;
  setup.marginRight = 0;
  setup.headerHeight = 0;
  setup.footerHeight = 0;
  return setup;
}

function paragraph(id, height) {
  return { id: id, kind: "paragraph", paraId: id, text: id, height: height };
}

function pageBreak(id) {
  return { id: id, kind: "page-break", text: "", forceBreak: true, height: 0 };
}

function testExplicitBreaksCollapse() {
  const layout = loadLayout();
  const lines = [
    paragraph("a", 10),
    pageBreak("b1"),
    pageBreak("b2"),
    paragraph("c", 10),
    pageBreak("b3")
  ];
  const result = layout.paginate({ lines: lines, setup: pageSetup(layout) });
  assert.equal(result.totalPages, 2, "trailing and consecutive breaks add no page");
  assert.deepEqual(
    Array.from(result.pages, (page) => Array.from(page.lines, (line) => line.id)),
    [["a"], ["c"]]
  );
  result.pages.forEach((page) => {
    assert.equal(page.lines.some((line) => line.kind === "page-break"), false);
    assert.equal(page.boxes.some((box) => box.kind === "page-break"), false);
  });
  const manual = result.keepFirings.filter((item) => item.rule === "manual-page-break");
  assert.equal(manual.length, 1);
  assert.equal(manual[0].id, "b1");
  assert.equal(manual[0].page, 1);

  const onlyBreak = layout.paginate({ lines: [pageBreak("b")], setup: pageSetup(layout) });
  assert.equal(onlyBreak.totalPages, 1);
  assert.equal(onlyBreak.pages[0].lines.length, 0);
  const leading = layout.paginate({
    lines: [pageBreak("b"), paragraph("a", 10)],
    setup: pageSetup(layout)
  });
  assert.equal(leading.totalPages, 1);
  assert.deepEqual(Array.from(leading.pages[0].lines, (line) => line.id), ["a"]);
}

function testHeadingKeepsWithNext() {
  const layout = loadLayout();
  const heading = paragraph("h", 30);
  heading.kind = "heading1";
  heading.keepWithNext = true;
  const result = layout.paginate({
    lines: [paragraph("filler", 1090), heading, paragraph("body", 30)],
    setup: pageSetup(layout)
  });
  assert.equal(result.totalPages, 2);
  assert.deepEqual(Array.from(result.pages[0].lines, (line) => line.id), ["filler"]);
  assert.deepEqual(Array.from(result.pages[1].lines, (line) => line.id), ["h", "body"]);
  assert.ok(result.keepFirings.some((item) => (
    item.rule === "keep-with-next" && item.id === "h" && item.page === 1
  )));
}

function testHeadingBeforeExplicitBreak() {
  const layout = loadLayout();
  const heading = paragraph("h", 30);
  heading.kind = "heading1";
  heading.keepWithNext = true;
  const result = layout.paginate({
    lines: [
      paragraph("filler", 1090),
      heading,
      pageBreak("b"),
      paragraph("after", 30)
    ],
    setup: pageSetup(layout)
  });
  assert.equal(result.totalPages, 2, "explicit break ends keep-with-next");
  assert.deepEqual(Array.from(result.pages[0].lines, (line) => line.id), ["filler", "h"]);
  assert.deepEqual(Array.from(result.pages[1].lines, (line) => line.id), ["after"]);
  assert.equal(result.keepFirings.some((item) => item.rule === "keep-with-next"), false);
  assert.ok(result.keepFirings.some((item) => item.rule === "manual-page-break" && item.id === "b"));
}

function testFinalHeadingDoesNotReserveSpace() {
  const layout = loadLayout();
  const heading = paragraph("h", 30);
  heading.kind = "heading1";
  heading.keepWithNext = true;
  const result = layout.paginate({
    lines: [paragraph("filler", 1090), heading],
    setup: pageSetup(layout)
  });
  assert.equal(result.totalPages, 1);
  assert.deepEqual(Array.from(result.pages[0].lines, (line) => line.id), ["filler", "h"]);
}

testExplicitBreaksCollapse();
testHeadingKeepsWithNext();
testHeadingBeforeExplicitBreak();
testFinalHeadingDoesNotReserveSpace();
console.log("docs layout pagination offline checks passed");
