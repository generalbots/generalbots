#!/usr/bin/env node
"use strict";

/*
 * #3748 — Docs and Slides on a phone must spend their height on the document,
 * not on wrapped toolbar bands.
 *
 * The live pixel measurement (editing area >=60% of the app, sheet inside the
 * frame, 44px rects) is UAT-only: run it over CDP with Chrome/Firefox and
 * Python. This offline contract pins the shipped markup and the compact CSS
 * that produced the fix:
 *
 *   1. Docs and Slides wire More/Create to native popovers that are anchored to
 *      their toolbar, so the sheet cannot push the document out of view;
 *   2. the compact container rule keeps each toolbar row on one 44px strip
 *      (nowrap, horizontal scroller) and both apps keep 44px targets;
 *   3. the sheets bound their height by the usable app height and scroll
 *      themselves;
 *   4. Bold/Italic (and Docs Underline/Strikethrough) stay outside the sheet.
 *
 * No server, browser, network or cargo is used.
 * Run: node botui/ui/suite/tests/issue_3748_office_mobile_editing_offline.js
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const DOCS_HTML = fs.readFileSync(path.join(SUITE, "docs/docs.html"), "utf8");
const SLIDES_HTML = fs.readFileSync(path.join(SUITE, "slides/slides.html"), "utf8");

let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL:", label, detail == null ? "" : JSON.stringify(detail));
}

function readCss(file) {
  const source = fs.readFileSync(file, "utf8");
  return source.replace(
    /@import\s+url\(\s*(["']?)([^"')]+)\1\s*\)\s*;/g,
    (_match, _quote, href) => {
      const target = href.split("?")[0];
      const absolute = target.startsWith("/suite/")
        ? path.join(SUITE, target.slice("/suite/".length))
        : path.resolve(path.dirname(file), target);
      return readCss(absolute);
    },
  );
}

function blocks(source) {
  const clean = source.replace(/\/\*[\s\S]*?\*\//g, "");
  const out = [];
  let index = 0;
  while (index < clean.length) {
    const open = clean.indexOf("{", index);
    if (open === -1) break;
    let depth = 1;
    let close = open + 1;
    for (; close < clean.length; close += 1) {
      if (clean[close] === "{") depth += 1;
      else if (clean[close] === "}") {
        depth -= 1;
        if (depth === 0) break;
      }
    }
    out.push({ prelude: clean.slice(index, open).trim(), body: clean.slice(open + 1, close) });
    index = close + 1;
  }
  return out;
}

function norm(text) {
  return String(text).replace(/\s+/g, " ").trim();
}

/* Concatenated bodies of every rule (at any depth) with this exact compound. */
function rules(css, selector) {
  const found = [];
  const walk = (text) => {
    for (const block of blocks(text)) {
      if (block.prelude.charAt(0) === "@") {
        walk(block.body);
        continue;
      }
      if (block.prelude.split(",").some((part) => norm(part) === norm(selector))) {
        found.push(norm(block.body));
      }
    }
  };
  walk(css);
  return found.join(";");
}

function has(body, pattern, label, extra) {
  check(pattern.test(body), label, extra === undefined ? body : extra);
}

const docsCss = readCss(path.join(SUITE, "docs/docs-mobile.css"));
const slidesCss = readCss(path.join(SUITE, "slides/slides-mobile.css"));

/* ── 1. markup wiring ──────────────────────────────────────────────────── */
check(/popovertarget="docsFormatSheet"/.test(DOCS_HTML), "docs markup wires More to its sheet");
check(/id="docsFormatSheet"[^>]*popover/.test(DOCS_HTML), "docs sheet is a native popover");
check(/popovertarget="slidesFormatSheet"/.test(SLIDES_HTML), "slides markup wires More to its sheet");
check(/id="slidesFormatSheet"[^>]*popover/.test(SLIDES_HTML), "slides formatting sheet is a native popover");
check(/popovertarget="slidesCreateSheet"/.test(SLIDES_HTML), "slides markup wires Create to its sheet");
check(/id="slidesCreateSheet"[^>]*popover/.test(SLIDES_HTML), "slides creation sheet is a native popover");
for (const id of ["fmtBold", "fmtItalic", "fmtUnderline", "fmtStrike"]) {
  check(new RegExp('id="' + id + '"').test(DOCS_HTML), "Docs keeps #" + id + " outside the sheet");
}
for (const id of ["slBoldBtn", "slItalicBtn"]) {
  check(new RegExp('id="' + id + '"').test(SLIDES_HTML), "Slides keeps #" + id + " outside the sheet");
}

