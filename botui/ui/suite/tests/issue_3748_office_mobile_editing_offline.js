#!/usr/bin/env node
"use strict";

/*
 * #3748 — Docs and Slides on a phone must spend their height on the document,
 * not on wrapped toolbar bands, and the secondary formatting/generation
 * controls must live in a sheet that cannot sit on top of the caret.
 *
 * The live pixel measurement (editing area >=60% of the app, 44px rects, the
 * caret visible above the keyboard) is UAT-only: run it over CDP with
 * Chrome/Firefox and Python. This offline contract pins the shipped markup and
 * the compact CSS that produces that behaviour:
 *
 *   1. Docs and Slides expose their secondary groups behind a native popover
 *      that a single 44px toolbar button opens AND closes;
 *   2. the sheet grows from the bottom edge of the canvas box (anchored to
 *      `.docs-main`/`.slides-main`, not to the viewport or to the toolbar), so
 *      it stays inside a 540x600 split pane and never covers the identity row;
 *   3. the canvas keeps the remaining height (`flex: 1 1 auto`, `min-block-size:
 *      0`) while each toolbar row stays one 44px horizontal strip;
 *   4. while a sheet is open the canvas reserves its height at the scroll end
 *      (`scroll-padding-block-end`), so no control can overlap the caret;
 *   5. ids stay unique and Generate/Apply exist once, with no second inline
 *      submit path.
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

/* The source slice of the element carrying id="<id>", close tag included. */
function elementRange(html, id) {
  const marker = 'id="' + id + '"';
  const at = html.indexOf(marker);
  if (at === -1) return null;
  const openAt = html.lastIndexOf("<", at);
  const tagMatch = /^<([a-zA-Z][\w-]*)/.exec(html.slice(openAt));
  if (!tagMatch) return null;
  const tag = tagMatch[1];
  const openRe = new RegExp("<" + tag + "\\b", "g");
  const closeRe = new RegExp("</" + tag + "\\s*>", "g");
  let depth = 0;
  let cursor = openAt;
  while (cursor < html.length) {
    openRe.lastIndex = cursor;
    closeRe.lastIndex = cursor;
    const open = openRe.exec(html);
    const close = closeRe.exec(html);
    if (!close) return null;
    if (open && open.index < close.index) {
      depth += 1;
      cursor = open.index + open[0].length;
      continue;
    }
    depth -= 1;
    cursor = close.index + close[0].length;
    if (depth === 0) return { start: openAt, end: cursor, source: html.slice(openAt, cursor) };
  }
  return null;
}

function ids(html) {
  const all = [];
  const re = /\sid="([^"]+)"/g;
  let match = re.exec(html);
  while (match) {
    all.push(match[1]);
    match = re.exec(html);
  }
  return all;
}

function uniqueIds(html, label) {
  const all = ids(html);
  const seen = new Set();
  const dupes = [];
  for (const id of all) {
    if (seen.has(id)) dupes.push(id);
    seen.add(id);
  }
  check(dupes.length === 0, label + " has no duplicate ids", dupes);
}

function popoverTargets(html, sheetId) {
  const re = new RegExp('popovertarget="' + sheetId + '"', "g");
  return (html.match(re) || []).length;
}

const docsCss = readCss(path.join(SUITE, "docs/docs-mobile.css"));
const slidesCss = readCss(path.join(SUITE, "slides/slides-mobile.css"));
const slidesBase = readCss(path.join(SUITE, "slides/slides.css"));

const COMPACT = /@container gb-office \(max-width: 760px\) or \(max-height: 480px\)/;
check(COMPACT.test(docsCss), "docs uses container-sized compact rules");
check(COMPACT.test(slidesCss), "slides uses container-sized compact rules");

