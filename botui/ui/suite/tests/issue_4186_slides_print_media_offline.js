#!/usr/bin/env node
"use strict";

/*
 * #4186 / #4193 — offline print/PDF media contract for Slides.
 *
 * The PDF command prints the server HTML export in the browser. The exported
 * document must carry the deck's text, images, shapes, rotated shapes, tables
 * and charts at the authored page size, and the print window must keep that
 * size, break between slides and paint exact colors. This test executes the
 * real `GBSlidesPrint.buildDocument` helper from `08_toolbar.js` in a tiny
 * sandbox and source-checks the Rust HTML/PDF exporters (no browser, server or
 * cargo).
 *
 * Run: node botui/ui/suite/tests/issue_4186_slides_print_media_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const TOOLBAR = path.join(SUITE, "slides", "modules", "08_toolbar.js");
let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function bootToolbar() {
  const document = {
    readyState: "loading",
    cookie: "",
    addEventListener: function () {},
    querySelector: function () { return null; },
    getElementById: function () { return null; },
  };
  const context = {
    console: { log() {}, error() {}, warn() {} },
    Promise: Promise,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Math: Math,
    JSON: JSON,
    RegExp: RegExp,
    Error: Error,
    Date: Date,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    document: document,
  };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(TOOLBAR, "utf8"), context, { filename: TOOLBAR });
  return context;
}

function sampleExport() {
  return [
    "<!DOCTYPE html>",
    "<html><head><meta charset=\"UTF-8\"><title>Quarterly</title></head><body>",
    "<div class=\"slide\" style=\"background-color: #ffffff; background: #ffffff; width: 960px; height: 540px;\">",
    "<div class=\"element element-shape\" style=\"left: 10px; top: 20px; width: 200px; height: 80px; transform: rotate(15deg); transform-origin: center center; background: #1240af;\"></div>",
    "<div class=\"element element-text\" style=\"left: 30px; top: 30px; width: 400px; height: 60px; color: #0f3d2e; font-size: 24px;\"><p>Quarterly results</p></div>",
    "<div class=\"element element-table\" style=\"left: 500px; top: 300px; width: 300px; height: 120px;\"><table style=\"border-collapse:collapse;width:100%;\"><tr><th>Sales</th></tr><tr><td>4</td></tr></table></div>",
    "<div class=\"element element-chart\" style=\"left: 80px; top: 300px; width: 300px; height: 160px;\"><div style=\"width:100%;height:100%;\"><span>Jan: 1</span><span>Feb: 4</span></div></div>",
    "<div class=\"element element-image\" style=\"left: 40px; top: 120px; width: 200px; height: 100px; overflow: hidden;\"><img src=\"data:image/png;base64,AA==\" alt=\"photo\" style=\"width:100%;height:100%;object-fit:contain;display:block;\"/></div>",
    "</div>",
    "<div class=\"slide\" style=\"background-color: #ffffff; background: #ffffff; width: 960px; height: 1358px;\">",
    "<div class=\"element element-text\" style=\"left: 20px; top: 20px; width: 400px; height: 60px;\"><p>Poster page</p></div>",
    "</div>",
    "</body></html>",
  ].join("\n");
}

function main() {
  const toolbarCtx = bootToolbar();
  check(!!toolbarCtx.GBSlidesPrint &&
    typeof toolbarCtx.GBSlidesPrint.buildDocument === "function",
    "08_toolbar exposes GBSlidesPrint.buildDocument");

  const doc = toolbarCtx.GBSlidesPrint.buildDocument(sampleExport());

  // Page geometry: each distinct authored slide size gets a named @page rule
  // and the slide is pinned to it; multiple sizes must not force one default.
  check(doc.indexOf("@page gb-slide-960x540 { size: 960px 540px; margin: 0; }") >= 0,
    "landscape slide size gets a named 960x540 print page");
  check(doc.indexOf("@page gb-slide-960x1358 { size: 960px 1358px; margin: 0; }") >= 0,
    "poster slide size gets its own 960x1358 print page");
  check(!/@page\s*\{\s*size:/.test(doc),
    "a multi-size deck does not force a single default page size");
  check((doc.match(/page: gb-slide-960x540;/g) || []).length === 1 &&
    (doc.match(/page: gb-slide-960x1358;/g) || []).length === 1,
    "each slide is pinned to its own named print page");

  // Media/content survives document rewriting unchanged.
  check(doc.indexOf("<img src=\"data:image/png;base64,AA==\" alt=\"photo\"") >= 0,
    "print document keeps the exported image");
  check(doc.indexOf("transform: rotate(15deg)") >= 0,
    "print document keeps rotated shape geometry");
  check(doc.indexOf("background: #1240af") >= 0,
    "print document keeps shape fill");
  check(doc.indexOf("Quarterly results") >= 0 &&
    doc.indexOf("Poster page") >= 0,
    "print document keeps text on every slide");
  check(doc.indexOf("<table") >= 0 && doc.indexOf("<th>Sales</th>") >= 0 &&
    doc.indexOf("<td>4</td>") >= 0,
    "print document keeps table markup and cell text");
  check(doc.indexOf("Jan: 1") >= 0 && doc.indexOf("Feb: 4") >= 0,
    "print document keeps chart labels/values");
  check(doc.indexOf("</head>") >= 0 &&
    doc.indexOf("<style>") < doc.indexOf("</head>"),
    "print CSS is injected into the document head");

  // Print media contracts: one slide per sheet and exact colors so shape fills,
  // slide backgrounds and chart/table colors are not dropped from PDF output.
  check(/@media print\{[\s\S]*?-webkit-print-color-adjust:exact!important;print-color-adjust:exact!important;/.test(doc),
    "print media requests exact colors (print-color-adjust) for shapes/charts");
  check(/@media print\{[\s\S]*?\.slide\{[^}]*break-inside:avoid;page-break-inside:avoid;/.test(doc),
    "print media avoids splitting a slide across sheets");
  check(/@media print\{[\s\S]*?\.slide \+ \.slide\{break-before:page;page-break-before:always;\}/.test(doc),
    "print media starts every slide on a new page");

  // Single-size deck still sets the unnamed default @page for engines that
  // ignore the named `page` property.
  const single = toolbarCtx.GBSlidesPrint.buildDocument(
    "<!DOCTYPE html><html><head></head><body>" +
    "<div class=\"slide\" style=\"width: 720px; height: 540px;\">one</div>" +
    "</body></html>"
  );
  check(single.indexOf("@page { size: 720px 540px; margin: 0; }") >= 0,
    "single-size deck also sets the default print page size");
  check(single.indexOf("@page gb-slide-720x540 { size: 720px 540px; margin: 0; }") >= 0,
    "single-size deck names its page rule");

  // Source contracts: server HTML/PDF exporters carry every media kind and
  // the client PDF path fetches HTML, waits for assets and prints the iframe.
  const exportRs = read("botserver/crates/botslides/src/ui/export.rs");
  const exportPdf = read("botserver/crates/botslides/src/ui/export_pdf.rs");
  const exportPdfDraw = read("botserver/crates/botslides/src/ui/export_pdf_draw.rs");
  const exportPdfTable = read("botserver/crates/botslides/src/ui/export_pdf_table.rs");
  const exportTests = read("botserver/crates/botslides/src/ui/export_tests.rs");
  const sharedA = read("botui/ui/suite/js/gb-shared_a.js");
  const toolbarSource = read("botui/ui/suite/slides/modules/08_toolbar.js");

  check(exportRs.indexOf("crate::layouts::page_for_slide_in(presentation, slide)") >= 0 &&
    exportRs.indexOf("width: {}px; height: {}px;") >= 0,
    "HTML export uses each slide's authored page size");
  check(exportRs.indexOf("render_picture_html(") >= 0 &&
    exportRs.indexOf("transform: rotate({}deg)") >= 0 &&
    exportRs.indexOf("render_chart_html(") >= 0 &&
    exportRs.indexOf("table_html(data, &presentation.theme)") >= 0 &&
    exportRs.indexOf("render_text_html(element)") >= 0 &&
    exportRs.indexOf("clip-path: polygon(") >= 0,
    "HTML export renders images, rotated shapes, charts, tables and text");
  check(exportPdf.indexOf("crate::layouts::page_for_slide_in(presentation, slide)") >= 0 &&
    exportPdf.indexOf("begin_rotation(out, element, page_height)") >= 0 &&
    exportPdf.indexOf("draw_image_commands(") >= 0 &&
    exportPdf.indexOf("draw::draw_element_commands(") >= 0,
    "PDF export uses authored page sizes, rotation and image commands");
  check(exportPdfDraw.indexOf("begin_rotation(") >= 0 &&
    exportPdfDraw.indexOf("super::table::draw_table_commands") >= 0 &&
    exportPdfDraw.indexOf("super::chart::draw_chart_commands") >= 0 &&
    exportPdfTable.indexOf("pub(super) fn draw_table_commands") >= 0,
    "PDF draw/table/chart modules keep rotated shape, table and chart painting");
  check(exportTests.indexOf("fn html_export_paints_pictures_shapes_css_colors_and_authored_pages()") >= 0 &&
    exportTests.indexOf("fn pdf_export_draws_shapes_and_clips_cropped_pictures()") >= 0 &&
    exportTests.indexOf("fn html_export_skips_merged_continuation_cells_and_paints_cell_style()") >= 0 &&
    exportTests.indexOf("fn a_deck_with_a_poster_chart_and_table_exports_one_sized_page_each()") >= 0,
    "Rust regressions keep HTML/PDF picture, shape, rotation, table and page-size coverage");

  check(toolbarSource.indexOf("fetch(\"/api/slides/export\"") >= 0 &&
    toolbarSource.indexOf("gbSlidesExportBody(deckId, \"html\", revision)") >= 0 &&
    toolbarSource.indexOf("window.GBSlidesPrint.buildDocument(html)") >= 0 &&
    toolbarSource.indexOf("await gbWaitForSlidesPrintAssets(documentHtml)") >= 0 &&
    toolbarSource.indexOf("gbPrintHtml(documentHtml)") >= 0,
    "Slides PDF path exports HTML, builds the print doc, waits for assets and prints");
  check(sharedA.indexOf("frame.setAttribute(\"srcdoc\"") < 0 &&
    sharedA.indexOf("frame.srcdoc = String(html == null ? \"\" : html);") >= 0 &&
    sharedA.indexOf("frame.contentWindow.print();") >= 0 &&
    sharedA.indexOf("frame.remove();") >= 0 &&
    sharedA.indexOf("frame.setAttribute(\"sandbox\"") >= 0,
    "gbPrintHtml prints the generated document in a sandboxed iframe and removes it");

  if (failures.length) {
    console.error(passed + " passed, " + failures.length + " failed");
    process.exit(1);
  }
  console.log(passed + " passed");
}

main();
