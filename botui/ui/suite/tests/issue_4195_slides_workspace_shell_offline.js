#!/usr/bin/env node
"use strict";

/*
 * #4195 — Slides workspace shell: compact document bar, editable title with
 * destination/save/collab state, grouped responsive command row, sheets as
 * closed-by-default popovers, local-only chrome kept off the slide, and
 * accessible focus/touch targets without losing existing ids or contracts.
 *
 * Offline regression: reads the shipped HTML/CSS/JS and locale catalogs only.
 * Run: node botui/ui/suite/tests/issue_4195_slides_workspace_shell_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const SLIDES = path.join(SUITE, "slides");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const html = fs.readFileSync(path.join(SLIDES, "slides.html"), "utf8");
const css = fs.readFileSync(path.join(SLIDES, "slides.css"), "utf8");
const mobile = fs.readFileSync(path.join(SLIDES, "slides-mobile.css"), "utf8");
const sidebar = fs.readFileSync(path.join(SLIDES, "slides-sidebar.css"), "utf8");
const adapter = fs.readFileSync(path.join(SLIDES, "modules/08_toolbar_overflow.js"), "utf8");
const deckPrompt = fs.readFileSync(path.join(SLIDES, "modules/86_deck_prompt.js"), "utf8");
const sharedOverflow = fs.readFileSync(path.join(SUITE, "js/toolbar-overflow.js"), "utf8");

let passed = 0;
function check(condition, label, detail) {
  assert.ok(condition, label + (detail === undefined ? "" : " — " + JSON.stringify(detail)));
  passed += 1;
}

function stripComments(source) {
  return source.replace(/\/\*[\s\S]*?\*\//g, "");
}

function count(source, pattern) {
  const found = source.match(pattern);
  return found ? found.length : 0;
}

function tagWithId(source, id) {
  const match = source.match(new RegExp("<[a-z][^>]*\\bid=\"" + id + "\"[^>]*>", "i"));
  return match ? match[0] : "";
}

function elementRange(source, id) {
  const marker = 'id="' + id + '"';
  const at = source.indexOf(marker);
  if (at === -1) return null;
  const openAt = source.lastIndexOf("<", at);
  const tagMatch = /^<([a-zA-Z][\w-]*)/.exec(source.slice(openAt));
  if (!tagMatch) return null;
  const tag = tagMatch[1];
  const openRe = new RegExp("<" + tag + "\\b", "g");
  const closeRe = new RegExp("</" + tag + "\\s*>", "g");
  let depth = 0;
  let cursor = openAt;
  while (cursor < source.length) {
    openRe.lastIndex = cursor;
    closeRe.lastIndex = cursor;
    const open = openRe.exec(source);
    const close = closeRe.exec(source);
    if (!close) return null;
    if (open && open.index < close.index) {
      depth += 1;
      cursor = open.index + open[0].length;
      continue;
    }
    depth -= 1;
    cursor = close.index + close[0].length;
    if (depth === 0) return { start: openAt, end: cursor, source: source.slice(openAt, cursor) };
  }
  return null;
}

/* ── 1. document bar and shell markup ─────────────────────────────────── */
const docStart = html.indexOf('<div class="slides-document-bar"');
const rowStart = html.indexOf('<div class="slides-toolbar-row slides-toolbar-row-main"');
const mainStart = html.indexOf('<div class="slides-main"');
check(count(html, /class="slides-document-bar"/g) === 1, "one compact document bar");
check(docStart > -1 && rowStart > docStart && mainStart > rowStart,
  "document bar precedes the grouped command row and the slide body");
const docBar = html.slice(docStart, rowStart);
for (const id of ["slidesFileBtn", "presTitle", "slidesDestination", "slidesSaveState",
  "slidesCollabState", "slidesUndoBtn", "slidesRedoBtn", "shareBtn", "slidesPresentBtn"]) {
  check(docBar.includes('id="' + id + '"'), "document bar owns #" + id);
}
check((docBar.match(/\bbtn-primary\b/g) || []).length === 1,
  "only Present is a primary accent action in the document bar");
check(docBar.includes('id="slidesPresentBtn"') &&
  tagWithId(docBar, "slidesPresentBtn").includes('hx-post="/api/slides/presenter/start"'),
  "Present uses the existing presenter-start contract");