/* ── 1. markup: one trigger, one named sheet, no duplicated submit ─────── */
for (const entry of [
  { html: DOCS_HTML, name: "docs", sheet: "docsFormatSheet", toggle: "docsFormatToggle" },
  { html: SLIDES_HTML, name: "slides", sheet: "slidesFormatSheet", toggle: "slidesFormatToggle" },
  { html: SLIDES_HTML, name: "slides", sheet: "slidesCreateSheet", toggle: "slidesCreateToggle" },
]) {
  check(popoverTargets(entry.html, entry.sheet) === 1,
    entry.name + " #" + entry.sheet + " has exactly one open/close trigger");
  const toggle = elementRange(entry.html, entry.toggle);
  check(toggle !== null, entry.name + " #" + entry.toggle + " exists");
  if (toggle) {
    check(/class="[^"]*\bbtn-icon\b/.test(toggle.source),
      entry.name + " #" + entry.toggle + " is a normal toolbar button");
    check(/data-i18n-(aria-label|title)=/.test(toggle.source),
      entry.name + " #" + entry.toggle + " is catalogued for assistive tech");
  }
  const sheet = elementRange(entry.html, entry.sheet);
  check(sheet !== null, entry.name + " #" + entry.sheet + " exists");
  if (sheet) {
    check(/\spopover(\s|>)/.test(sheet.source), entry.name + " #" + entry.sheet + " is a native popover");
    check(/role="dialog"/.test(sheet.source), entry.name + " #" + entry.sheet + " is a named dialog");
    check(/aria-label="[^"]+"|data-i18n-aria-label="[^"]+"/.test(sheet.source),
      entry.name + " #" + entry.sheet + " carries an accessible name");
  }
}
uniqueIds(DOCS_HTML, "docs.html");
uniqueIds(SLIDES_HTML, "slides.html");

/* Primary controls stay reachable without opening a sheet. */
for (const id of ["fmtBold", "fmtItalic", "fmtUnderline", "fmtStrike"]) {
  const docsSheet = elementRange(DOCS_HTML, "docsFormatSheet");
  check(!docsSheet || !docsSheet.source.includes('id="' + id + '"'),
    "Docs keeps #" + id + " outside the formatting sheet");
}
for (const id of ["slBoldBtn", "slItalicBtn"]) {
  const slidesSheet = elementRange(SLIDES_HTML, "slidesFormatSheet");
  check(!slidesSheet || !slidesSheet.source.includes('id="' + id + '"'),
    "Slides keeps #" + id + " outside the formatting sheet");
}

/* Secondary formatting and insertion groups live behind the sheet. */
{
  const docsSheet = elementRange(DOCS_HTML, "docsFormatSheet");
  for (const id of ["fmtSuperscript", "fmtAlignLeft", "insertTableBtn", "clearFormatBtn"]) {
    check(docsSheet !== null && docsSheet.source.includes('id="' + id + '"'),
      "Docs puts #" + id + " in the formatting sheet");
  }
  const slidesSheet = elementRange(SLIDES_HTML, "slidesFormatSheet");
  for (const id of ["slAlignLeftBtn", "slidesInsertBtn", "slFontFamily"]) {
    check(slidesSheet !== null && slidesSheet.source.includes('id="' + id + '"'),
      "Slides puts #" + id + " in the formatting sheet");
  }
}

/* Generation controls live in the creation sheet; progress stays outside. */
{
  const create = elementRange(SLIDES_HTML, "slidesCreateSheet");
  for (const id of ["slidesDeckPrompt", "slidesDeckPageCount", "slidesDeckAudience",
    "slidesDeckGenerateBtn", "slidesDeckRefine", "slidesDeckRefineBtn"]) {
    check(create !== null && create.source.includes('id="' + id + '"'),
      "Slides puts #" + id + " in the creation sheet");
  }
  check(create !== null && !create.source.includes('id="slidesDeckPromptStatus"'),
    "Slides shows generation progress outside the creation sheet");
  check((SLIDES_HTML.match(/id="slidesDeckGenerateBtn"/g) || []).length === 1,
    "Slides has exactly one Generate control");
  const generate = elementRange(SLIDES_HTML, "slidesDeckGenerateBtn");
  check(generate !== null && !/\sonclick=/.test(generate.source),
    "Slides Generate has no second inline submit path");
  const refine = elementRange(SLIDES_HTML, "slidesDeckRefineBtn");
  check(refine !== null && !/\sonclick=/.test(refine.source),
    "Slides Apply has no second inline submit path");
}