/* ── 2. compact toolbar: one 44px strip, anchored sheets ───────────────── */
check(/@container gb-office \(max-width: 760px\) or \(max-height: 480px\)/.test(docsCss),
  "docs uses container-sized compact rules");
check(/@container gb-office \(max-width: 760px\) or \(max-height: 480px\)/.test(slidesCss),
  "slides uses container-sized compact rules");

const docsRow = rules(docsCss, "#docs-app .docs-toolbar-row");
has(docsRow, /flex-wrap:\s*nowrap/, "docs toolbar row never wraps into a band");
has(docsRow, /overflow-x:\s*auto/, "docs toolbar row scrolls horizontally");
has(docsRow, /overflow-y:\s*hidden/, "docs toolbar row never becomes a vertical scroller");
has(docsRow, /min-height:\s*48px/, "docs identity row stays a short strip");

const docsFormat = rules(docsCss, "#docs-app .docs-toolbar-row.docs-toolbar-row-format");
has(docsFormat, /min-height:\s*44px/, "docs format band is one 44px strip");
has(docsFormat, /anchor-name:\s*--docs-format-row/, "docs sheet is anchored to the toolbar row");
has(docsFormat, /overflow:\s*visible/, "docs format controls are not clipped");

const docsButtons = rules(docsCss, "#docs-app .docs-toolbar .btn-icon");
has(docsButtons, /min-height:\s*44px/, "docs toolbar buttons keep 44px targets");
has(docsButtons, /min-width:\s*44px/, "docs toolbar buttons keep 44px widths");

const slidesToolbar = rules(slidesCss, ".slides-toolbar");
has(slidesToolbar, /anchor-name:\s*--slides-toolbar/, "slides sheets are anchored to their toolbar");
const slidesBase = readCss(path.join(SUITE, "slides/slides.css"));
const slidesBaseRow = rules(slidesBase, ".slides-toolbar-row");
has(slidesBaseRow, /overflow-x:\s*auto/, "slides toolbar row is the horizontal scroller", slidesBaseRow);
const slidesRow = rules(slidesCss, ".slides-toolbar-row");
has(slidesRow, /flex-wrap:\s*nowrap/, "slides toolbar row never wraps");
has(slidesRow, /min-height:\s*48px/, "slides toolbar row stays a short strip");
const slidesFormat = rules(slidesCss, ".slides-toolbar-row-format");
has(slidesFormat, /min-height:\s*44px/, "slides format band is one 44px strip");
const slidesButtons = rules(slidesCss, ".slides-toolbar .btn-icon");
has(slidesButtons, /min-height:\s*44px/, "slides toolbar buttons keep 44px targets");
has(slidesButtons, /width:\s*44px/, "slides toolbar buttons keep a 44px box");

/* ── 3. sheets stay bounded and scroll themselves ──────────────────────── */
check(/max-height: calc\(var\(--gb-usable-height/.test(docsCss),
  "docs sheet is bounded by the usable app height");
check(/max-height: calc\(var\(--gb-usable-height/.test(slidesCss),
  "slides sheet is bounded by the usable app height");
check(/overflow-y:\s*auto/.test(docsCss), "docs sheet owns its vertical scroll");
check(/overflow-y:\s*auto/.test(slidesCss), "slides sheet owns its vertical scroll");
check(/min-height: 44px/.test(docsCss) && /min-height: 44px/.test(slidesCss),
  "both apps keep 44px targets in compact mode");

console.log("SKIP issue_3748_office_mobile_editing_offline: live editing-area geometry is " +
  "UAT-only; run it over CDP with Chrome/Firefox + Python (no Playwright/Puppeteer/Selenium).");
console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