const titleTag = tagWithId(html, "presTitle");
check(/^<input\b/.test(titleTag), "#presTitle is a real editable name field");
check(titleTag.includes('class="slides-title-input"') &&
  titleTag.includes('data-i18n-aria-label="label-name"') &&
  /<label[^>]*\bfor="presTitle"[^>]*data-i18n="label-name"/.test(html),
  "title has a visible-label binding and accessible name");
const fileButton = tagWithId(html, "slidesFileBtn");
check(fileButton.includes('aria-controls="slides-sidebar"') &&
  fileButton.includes('data-i18n-aria-label="gb-intake-file"'),
  "File button names the sidebar Files target");

const destinationTag = tagWithId(html, "slidesDestination");
const saveStateTag = tagWithId(html, "slidesSaveState");
const collabTag = tagWithId(html, "slidesCollabState");
check(destinationTag.includes('data-i18n-title="slides-outline-local-only"'),
  "destination has a catalogued state label");
check(/role="status"/.test(saveStateTag) && /aria-live="polite"/.test(saveStateTag),
  "save state is a polite live region");
for (const state of ["local", "saving", "saved", "offline", "failed"]) {
  check(html.includes('data-state-label="' + state + '"'),
    "save state renders the " + state + " label");
}
check(/role="status"/.test(collabTag) && /aria-live="polite"/.test(collabTag) &&
  collabTag.includes('data-i18n-title="status-online"'),
  "collaboration state is a distinct polite live region");

const ids = Array.from(html.matchAll(/\sid="([^"]+)"/g), (match) => match[1]);
const idCounts = Object.create(null);
ids.forEach((id) => { idCounts[id] = (idCounts[id] || 0) + 1; });
const duplicates = Object.keys(idCounts).filter((id) => idCounts[id] > 1);
check(duplicates.length === 0, "slides.html keeps unique ids", duplicates);
const requiredIds = [
  "presTitle", "slidesUndoBtn", "slidesRedoBtn", "newSlideBtn", "notesBtn",
  "backgroundBtn", "transitionBtn", "animationBtn", "themeBtn", "slMastersBtn",
  "exportBtn", "slidesSavePptxBtn", "presenterBtn", "slDeliveryConsoleBtn",
  "slDeliveryToolsBtn", "slAnalyticsConsoleBtn", "slAnalyticsToolsBtn", "slChartsBtn",
  "sorterBtn", "slidesCreateToggle", "slidesCreateSheet", "slidesDeckPrompt",
  "slidesDeckPageCount", "slidesDeckAudience", "slidesDeckGenerateBtn", "slidesDeckRefine",
  "slidesDeckRefineBtn", "slidesDeckPromptStatus", "slidesFormatToggle", "slidesFormatSheet",
  "slBoldBtn", "slItalicBtn", "slAlignLeftBtn", "slAlignCenterBtn", "slAlignRightBtn",
  "slFontFamily", "slFontSize", "slTextColor", "slFillColor", "rotationInput",
  "resetRotationBtn", "slidesInsertBtn", "slTableMediaBtn", "slObjectModelBtn",
  "slZoomFitBtn", "slZoomOutBtn", "slZoomPct", "slZoomInBtn", "slDeleteBtn",
  "collaborators", "followBtn", "activityBtn", "versionsBtn", "commentsBtn", "shareBtn",
  "slides-sidebar", "sidebar-thumbs", "slides-sidebar-files", "slides-content",
  "officeSaveStatus", "slides-modal-container", "slides-tools-status"
];
for (const id of requiredIds) {
  check(idCounts[id] === 1, "existing id #" + id + " is preserved once");
}
check(!html.includes("slidesOverflowCommands"), "no hidden duplicate command source remains");
check(!html.includes("sl-canvas-scroll"), "the shell still has no canvas host at script time");

/* ── 2. grouped responsive command row ─────────────────────────────────── */
const leftAt = html.indexOf('<div class="toolbar-left"', rowStart);
const centerAt = html.indexOf('<div class="toolbar-center"', rowStart);
const rightAt = html.indexOf('<div class="toolbar-right"', rowStart);
check(rowStart < leftAt && leftAt < centerAt && centerAt < rightAt,
  "toolbar-left/center/right contracts stay in order inside the main row");
check(count(html, /class="toolbar-group slides-command-group"/g) >= 6,
  "commands are grouped into work sections");
const groupTags = html.match(/<div class="toolbar-group slides-command-group"[^>]*>/g) || [];
check(groupTags.length > 0 && groupTags.every((tag) =>
  /role="group"/.test(tag) && /data-i18n-aria-label="[^"]+"/.test(tag) && /data-group="[^"]+"/.test(tag)),
  "every command group has a labelled role and stable group id");