/* ── 2. the canvas owns the remaining height ───────────────────────────── */
check(DOCS_HTML.indexOf("/suite/docs/docs-mobile.css") > DOCS_HTML.indexOf("/suite/css/suite.css"),
  "docs loads the compact CSS after the app sheet");
check(SLIDES_HTML.indexOf("/suite/slides/slides-mobile.css") > SLIDES_HTML.indexOf("/suite/slides/slides.css"),
  "slides loads the compact CSS after the app sheet");
has(rules(slidesCss, ".slides-deck-prompt-status:empty"), /display:\s*none/,
  "slides hides the empty generation status so it costs no height");

const docsMain = rules(docsCss, "#docs-app .docs-main") || rules(docsCss, ".docs-main");
has(docsMain, /min-block-size:\s*0/, "docs canvas can shrink below content");
has(docsMain, /flex:\s*1 1 auto/, "docs canvas takes the leftover height");
has(docsMain, /anchor-name:\s*--docs-canvas/, "docs canvas is the sheet anchor");

const slidesMain = rules(slidesCss, ".slides-main");
has(slidesMain, /min-block-size:\s*0/, "slides canvas can shrink below content");
has(slidesMain, /flex:\s*1 1 auto/, "slides canvas takes the leftover height");
has(slidesMain, /anchor-name:\s*--slides-canvas/, "slides canvas is the sheet anchor");

const docsRow = rules(docsCss, "#docs-app .docs-toolbar-row");
has(docsRow, /flex-wrap:\s*nowrap/, "docs toolbar row never wraps into a band");
has(docsRow, /overflow-x:\s*auto/, "docs toolbar row scrolls horizontally");
has(docsRow, /min-height:\s*48px/, "docs identity row stays a short strip");

const docsFormat = rules(docsCss, "#docs-app .docs-toolbar-row.docs-toolbar-row-format");
has(docsFormat, /min-height:\s*44px/, "docs format band is one 44px strip");
has(docsFormat, /overflow:\s*visible/, "docs format controls are not clipped");
check(!/anchor-name/.test(docsFormat), "docs no longer anchors the sheet to the toolbar row");

const slidesRow = rules(slidesCss, ".slides-toolbar-row");
has(slidesRow, /flex-wrap:\s*nowrap/, "slides toolbar row never wraps");
has(slidesRow, /min-height:\s*48px/, "slides toolbar row stays a short strip");
has(rules(slidesBase, ".slides-toolbar-row"), /overflow-x:\s*auto/,
  "slides toolbar row is the horizontal scroller");
const slidesFormatRow = rules(slidesCss, ".slides-toolbar-row-format");
has(slidesFormatRow, /min-height:\s*44px/, "slides format band is one 44px strip");
const slidesToolbar = rules(slidesCss, ".slides-toolbar");
check(!/anchor-name/.test(slidesToolbar), "slides no longer anchors the sheet to the toolbar");

