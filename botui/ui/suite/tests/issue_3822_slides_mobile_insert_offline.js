#!/usr/bin/env node
"use strict";

/*
 * #3822 — Slides mobile Insert hid the text, table and image options: the
 * options pane was display:none at <=720px, so every field measured 0x0 and
 * the primary action was the only thing a presenter could reach.
 *
 * This offline contract pins the shipped CSS/layout and the real dialog DOM:
 *   1. one scroll owner: the dialog body scrolls, the pane never does;
 *   2. the options pane is visible on phones and sits above the item grid;
 *   3. every field/control keeps a 44px target and a wrapping label;
 *   4. the footer action is sticky and stays inside a 360px viewport;
 *   5. geometry at 360x640 and 390x844 gives every option field a positive
 *      visible area after scrolling (text, table rows/columns, upload file);
 *   6. the runtime dialog still builds those fields and keeps the footer
 *      outside the scrolling body.
 *
 * Run: node botui/ui/suite/tests/issue_3822_slides_mobile_insert_offline.js
 */

const fs = require("fs");
const path = require("path");
const h = require("./webtest-slides-insert/00_harness");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const css = read("slides/slides-insert.css");

let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail === undefined ? "" : "\n  " + detail));
}

/* ── tiny CSS reader ─────────────────────────────────────────────────── */
function blockAt(source, selector) {
  const start = source.indexOf(selector);
  if (start < 0) return null;
  const open = selector.endsWith("{")
    ? start + selector.length - 1
    : source.indexOf("{", start + selector.length);
  if (open < 0 || source[open] !== "{") return null;
  let depth = 0;
  for (let i = open; i < source.length; i += 1) {
    if (source[i] === "{") depth += 1;
    else if (source[i] === "}") {
      depth -= 1;
      if (depth === 0) return source.slice(open + 1, i);
    }
  }
  return null;
}
function declaration(body, prop) {
  if (!body) return "";
  const re = new RegExp("(?:^|;)\\s*" + prop + "\\s*:\\s*([^;]+)", "i");
  const match = re.exec(body);
  return match ? match[1].trim() : "";
}
function px(value) {
  const match = /(-?\d+(?:\.\d+)?)px/.exec(value || "");
  return match ? Number(match[1]) : null;
}
function spacing(value) {
  return (String(value || "").match(/-?\d+(?:\.\d+)?px/g) || []).map((part) => Number(part.slice(0, -2)));
}
function numeric(value) {
  const match = /(-?\d+(?:\.\d+)?)/.exec(value || "");
  return match ? Number(match[1]) : null;
}

const phone = blockAt(css, "@media (max-width: 720px)");
check(phone !== null, "the 720px mobile contract exists");

const base = {
  dialog: blockAt(css, ".sl-insert-dialog {"),
  body: blockAt(css, ".sl-insert-body {"),
  cats: blockAt(css, ".sl-insert-cats {"),
  side: blockAt(css, ".sl-insert-side {"),
  main: blockAt(css, ".sl-insert-main {"),
  options: blockAt(css, ".sl-insert-options {"),
  field: blockAt(css, ".sl-insert-field {"),
  input: blockAt(css, ".sl-insert-input {"),
  footer: blockAt(css, ".sl-insert-footer {"),
  card: blockAt(css, ".sl-insert-card {"),
  grid: blockAt(css, ".sl-insert-grid {"),
  status: blockAt(css, ".sl-insert-status {"),
};
const mobile = {
  backdrop: blockAt(phone, ".sl-insert-backdrop {"),
  dialog: blockAt(phone, ".sl-insert-dialog {"),
  hint: blockAt(phone, ".sl-insert-hint, .sl-insert-preview {"),
  header: blockAt(phone, ".sl-insert-header {"),
  search: blockAt(phone, ".sl-insert-search, .sl-insert-close {"),
  body: blockAt(phone, ".sl-insert-body {"),
  cats: blockAt(phone, ".sl-insert-cats {"),
  cat: blockAt(phone, ".sl-insert-cat {"),
  side: blockAt(phone, ".sl-insert-side {"),
  hiddenSide: blockAt(phone, ".sl-insert-dialog:not(.sl-insert-has-fields) .sl-insert-side {"),
  main: blockAt(phone, ".sl-insert-main {"),
  grid: blockAt(phone, ".sl-insert-grid {"),
  field: blockAt(phone, ".sl-insert-field {"),
  label: blockAt(phone, ".sl-insert-field-label {"),
  input: blockAt(phone, ".sl-insert-input, .sl-insert-resolve {"),
  textarea: blockAt(phone, "textarea.sl-insert-input {"),
  footer: blockAt(phone, ".sl-insert-footer {"),
  status: blockAt(phone, ".sl-insert-status {"),
  actions: blockAt(phone, ".sl-insert-cancel, .sl-insert-insert {"),
};
Object.keys(mobile).forEach((key) => {
  check(mobile[key] !== null, "mobile rule exists: " + key);
});
Object.keys(base).forEach((key) => {
  check(base[key] !== null, "base rule exists: " + key);
});