const commandsRegion = html.slice(rowStart, rightAt);
for (const id of ["newSlideBtn", "slMastersBtn", "notesBtn", "slBoldBtn", "slItalicBtn",
  "slidesFormatToggle", "themeBtn", "backgroundBtn", "transitionBtn", "animationBtn",
  "slChartsBtn", "slZoomFitBtn", "slZoomOutBtn", "slZoomInBtn", "slDeleteBtn",
  "versionsBtn", "commentsBtn", "sorterBtn", "activityBtn", "slidesSavePptxBtn",
  "exportBtn", "presenterBtn", "slDeliveryConsoleBtn", "slDeliveryToolsBtn",
  "slAnalyticsConsoleBtn", "slAnalyticsToolsBtn"]) {
  check(commandsRegion.includes('id="' + id + '"'),
    "#" + id + " lives in the responsive command row");
}
check(html.slice(rightAt).includes('id="slidesCreateToggle"') &&
  html.slice(rightAt).includes('id="collaborators"') &&
  html.slice(rightAt).includes('id="followBtn"'),
  "toolbar-right keeps creation, presence and follow controls");

/* ── 3. sheets: closed by default, one trigger each, accessible ─────────── */
for (const pair of [
  { sheet: "slidesCreateSheet", toggle: "slidesCreateToggle" },
  { sheet: "slidesFormatSheet", toggle: "slidesFormatToggle" }
]) {
  check(count(html, new RegExp('popovertarget="' + pair.sheet + '"', "g")) === 1,
    "#" + pair.sheet + " has one toggle");
  const toggle = elementRange(html, pair.toggle);
  check(toggle !== null && /\bbtn-icon\b/.test(toggle.source) &&
    /data-i18n-(aria-label|title)=/.test(toggle.source) &&
    toggle.source.includes('aria-controls="' + pair.sheet + '"') &&
    toggle.source.includes('aria-expanded="false"'),
    "#" + pair.toggle + " is a 44px-capable labelled toggle with state");
  const sheet = elementRange(html, pair.sheet);
  check(sheet !== null && /\spopover(\s|>)/.test(sheet.source) &&
    /role="dialog"/.test(sheet.source) &&
    /aria-label="[^"]+"|data-i18n-aria-label="[^"]+"/.test(sheet.source),
    "#" + pair.sheet + " is a named native popover dialog");
}
const createSheet = elementRange(html, "slidesCreateSheet");
for (const id of ["slidesDeckPrompt", "slidesDeckPageCount", "slidesDeckAudience",
  "slidesDeckGenerateBtn", "slidesDeckRefine", "slidesDeckRefineBtn"]) {
  check(createSheet !== null && createSheet.source.includes('id="' + id + '"'),
    "creation sheet owns #" + id);
}
check(createSheet !== null && !createSheet.source.includes('id="slidesDeckPromptStatus"') &&
  tagWithId(html, "slidesDeckPromptStatus").includes('role="status"') &&
  tagWithId(html, "slidesDeckPromptStatus").includes('aria-live="polite"'),
  "generation status stays outside the creation sheet");
const formatSheet = elementRange(html, "slidesFormatSheet");
for (const id of ["slAlignLeftBtn", "slidesInsertBtn", "slFontFamily", "slFontSize",
  "slTextColor", "slFillColor", "rotationInput"]) {
  check(formatSheet !== null && formatSheet.source.includes('id="' + id + '"'),
    "format sheet owns #" + id);
}
for (const id of ["slBoldBtn", "slItalicBtn"]) {
  check(!formatSheet || !formatSheet.source.includes('id="' + id + '"'),
    "#" + id + " stays outside the formatting sheet");
}