/* ── 3. one 44px trigger, a bottom sheet, and caret clearance ──────────── */
function checkSheet(css, name, scope, anchor) {
  const toggle = rules(css, scope + " .gb-command-sheet-toggle");
  has(toggle, /min-width:\s*44px/, name + " sheet trigger keeps a 44px width");
  has(toggle, /min-height:\s*44px/, name + " sheet trigger keeps a 44px height");

  const sheet = rules(css, scope + " .gb-command-sheet:popover-open");
  has(sheet, /position:\s*fixed/, name + " sheet floats above the canvas");
  has(sheet, new RegExp("position-anchor:\\s*" + anchor), name + " sheet is anchored to the canvas box");
  has(sheet, new RegExp("bottom:\\s*anchor\\(" + anchor + " bottom\\)"),
    name + " sheet grows from the canvas bottom edge");
  has(sheet, new RegExp("width:\\s*anchor-size\\(" + anchor + " width\\)"),
    name + " sheet matches the canvas width");
  check(!/top:\s*calc\(anchor/.test(sheet), name + " sheet is not a drop-down under the toolbar");
  has(sheet, /max-block-size:\s*min\(62cqb, calc\(var\(--gb-usable-height/,
    name + " sheet height is bounded by the usable app height");
  has(sheet, /max-block-size:\s*calc\(var\(--gb-usable-height, 85dvh\)/,
    name + " sheet keeps a d vh fallback for browsers without container units");
  has(sheet, /bottom:\s*0;[\s\S]*position-anchor:/,
    name + " sheet keeps a plain bottom fallback before the anchor");
  has(sheet, /overflow-y:\s*auto/, name + " sheet owns its vertical scroll");
  has(sheet, /border-block-end:\s*0/, name + " sheet sits flush on the bottom edge");
  has(sheet, new RegExp("border-radius:\\s*var\\(--id-radius-control"),
    name + " sheet rounds its top corners only");

  const backdrop = rules(css, scope + " .gb-command-sheet::backdrop");
  has(backdrop, /var\(--id-overlay\)/, name + " sheet dims the canvas it covers");

  const hasRule = css.match(new RegExp(name === "docs"
    ? "#docs-app:has\\(\\.gb-command-sheet:popover-open\\) \\.docs-content \\{([^}]*)\\}"
    : "#slides-app:has\\(\\.gb-command-sheet:popover-open\\) :is\\(\\.slides-content, \\.sl-canvas-scroll\\) \\{([^}]*)\\}"));
  check(hasRule !== null, name + " guards the caret while a sheet is open");
  if (hasRule) {
    check(/scroll-padding-block-end:\s*min\(62cqb/.test(hasRule[1]),
      name + " reserves the sheet height at the scroll end", hasRule[1]);
  }

  const body = rules(css, scope + " .gb-command-sheet:popover-open > .gb-command-sheet-body");
  has(body, /display:\s*flex/, name + " sheet body is a flex column");
  has(body, /min-width:\s*0/, name + " sheet body never forces a wider pane");
}

checkSheet(docsCss, "docs", "#docs-app .docs-toolbar", "--docs-canvas");
checkSheet(slidesCss, "slides", "#slides-app .slides-toolbar", "--slides-canvas");

has(rules(docsCss, "#docs-app .docs-toolbar .btn-icon"), /min-height:\s*44px/,
  "docs toolbar buttons keep 44px targets");
has(rules(docsCss, "#docs-app .docs-toolbar .btn-icon"), /min-width:\s*44px/,
  "docs toolbar buttons keep 44px widths");
has(rules(docsCss, "#docs-app .docs-toolbar .gb-command-sheet-body .docs-select"), /min-height:\s*44px/,
  "docs sheet selects keep 44px targets");
has(rules(docsCss, "#docs-app .docs-toolbar .gb-command-sheet-body .docs-color .gb-cp-trigger"),
  /min-height:\s*44px/, "docs sheet colour buttons keep 44px targets");
has(rules(slidesCss, ".slides-toolbar .btn-icon"), /min-height:\s*44px/,
  "slides toolbar buttons keep 44px targets");
has(rules(slidesCss, ".slides-toolbar-row-format .btn-icon"), /height:\s*44px/,
  "slides format buttons keep a 44px box");
has(rules(slidesCss, ".slides-create-sheet .slides-deck-prompt-input"), /min-height:\s*44px/,
  "slides prompt input keeps a 44px target");
has(rules(slidesCss, ".slides-create-sheet .slides-deck-prompt-count"), /min-height:\s*44px/,
  "slides page-count input keeps a 44px target");
has(rules(slidesCss, ".slides-create-sheet .btn-icon"), /min-height:\s*44px/,
  "slides Generate/Apply keep 44px targets");
has(rules(slidesCss, ".slides-format-sheet .sl-select"), /min-height:\s*44px/,
  "slides formatting selects keep 44px targets");

/* ── 4. the app chrome never floats over the document ──────────────────── */
for (const [css, name, selectors] of [
  [docsCss, "docs", [".docs-toolbar", ".docs-status-bar"]],
  [slidesCss, "slides", [".slides-toolbar"]],
]) {
  for (const selector of selectors) {
    const body = rules(css, selector);
    check(!/position:\s*(fixed|absolute)/.test(body),
      name + " " + selector + " stays in the normal flow (no caret overlap)", body);
  }
}

console.log("UAT-ONLY: the 60% editing-height measurement and the visible caret at " +
  "390x844 need a real browser (CDP, Chrome/Firefox + Python; no Playwright/Puppeteer/Selenium).");
console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