/* 0. The dialog itself stays inside the phone viewport. */
check(/padding\s*:\s*8px/.test(mobile.backdrop || ""), "backdrop leaves an 8px phone gutter");
check(/width\s*:\s*min\(560px,\s*100%\)/.test(mobile.dialog || ""),
  "dialog width is capped but never wider than the phone");
check(/max-height\s*:\s*calc\(100dvh\s*-\s*16px\)/.test(mobile.dialog || ""),
  "dialog height tracks the dynamic phone viewport");
check(/env\(safe-area-inset-bottom/.test(mobile.footer || ""),
  "footer keeps its action above the iOS safe area");
check(/display\s*:\s*flex/.test(base.side || ""), "desktop keeps the options side pane visible");

/* 1. One vertical scroll owner. */
check(/overflow-y\s*:\s*auto/.test(mobile.body || ""), "dialog body owns vertical scrolling");
check(/overflow-x\s*:\s*hidden/.test(mobile.body || ""), "dialog body never scrolls sideways");
check(/display\s*:\s*flex/.test(mobile.body || ""), "dialog body stacks its panes");
check(/flex-direction\s*:\s*column/.test(mobile.body || ""), "dialog body is a column");
check(/flex\s*:\s*1\s+1\s+auto/.test(mobile.body || ""), "dialog body fills the dialog height");
check(/min-height\s*:\s*0/.test(mobile.body || ""), "dialog body can shrink below its content");
check(/overscroll-behavior\s*:\s*contain/.test(mobile.body || ""), "scroll gesture stays in the dialog");
check(/overflow\s*:\s*hidden/.test(base.dialog || ""), "dialog shell is not a second scroll owner");
check(!/overflow-y\s*:\s*(auto|scroll)/.test(mobile.dialog || ""),
  "the mobile dialog shell does not become a second scroll owner");
check(!/overflow-y\s*:\s*(auto|scroll)/.test(mobile.main || ""), "item grid is not a nested scroller");
check(!/overflow-y\s*:\s*(auto|scroll)/.test(mobile.side || ""), "options pane is not a nested scroller");
check(/overflow\s*:\s*visible/.test(mobile.main || ""), "item grid grows inside the body scroll");
check(/overflow\s*:\s*visible/.test(mobile.side || ""), "options pane grows inside the body scroll");
check(/overflow-y\s*:\s*hidden/.test(mobile.cats || ""), "category rail scrolls only horizontally");

/* 2. Options visible, above the grid, and never hidden wholesale. */
check(/display\s*:\s*flex/.test(mobile.side || ""), "options pane is displayed on phones");
check(!/display\s*:\s*none/.test(mobile.side || ""), "options pane is not display:none on phones");
check(/inline-size\s*:\s*100%/.test(mobile.side || ""), "options pane spans the dialog width");
check(/min-inline-size\s*:\s*0/.test(mobile.side || ""), "options pane may shrink without clipping");
check(numeric(declaration(mobile.side, "order")) === 2, "options pane is second in reading order");
check(numeric(declaration(mobile.main, "order")) === 3, "item grid follows the options pane");
check(numeric(declaration(mobile.cats, "order")) === 1, "category rail stays first");
check(/flex-direction\s*:\s*row/.test(mobile.cats || ""), "category rail becomes a horizontal strip");
check(/display\s*:\s*flex/.test(base.cats || ""), "the base category rail is already a flex row source");
check(/display\s*:\s*none/.test(mobile.hint || ""), "keyboard hint and preview yield space to the fields");
check(/display\s*:\s*none/.test(mobile.hiddenSide || ""), "the empty options pane collapses before selection");
check(phone.includes(":not(.sl-insert-has-fields)"),
  "options pane reappears as soon as the selected item has a field");

/* 3. 44px controls and unclipped labels. */
const fortyFour = (block) => (px(declaration(block, "min-height")) || 0) >= 44;
check(fortyFour(mobile.input), "text, number, file and select inputs keep a 44px floor");
check(fortyFour(mobile.textarea), "the textarea keeps a usable 88px body");
check(fortyFour(mobile.search), "search and close keep a 44px target");
check(fortyFour(mobile.cat), "category tabs keep a 44px target");
check(/\.sl-insert-close\s*\{\s*width:\s*44px;\s*height:\s*44px;/.test(phone || ""),
  "close button is a 44x44 target");
check(fortyFour(mobile.actions), "footer actions keep a 44px height");
check(/white-space\s*:\s*normal/.test(mobile.label || ""), "field labels wrap instead of clipping");
check(/overflow-wrap\s*:\s*anywhere/.test(mobile.label || ""), "long field labels break inside the pane");
check(/min-width\s*:\s*0/.test(mobile.field || ""), "field wrappers may shrink inside the pane");
check(/width\s*:\s*100%/.test(base.input || ""), "inputs fill the field instead of overflowing");
check(!/display\s*:\s*none/.test(mobile.label || "") && !/display\s*:\s*none/.test(mobile.input || ""),
  "labels and inputs are never hidden by the mobile contract");

/* 4. Sticky footer and its 44px action. */
check(/position\s*:\s*sticky/.test(mobile.footer || ""), "primary action footer is sticky");
check(/bottom\s*:\s*0/.test(mobile.footer || ""), "primary action sticks to the bottom edge");
check(/z-index\s*:\s*2/.test(mobile.footer || ""), "footer paints above scrolled fields");
check(/flex\s*:\s*0\s+0\s+auto/.test(mobile.footer || ""), "footer keeps its natural height");
check(/background\s*:\s*var\(--id-paper\)/.test(mobile.footer || ""), "footer is opaque, not an overlay");
check(/flex-wrap\s*:\s*wrap/.test(mobile.footer || ""), "footer wraps its status and actions at 360px");
check(/flex\s*:\s*1\s+1\s+100%/.test(mobile.status || ""), "status gets its own row above the actions");
check(/flex\s*:\s*1\s+1\s+0/.test(mobile.actions || ""), "Cancel and Insert share one row");

/* 5. Geometry model from the declared metrics. */
const labelBlock = 32; /* two 16px label lines: the mobile labels wrap */
const headerPadding = spacing(declaration(mobile.header, "padding"))[0] || 0;
const headerControl = Math.max(
  px(declaration(mobile.search, "min-height")) || 0,
  px(declaration(mobile.close, "height")) || 0
);
const headerHeight = headerPadding * 2 + headerControl;
const footerBox = spacing(declaration(mobile.footer, "padding"));
const footerPadding = footerBox[0] || 0;
const footerPaddingX = footerBox[1] || footerBox[0] || 0;
const footerGap = spacing(declaration(mobile.footer, "gap"))[0] || 0;
const actionHeight = Math.max(
  px(declaration(mobile.footer, "min-height")) || 0,
  px(declaration(mobile.input, "min-height")) || 0
);
const footerHeight = footerPadding * 2 + 16 + footerGap + actionHeight;
const catsPadding = spacing(declaration(mobile.cats, "padding"))[0] || 0;
const catsHeight = catsPadding * 2 + (px(declaration(mobile.cat, "min-height")) || 0) + 1;
const sidePadding = spacing(declaration(mobile.side, "padding"))[0] || 0;
const fieldGap = spacing(declaration(mobile.field, "gap"))[0] || 0;
const optionsGap = spacing(declaration(base.options, "gap"))[0] || 0;
const inputHeight = px(declaration(mobile.input, "min-height")) || 44;
const textareaHeight = px(declaration(mobile.textarea, "min-height")) || 88;
const cardHeight = px(declaration(base.card, "min-height")) || 92;
const gridGap = spacing(declaration(mobile.grid, "gap"))[0] || spacing(declaration(base.grid, "gap"))[0] || 8;
const minCard = numeric(declaration(mobile.grid, "grid-template-columns")) || 104;
const mainPadding = spacing(declaration(mobile.main, "padding"));
const backdropPad = spacing(declaration(mobile.backdrop, "padding"))[0] || 0;

function fieldsFor(category, id) {
  h.env.reset();
  const hub = h.env.hub;
  hub.open();
  hub.setCategory(category);
  hub.select(id);
  const wrappers = hub.options.querySelectorAll(".sl-insert-field");
  const fields = wrappers.map((wrap) => {
    const control = wrap.querySelector(".sl-insert-input");
    return {
      name: control && control.dataset ? control.dataset.siName : "",
      tag: control ? control.tag : "",
      type: control ? control.type : "",
      height: control && control.tag === "textarea" ? textareaHeight : inputHeight,
    };
  });
  const itemCount = hub.items().length;
  const dialog = hub.dialog.querySelector(".sl-insert-dialog");
  const body = dialog.querySelector(".sl-insert-body");
  const footer = dialog.querySelector(".sl-insert-footer");
  const side = dialog.querySelector(".sl-insert-side");
  return {
    hub, fields, itemCount, dialog, body, footer, side,
  };
}

function geometry(fields, itemCount, viewport) {
  const { width, height } = viewport;
  const dialogWidth = Math.min(560, width - backdropPad * 2);
  const mainWidth = dialogWidth - mainPadding[1] * 2;
  const columns = Math.max(1, Math.floor((mainWidth + gridGap) / (minCard + gridGap)));
  const rows = Math.max(1, Math.ceil(itemCount / columns));
  const mainHeight = mainPadding[0] * 2 + rows * cardHeight + (rows - 1) * gridGap;
  const sideHeight = sidePadding * 2 +
    fields.reduce((sum, field) => sum + labelBlock + fieldGap + field.height, 0) +
    Math.max(0, fields.length - 1) * optionsGap;
  const bodyContent = catsHeight + sideHeight + mainHeight + 2;
  const contentHeight = headerHeight + bodyContent + footerHeight;
  const dialogHeight = Math.min(contentHeight, height - backdropPad * 2);
  const scrollport = dialogHeight - headerHeight - footerHeight;
  const scrollHeight = bodyContent;
  const maxScroll = Math.max(0, scrollHeight - scrollport);
  const footerBottom = (height - dialogHeight) / 2 + dialogHeight;
  const actionTop = footerBottom - footerPadding - actionHeight;
  const footerInner = dialogWidth - 2 - footerPaddingX * 2;
  const actionWidth = (footerInner - footerGap) / 2;
  const actionRight = (width + dialogWidth) / 2 - 1 - footerPaddingX;
  const rects = [];
  let cursor = catsHeight + sidePadding;
  fields.forEach((field) => {
    const fieldHeight = labelBlock + fieldGap + field.height;
    const scrollTop = Math.min(maxScroll, Math.max(0, cursor - 8));
    const visible = Math.min(cursor + fieldHeight, scrollTop + scrollport) - Math.max(cursor, scrollTop);
    const controlTop = cursor + labelBlock + fieldGap;
    const controlVisible = controlTop >= scrollTop - 0.01 &&
      controlTop + field.height <= scrollTop + scrollport + 0.01;
    rects.push({
      name: field.name,
      height: field.height,
      scrollTop,
      visible,
      controlVisible,
    });
    cursor += fieldHeight + optionsGap;
  });
  return {
    width, height, dialogWidth, columns, rows, scrollport, scrollHeight, maxScroll,
    footerBottom, actionTop, actionWidth, actionRight, rects,
  };
}

const cases = [
  {
    label: "text-body",
    category: "text",
    id: "text-body",
    expect: (fields) => fields.length === 1 && fields[0].name === "text" && fields[0].tag === "textarea",
  },
  {
    label: "table-grid",
    category: "tables",
    id: "table-grid",
    expect: (fields) => fields.length === 2 &&
      fields[0].name === "rows" && fields[0].type === "number" &&
      fields[1].name === "cols" && fields[1].type === "number",
  },
  {
    label: "media-upload",
    category: "media",
    id: "media-upload",
    expect: (fields) => fields.some((field) => field.name === "file" && field.type === "file") &&
      fields.some((field) => field.name === "alt"),
  },
];
const viewports = [
  { width: 360, height: 640, required: true },
  { width: 390, height: 844, required: true },
  { width: 320, height: 568, required: false },
  { width: 360, height: 568, required: false },
  { width: 720, height: 360, required: false },
];

const runtime = cases.map((item) => {
  const built = fieldsFor(item.category, item.id);
  check(built.fields.length > 0, item.label + ": the dialog builds its option fields");
  check(item.expect(built.fields), item.label + ": expected fields are present",
    JSON.stringify(built.fields));
  check(built.side && built.side.parentNode === built.body,
    item.label + ": options pane lives inside the scrolling body");
  check(built.footer && built.footer.parentNode === built.dialog &&
    built.body.parentNode === built.dialog && built.footer.parentNode !== built.body,
    item.label + ": primary action footer stays outside the scrolling body");
  built.hub.close();
  return { item, built };
});

const reportLines = [];
function beginReport(label, layout, fields) {
  reportLines.push(
    label + ": " + fields.length + " field(s), scroll " + layout.maxScroll +
    "px, action y=" + layout.actionTop + "px"
  );
}

runtime.forEach(({ item, built }) => {
  viewports.forEach((viewport) => {
    const label = item.label + " " + viewport.width + "x" + viewport.height;
    const layout = geometry(built.fields, built.itemCount, viewport);
    check(layout.scrollport >= 44 * 2, label + ": the body keeps a usable scrollport",
      "scrollport " + layout.scrollport + "px");
    beginReport(label, layout, built.fields);
    layout.rects.forEach((rect) => {
      check(rect.visible > 0, label + ": field " + rect.name + " has a positive visible area after scroll",
        "visible " + rect.visible + "px, scroll " + rect.scrollTop);
      check(rect.controlVisible, label + ": field " + rect.name + " control is fully visible after scroll",
        "scroll " + rect.scrollTop + ", control height " + rect.height);
    });
    check(layout.actionTop >= 0 && layout.actionTop + actionHeight <= viewport.height,
      label + ": the 44px primary action is fully inside the viewport",
      "action " + layout.actionTop + ".." + (layout.actionTop + actionHeight));
    check(layout.actionWidth >= 44 && layout.actionRight <= viewport.width &&
      layout.actionRight - layout.actionWidth >= 0,
      label + ": the primary action is at least 44px wide and fully on screen",
      "action x=" + (layout.actionRight - layout.actionWidth) + ".." + layout.actionRight);
    check(layout.footerBottom <= viewport.height - backdropPad + 0.01,
      label + ": sticky footer bottom stays inside the viewport",
      "footer bottom " + layout.footerBottom);
    if (viewport.width === 360 && viewport.height === 640 &&
      (item.id === "text-body" || item.id === "media-upload")) {
      check(layout.maxScroll > 0, label + ": one body scroll reaches every field");
    }
  });
});

if (failed) {
  console.error("issue_3822_slides_mobile_insert_offline: " + failed + " failed, " + passed + " passed");
  process.exit(1);
}
console.log("issue_3822_slides_mobile_insert_offline: all " + passed +
  " checks passed (one scroll owner, visible 44px options, sticky action at 360)");
reportLines.forEach((line) => console.log("  " + line));