/* ── 4. CSS: token-only shell, hidden duplicates, compact contracts ────── */
const baseCss = stripComments(css);
const mobileCss = stripComments(mobile);
const sidebarCss = stripComments(sidebar);
for (const [name, source] of [["slides.css", baseCss], ["slides-mobile.css", mobileCss],
  ["slides-sidebar.css", sidebarCss]]) {
  check(!/#[0-9a-f]{3,8}\b/i.test(source), name + " adds no hex colours");
  check(!/rgba?\(/i.test(source), name + " adds no rgb colours");
}
check(/\.slides-document-bar\s*\{[^}]*var\(--id-surface-solid\)/.test(baseCss),
  "document bar uses identity surface tokens");
check(/\.slides-present-btn\s*\{[^}]*background:\s*var\(--id-accent\)/.test(baseCss) &&
  /\.slides-present-btn\s*\{[^}]*color:\s*var\(--id-on-accent\)/.test(baseCss),
  "Present is the single accent action using identity tokens");
check(/\.slides-save-state\[data-state="saved"\][^{]*\{[^}]*var\(--id-success-text\)/.test(baseCss) &&
  /\.slides-save-state\[data-state="failed"\]\s*\{[^}]*var\(--id-danger-text\)/.test(baseCss),
  "save state tones use success/danger tokens");
check(/\.slides-toolbar \.gb-command-sheet-toggle\s*\{[^}]*display:\s*inline-flex/.test(baseCss),
  "sheet toggles are visible on desktop");
check(/#slides-app \.slides-toolbar > \.gb-command-sheet:popover-open\s*\{[^}]*position:\s*fixed/.test(baseCss) &&
  /#slides-app \.slides-toolbar > \.gb-command-sheet:popover-open\s*\{[^}]*var\(--id-surface-solid\)/.test(baseCss),
  "desktop sheets open as token popovers");
check(!/display:\s*contents/.test(mobileCss),
  "compact CSS no longer flattens sheets on desktop");
check(!/#slides-app \.gb-command-sheet-toggle\s*\{\s*display:\s*none/.test(mobileCss),
  "compact CSS no longer hides the sheet toggles globally");
check(/\.sl-view-header\s*,\s*\.sl-status-bar\s*\{[^}]*display:\s*none\s*!important/.test(baseCss),
  "duplicated server view header/status bar are hidden via CSS");
check(/\.sl-canvas-container\s*,\s*\.sl-canvas-scroll\s*\{[^}]*background:\s*var\(--id-fill\)\s*!important/.test(baseCss),
  "canvas stage uses the token fill instead of the server navy inline style");
check(/\.sl-canvas \.sl-om-local-badge\s*,\s*\.sl-canvas \.sl-diag-local-badge\s*\{[^}]*display:\s*none\s*!important/.test(baseCss),
  "local-only canvas badges are hidden inside slide bounds");
check(!/\.sl-om-dialog[^{]*\{[^}]*display:\s*none/.test(baseCss),
  "dialog local-only badges stay visible");

check(/@container gb-office \(max-width: 760px\) or \(max-height: 480px\)/.test(mobileCss),
  "compact container contract is preserved");
for (const pattern of [
  /position-anchor:\s*--slides-canvas/,
  /bottom:\s*anchor\(--slides-canvas bottom\)/,
  /width:\s*anchor-size\(--slides-canvas width\)/,
  /scroll-padding-block-end:\s*min\(62cqb/
]) {
  check(pattern.test(mobileCss), "compact sheet anchor/caret rule is preserved");
}
check(/\.slides-document-bar\s*\{[^}]*min-height:\s*48px/.test(mobileCss) &&
  /\.slides-doc-btn\s*\{[^}]*min-height:\s*44px/.test(mobileCss) &&
  /\.slides-doc-btn-label\s*,\s*\.slides-present-label\s*\{\s*display:\s*none/.test(mobileCss),
  "compact document bar hides labels and keeps 44px action targets");
check(/\.slides-toolbar \.btn-icon,\s*\.slides-toolbar \.gb-cp-trigger,\s*\.slides-toolbar-row-format \.btn-icon\s*\{[^}]*min-height:\s*44px/.test(mobileCss),
  "compact toolbar buttons keep 44px targets");
check(/\.slides-toolbar-row-format\s*\{[^}]*min-height:\s*44px/.test(mobileCss) &&
  /\.slides-toolbar-row\s*\{[^}]*min-height:\s*48px/.test(mobileCss),
  "compact row heights stay one short strip");

check(/\.slides-toolbar \.toolbar-right\s*\{[^}]*overflow-y:\s*hidden/.test(baseCss),
  "legacy #3880 toolbar clipping regex is preserved");
check(/\.slides-toolbar-row\s*\{[^}]*overflow-x:\s*auto/.test(baseCss),
  "legacy #3748 horizontal row contract is preserved");
check(/\.toolbar-overflow-btn\s*\{\s*min-width:\s*44px;\s*min-height:\s*44px;/.test(baseCss) &&
  /\.toolbar-overflow-menu \.tb-overflow-item\s*\{[^}]*min-height:\s*44px;/.test(baseCss),
  "legacy #3659 44px overflow targets are preserved");
check(baseCss.includes(".slides-main.sidebar-open > .slides-sidebar { transform: translateY(0); }") &&
  baseCss.includes("height: min(62vh, 420px)") &&
  baseCss.includes("var(--gb-vv-bottom, 0px)") &&
  baseCss.includes(".sl-element { touch-action: none; }"),
  "legacy #2515 mobile drawer/handle contracts are preserved");

check(/resize:\s*horizontal/.test(sidebarCss) &&
  /min-width:\s*160px/.test(sidebarCss) && /max-width:\s*340px/.test(sidebarCss),
  "filmstrip is resizable within bounded widths on desktop");
check(/#slides-app #sidebar-thumbs \.sl-thumb\s*\{[^}]*var\(--id-surface-solid\)\s*!important/.test(sidebarCss) &&
  /#slides-app #sidebar-thumbs \.sl-thumb\.active\s*\{[^}]*var\(--id-accent\)\s*!important/.test(sidebarCss) &&
  /#slides-app #sidebar-thumbs \.sl-thumb\.is-selected\s*\{[^}]*var\(--id-focus\)/.test(sidebarCss) &&
  /#slides-app #sidebar-thumbs \.sl-thumb:focus-visible\s*\{[^}]*var\(--id-focus\)/.test(sidebarCss),
  "thumbnail numbers, active/selected and focus states use identity tokens");
check(baseCss.includes("var(--id-focus)") && sidebarCss.includes("var(--id-focus)"),
  "shell and filmstrip expose focus-visible rings via the focus token");

/* ── 5. adapter behaviour: files, state, collab, sheets, overflow search ── */
for (const needle of [
  'roots: ".slides-toolbar-row, .slides-toolbar .toolbar-center"',
  'moreKey: "slides-overflow-more"',
  "window.slidesInitToolbarOverflow = init",
  'typeof document.getElementById === "function"',
  "slidesFileBtn", "openFiles", '[data-sidebar-tab="files"]', "sidebar-open",
  "slidesSaveState", "deriveSaveState", "isSaveUrl", "htmx:beforeRequest",
  "htmx:afterRequest", "GBSlidesClose", "notPersisted",
  "slidesDestination", "docs-saved-to-drive", "slides-outline-local-only",
  "slidesCollabState", "GBCollab", "isConnected", "status-online", "status-offline",
  "slidesCreateToggle", "slidesFormatToggle", "isSheetOpen", ":popover-open",
  "aria-expanded", "tb-overflow-search", "filterMenu", "action-search"
]) {
  check(adapter.includes(needle), "adapter carries " + needle);
}
check(sharedOverflow.includes('case "Escape"') &&
  sharedOverflow.includes("closeMenu(menu, true)") &&
  sharedOverflow.includes("focusEntry(menu, 0)"),
  "shared overflow menu keeps keyboard navigation, Escape and focus return");
check(deckPrompt.includes("/api/slides/generate") &&
  deckPrompt.includes("/api/slides/refine") && deckPrompt.includes("identity") &&
  deckPrompt.includes("aria-busy") && deckPrompt.includes('"data-state"') &&
  deckPrompt.includes("bindEnter") && !/\sonclick=/.test(deckPrompt),
  "deck prompt keeps its transport contracts and gains busy/error/Enter handling");

const sharedAt = html.indexOf("/suite/js/toolbar-overflow.js");
const adapterAt = html.indexOf("/suite/slides/modules/08_toolbar_overflow.js");
check(sharedAt > -1 && adapterAt > sharedAt, "shared overflow loads before the Slides adapter");
check(html.indexOf("/suite/slides/slides-mobile.css") > html.indexOf("/suite/slides/slides.css"),
  "compact styles still load after the base sheet");

/* ── 6. every i18n key in the shell exists in all ten locales ──────────── */
const keys = new Set(Array.from(html.matchAll(/data-i18n[a-z-]*="([^"]+)"/g), (match) => match[1]));
const missing = [];
for (const locale of LOCALES) {
  const dir = path.join(ROOT, "botlib/locales", locale);
  const catalog = fs.readdirSync(dir)
    .filter((file) => file.endsWith(".ftl"))
    .map((file) => fs.readFileSync(path.join(dir, file), "utf8"))
    .join("\n");
  for (const key of keys) {
    if (!new RegExp("^" + key + "\\s*=", "m").test(catalog)) missing.push(locale + ":" + key);
  }
}
check(missing.length === 0, "all shell catalog keys exist in every locale", missing);

console.log("issue_4195_slides_workspace_shell_offline: " + passed + " checks passed");
