#!/usr/bin/env node
"use strict";

/*
 * #3744 — Slides PDF export split one portrait poster across three landscape
 * pages because the print document pinned every sheet to a fixed 960×540.
 *
 * Offline contract:
 *   1. Run the shipped GBSlidesExport handler with synthetic server-shaped
 *      HTML and capture the exact document passed to gbPrintHtml.
 *   2. A 960×1358 portrait slide gets exactly one portrait named page with the
 *      same width/height ratio, never a 960×540 landscape page.
 *   3. A 960×540 landscape slide gets exactly one landscape page.
 *   4. A mixed deck gets one page per slide, each assigned its own page size,
 *      with a break only between slides and no forced break after the last.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3744_slides_print_page_size.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function loadToolbar(serverHtml) {
  const printed = [];
  const requests = [];
  const sandbox = {
    console,
    Date,
    JSON,
    Object,
    Array,
    String,
    RegExp,
    Math,
    Number,
    Promise,
    document: {
      readyState: "complete",
      getElementById() { return null; },
      querySelectorAll() { return []; },
      addEventListener() {}
    },
    localStorage: { getItem() { return ""; } },
    sessionStorage: { getItem() { return ""; } },
    fetch(url, options) {
      requests.push({ url: url, options: options });
      return Promise.resolve({
        ok: true,
        text() { return Promise.resolve(serverHtml); }
      });
    },
    gbPrintHtml(html) { printed.push(html); },
    setTimeout(fn) { fn(); return 0; },
    clearTimeout() {},
    addEventListener() {},
    __SLIDES_PRESENTATION_ID: "deck-1"
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readSuite("slides/modules/08_toolbar.js"), sandbox, {
    filename: "08_toolbar.js"
  });
  return { sandbox, printed, requests };
}

async function printSlides(serverHtml) {
  const env = loadToolbar(serverHtml);
  const form = {
    dataset: { presentationId: "deck-1" },
    querySelector(selector) {
      if (selector === '[name="format"]') return { value: "pdf" };
      return null;
    },
    closest() { return { remove() {} }; }
  };
  env.sandbox.GBSlidesExport({ preventDefault() {}, target: form });
  for (let i = 0; i < 6; i += 1) await flush();

  check(env.requests.length === 1, "PDF export asks the server for HTML once");
  check(
    JSON.parse(env.requests[0].options.body).format === "html",
    "the PDF option prints the HTML export with per-slide geometry"
  );
  check(env.printed.length === 1, "the print helper receives one document");
  return env.printed[0];
}

function serverHtml(slideTags) {
  return [
    "<!DOCTYPE html>",
    "<html lang=\"en\">",
    "<head><meta charset=\"UTF-8\"><title>Deck</title></head>",
    "<body>",
    slideTags.join("\n"),
    "</body>",
    "</html>"
  ].join("\n");
}

function slideTag(width, height, text) {
  return "<div class=\"slide\" style=\"background-color: #ffffff; width: " +
    width + "px; height: " + height + "px;\">" +
    "<div class=\"element element-text\">" + text + "</div></div>";
}

function slidesIn(html) {
  return html.match(/<div\b[^>]*\bclass=["'][^"']*\bslide\b[^"']*["'][^>]*>/gi) || [];
}

function pageRulesIn(html) {
  const rules = [];
  const pattern = /@page(?:\s+([A-Za-z0-9_-]+))?\s*\{([^}]*)\}/g;
  let match;
  while ((match = pattern.exec(html))) {
    const size = match[2].match(/size\s*:\s*([0-9.]+)px\s+([0-9.]+)px/i);
    rules.push({
      name: match[1] || "",
      width: size ? Number(size[1]) : null,
      height: size ? Number(size[2]) : null
    });
  }
  return rules;
}

function pageOf(slide) {
  const match = slide.match(/\bpage\s*:\s*([A-Za-z0-9_-]+)/i);
  return match ? match[1] : "";
}

function namedRule(html, name) {
  return pageRulesIn(html).filter(function (rule) { return rule.name === name; });
}

async function a_portrait_slide_is_one_portrait_page() {
  const width = 960;
  const height = 1358;
  const doc = await printSlides(serverHtml([
    slideTag(width, height, "START marker ... END marker")
  ]));

  const slides = slidesIn(doc);
  check(slides.length === 1, "a portrait poster stays one slide element");
  const name = pageOf(slides[0]);
  check(name === "gb-slide-960x1358", "the slide is pinned to its own page name");

  const rules = namedRule(doc, name);
  check(rules.length === 1, "the portrait slide has exactly one named page rule");
  check(rules[0].width === width && rules[0].height === height,
    "the page uses the slide's logical width and height");
  check(rules[0].height > rules[0].width, "the page is portrait");
  check(
    Math.abs(rules[0].width / rules[0].height - width / height) < 1e-12,
    "the page keeps the slide's identical width/height ratio"
  );
  check(doc.indexOf("960px 540px") === -1,
    "a portrait poster is never given a landscape page size");
  check(/break-inside\s*:\s*avoid/i.test(doc),
    "the slide is never split inside a page");
  check(doc.indexOf("break-after:page") === -1 &&
    doc.indexOf("page-break-after:always") === -1,
    "no forced break is added after the last slide");
}

async function a_landscape_slide_is_one_landscape_page() {
  const width = 960;
  const height = 540;
  const doc = await printSlides(serverHtml([
    slideTag(width, height, "Landscape slide")
  ]));

  const slides = slidesIn(doc);
  check(slides.length === 1, "a landscape slide stays one slide element");
  const name = pageOf(slides[0]);
  check(name === "gb-slide-960x540", "the landscape slide is pinned to its page name");

  const rules = namedRule(doc, name);
  check(rules.length === 1, "the landscape slide has exactly one named page rule");
  check(rules[0].width === width && rules[0].height === height,
    "the landscape page uses the slide's logical width and height");
  check(rules[0].width > rules[0].height, "the page is landscape");
  check(
    Math.abs(rules[0].width / rules[0].height - width / height) < 1e-12,
    "the landscape page keeps the slide's identical width/height ratio"
  );
  check(doc.indexOf("960px 1358px") === -1,
    "a landscape deck is never given a portrait poster page size");
}

async function a_mixed_deck_keeps_one_page_per_slide() {
  const doc = await printSlides(serverHtml([
    slideTag(960, 1358, "Poster"),
    slideTag(960, 540, "Wide")
  ]));

  const slides = slidesIn(doc);
  check(slides.length === 2, "both slides reach the print document");
  check(pageOf(slides[0]) === "gb-slide-960x1358",
    "the portrait slide keeps its page in a mixed deck");
  check(pageOf(slides[1]) === "gb-slide-960x540",
    "the landscape slide keeps its page in a mixed deck");
  check(namedRule(doc, "gb-slide-960x1358").length === 1,
    "the mixed deck defines one portrait page");
  check(namedRule(doc, "gb-slide-960x540").length === 1,
    "the mixed deck defines one landscape page");
  check(/\.slide\s*\+\s*\.slide\s*\{[^}]*break-before\s*:\s*page/i.test(doc),
    "a page break separates slides instead of splitting a slide");
  check(doc.indexOf("break-after:page") === -1 &&
    doc.indexOf("page-break-after:always") === -1,
    "the mixed deck does not force a trailing blank page");
}

function the_source_reads_logical_slide_geometry() {
  const source = readSuite("slides/modules/08_toolbar.js");
  check(source.indexOf("@page{size:960px 540px") === -1,
    "the fixed landscape @page rule is gone");
  check(source.indexOf("GBSlidesPrint") !== -1,
    "the toolbar exposes the print-document builder used by the contract");
  check(source.indexOf('gbSlideStylePixels(style, "width")') !== -1 &&
    source.indexOf('gbSlideStylePixels(style, "height")') !== -1,
    "the print document reads each slide's logical width and height");
  check(source.indexOf("page: ") !== -1,
    "each slide is assigned the named page that matches its own geometry");
}

(async function run() {
  await a_portrait_slide_is_one_portrait_page();
  await a_landscape_slide_is_one_landscape_page();
  await a_mixed_deck_keeps_one_page_per_slide();
  the_source_reads_logical_slide_geometry();
  console.log("PASS issue_3744_slides_print_page_size (" + passed + " checks)");
})().catch(function (error) {
  console.error("FAIL issue_3744_slides_print_page_size");
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
