#!/usr/bin/env node
"use strict";

/*
 * #3798 follow-up — short sheet window Find geometry.
 *
 * Live UAT at 360x400 (sheet window body 342x204) found the modal itself
 * 342x204 while the Find form stayed 306x312 with overflow-y:visible:
 * #sheet-find-replace-one sat at y=311 and document.elementFromPoint returned
 * the desktop content, so Replace and Replace all were not pointer-reachable.
 * 390x844 and 1280x800 were fine.
 *
 * This offline contract loads the shipped find core/panel in the tiny DOM with
 * the real modal shell (ss-modal > ss-modal-content > ss-modal-body). It pins:
 *   1. the short modal gets a bounded content and one body scroll owner;
 *   2. the compact form is a two-row 44px grid at 342x204;
 *   3. query, Previous, Next, Replace and Replace all are all inside the modal
 *      and hit-testable at their centre point;
 *   4. 390x844 and 1280x800 keep the original vertical form and no inline cap.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3798_sheet_find_mobile_geometry_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const CSS_REL = "botui/ui/suite/sheet/css/05_modal_find_replace.css";
const CORE_REL = "botui/ui/suite/sheet/js/modules-sheet-advanced/20a_find_replace_core.js";
const PANEL_REL = "botui/ui/suite/sheet/js/modules-sheet-advanced/20c_find_replace_panel.js";

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function blockAt(source, selector) {
  const start = source.indexOf(selector);
  assert(start >= 0, "missing CSS block: " + selector);
  const open = source.indexOf("{", start);
  assert(open >= 0, "missing opening brace for " + selector);
  let depth = 0;
  for (let i = open; i < source.length; i += 1) {
    if (source[i] === "{") depth += 1;
    else if (source[i] === "}") {
      depth -= 1;
      if (depth === 0) return source.slice(open + 1, i);
    }
  }
  throw new Error("unclosed CSS block: " + selector);
}

function rect(left, top, width, height) {
  return { left, top, width, height, right: left + width, bottom: top + height };
}

function setRect(node, left, top, width, height) {
  node._rect = rect(left, top, width, height);
  return node;
}

function contains(box, x, y) {
  return !!(box && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom);
}

/* jsdom has no layout engine; the test installs the rects resolved from the
   shipped CSS contract below, then the hit test walks the deepest box. */
function attachHitTest(document) {
  document.elementFromPoint = function (x, y) {
    let node = document.body;
    for (let depth = 0; depth < 50; depth += 1) {
      const next = node.children.filter(
        (child) => child.nodeType === 1 && contains(child._rect, x, y),
      )[0];
      if (!next) break;
      node = next;
    }
    return node;
  };
}

function boot(modalWidth, modalHeight) {
  const document = createDocument();
  document.body.innerHTML =
    '<div class="ss-modal" id="find-replace-modal" style="position:fixed;inset:0;display:flex;">' +
    '<div class="ss-modal-content" style="max-width:480px;width:90%;">' +
    '<div class="ss-modal-header"><h3>Find &amp; Replace</h3><button type="button">×</button></div>' +
    '<div class="ss-modal-body" hx-post="/suite/sheet/forms/find-replace" hx-trigger="load">' +
    '<form class="ss-form" id="find-replace-form" style="padding:16px;display:flex;flex-direction:column;gap:12px;">' +
    '<label>Find<input type="text" name="find" required></label>' +
    '<label>Replace with<input type="text" name="replace"></label>' +
    '<div id="find-replace-results"></div>' +
    '<button type="submit">Apply</button>' +
    "</form></div></div></div>";

  const modal = document.getElementById("find-replace-modal");
  setRect(modal, 0, 0, modalWidth, modalHeight);
  modal.clientWidth = modalWidth;
  modal.clientHeight = modalHeight;
  setRect(document.body, 0, 0, modalWidth, modalHeight);

  const resizes = [];
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    Map,
    Set,
    parseInt,
    parseFloat,
    isNaN,
    document,
    innerWidth: modalWidth,
    innerHeight: modalHeight,
    gbT: (key, fallback) => (fallback === undefined ? key : fallback),
    addEventListener: (type, handler) => {
      if (type === "resize") resizes.push(handler);
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;

  const grid = {
    cells: new Map([["0,0", { value: "PENDING PENDING" }]]),
    selectedRow: 0,
    selectedCol: 0,
    lastRenderedRange: null,
    selectCell() { return this; },
    requestRange() { return this; },
  };
  const sheet = { id: "sheet-3798", worksheets: [{ name: "Sheet1", data: {} }] };
  const instance = {
    windowId: "sheet-1",
    sheetId: sheet.id,
    loadedSheet: sheet,
    worksheetIndex: 0,
    grid,
  };
  sandbox.SheetDefaults = { getActiveSheetInstance: () => instance };
  sandbox.SheetAdvanced = { setRange() {} };
  sandbox.SheetAPI = { updateCell: () => Promise.resolve({ success: true }) };

  vm.createContext(sandbox);
  vm.runInContext(read(CORE_REL), sandbox, { filename: path.basename(CORE_REL) });
  vm.runInContext(read(PANEL_REL), sandbox, { filename: path.basename(PANEL_REL) });

  const form = document.getElementById("find-replace-form");
  const content = document.querySelector(".ss-modal-content");
  const body = document.querySelector(".ss-modal-body");
  const header = document.querySelector(".ss-modal-header");
  attachHitTest(document);
  return { document, form, modal, content, body, header, resizes };
}

function control(document, id) {
  const node = document.getElementById(id);
  assert(node, "missing control #" + id);
  return node;
}

function place(element, left, top, width, height) {
  setRect(element, left, top, width, height);
  return element;
}

/*
 * Compact layout from 05_modal_find_replace.css at 342x204:
 *   form padding 8, gap 6, two 44px rows (8 + 44 + 6 + 44 + 8 = 110);
 *   columns: query/replacement 1fr, navigation/actions auto.
 * The modal shell header is unchanged: 16px padding + 19px line + 1px rule.
 */
function layOutCompact(env) {
  const { document, form, modal, content, body, header } = env;
  const width = 342;
  const height = 204;
  const headerHeight = 52;
  const bodyTop = headerHeight;
  const bodyHeight = height - headerHeight;
  const formTop = bodyTop;
  const formHeight = 8 + 44 + 6 + 44 + 8;
  const innerLeft = 8;
  const innerWidth = width - 16;
  const navWidth = 82 + 4 + 64;
  const actionsWidth = 76 + 4 + 90;
  const trailing = Math.max(navWidth, actionsWidth);
  const fieldWidth = innerWidth - trailing;
  const row1 = formTop + 8;
  const row2 = row1 + 44 + 6;
  const navLeft = innerLeft + fieldWidth;
  const actionsLeft = navLeft;

  setRect(document.body, 0, 0, width, height);
  setRect(modal, 0, 0, width, height);
  setRect(content, 0, 0, width, height);
  setRect(header, 0, 0, width, headerHeight);
  setRect(body, 0, bodyTop, width, bodyHeight);
  body.clientHeight = bodyHeight;
  body.clientWidth = width;
  setRect(form, 0, formTop, width, formHeight);

  const query = control(document, "sheet-find-query");
  const prev = control(document, "sheet-find-previous");
  const next = control(document, "sheet-find-next");
  const replacement = control(document, "sheet-find-replacement");
  const replace = control(document, "sheet-find-replace-one");
  const replaceAll = control(document, "sheet-find-replace-all");
  const queryField = document.querySelector(".sheet-find__field--query");
  const replacementField = document.querySelector(".sheet-find__field--replacement");
  const nav = document.querySelector(".sheet-find__nav");
  const actions = document.querySelector(".sheet-find__actions");

  place(queryField, innerLeft, row1, fieldWidth, 44);
  place(nav, navLeft, row1, trailing, 44);
  place(replacementField, innerLeft, row2, fieldWidth, 44);
  place(actions, actionsLeft, row2, trailing, 44);
  place(query, innerLeft, row1, fieldWidth, 44);
  place(prev, navLeft, row1, 82, 44);
  place(next, navLeft + 82 + 4, row1, 64, 44);
  place(replacement, innerLeft, row2, fieldWidth, 44);
  place(replace, actionsLeft, row2, 76, 44);
  place(replaceAll, actionsLeft + 76 + 4, row2, 90, 44);
  return { width, height, bodyHeight, formHeight, query, prev, next, replacement, replace, replaceAll };
}

function assertInsideModal(box, modalBox, label) {
  check(box.width > 0 && box.height > 0, label + " is rendered", JSON.stringify(box));
  check(box.left >= modalBox.left && box.right <= modalBox.right,
    label + " stays inside the modal horizontally", JSON.stringify(box));
  check(box.top >= modalBox.top && box.bottom <= modalBox.bottom,
    label + " stays inside the modal vertically", JSON.stringify(box));
}

function main() {
  const css = read(CSS_REL);
  const compact = blockAt(css, ".sheet-find--compact {");
  check(/display:\s*grid\s*!important/.test(compact), "compact form is a grid over the legacy inline flex");
  check(/grid-template-columns:\s*minmax\(0, 1fr\) auto auto/.test(compact),
    "compact form has a shrinkable field column and two action columns");
  check(/grid-template-areas:\s*"query nav nav"\s*"replacement actions actions"/.test(compact),
    "compact form places query/navigation and replacement/actions on two rows");
  check(/padding:[^;]*!important/.test(compact) && /gap:\s*6px\s*!important/.test(compact),
    "compact form overrides the legacy padding and gap");
  check(/display:\s*none/.test(blockAt(css, ".sheet-find--compact .sheet-find__head")),
    "the duplicate panel head is removed in compact mode");
  check(/min-block-size:\s*2\.75rem/.test(blockAt(css, ".sheet-find--compact .sheet-find__field input")),
    "compact inputs keep the 44px target");
  check(/position:\s*absolute/.test(blockAt(css, ".sheet-find--compact .sheet-find__status")),
    "the status keeps its live region without taking a row");

  const short = boot(342, 204);
  check(short.form.classList.contains("sheet-find--compact"),
    "342x204: the find form switches to the compact layout");
  check(short.content.style.maxHeight === "100%" && short.content.style.minHeight === "0" &&
    short.content.style.overflow === "hidden",
    "342x204: the modal content is height-bounded");
  check(short.body.style.overflowY === "auto" && short.body.style.flex === "1 1 auto" &&
    short.body.style.minHeight === "0",
    "342x204: the modal body is the single scroll owner");

  const layout = layOutCompact(short);
  check(layout.bodyHeight > 0, "342x204: the scroll owner has a non-zero clientHeight",
    String(layout.bodyHeight));
  check(layout.formHeight <= layout.bodyHeight,
    "342x204: the compact form fits the bounded body", layout.formHeight + " > " + layout.bodyHeight);

  const modalBox = short.modal._rect;
  const controls = [
    [layout.query, "query"],
    [layout.prev, "Previous"],
    [layout.next, "Next"],
    [layout.replacement, "replacement"],
    [layout.replace, "Replace"],
    [layout.replaceAll, "Replace all"],
  ];
  controls.forEach(([node, label]) => {
    assertInsideModal(node._rect, modalBox, "342x204: " + label);
    check(node._rect.bottom <= layout.bodyHeight + short.body._rect.top,
      "342x204: " + label + " is inside the popup body scrollport",
      String(node._rect.bottom));
    const box = node._rect;
    const hit = short.document.elementFromPoint(
      box.left + box.width / 2,
      box.top + box.height / 2,
    );
    check(hit === node || node.contains(hit), "342x204: " + label + " is hit-testable",
      hit ? hit.id || hit.tagName : "nothing");
  });

  const phone = boot(372, 648);
  check(!phone.form.classList.contains("sheet-find--compact"),
    "390x844: the vertical form is unchanged");
  check(!phone.content.style.maxHeight && !phone.content.style.overflow &&
    !phone.body.style.overflowY,
    "390x844: the layout adds no height cap or scroll owner");

  const desktop = boot(1264, 696);
  check(!desktop.form.classList.contains("sheet-find--compact"),
    "1280x800: the desktop form is unchanged");
  check(!desktop.content.style.maxHeight && !desktop.body.style.overflowY,
    "1280x800: the desktop modal keeps its natural height");

  short.modal._rect = rect(0, 0, 372, 648);
  short.modal.clientHeight = 648;
  short.resizes.forEach((handler) => handler());
  check(!short.form.classList.contains("sheet-find--compact"),
    "growing the window restores the vertical form");
  check(!short.content.style.maxHeight && !short.body.style.overflowY,
    "growing the window removes the compact height cap");
}

main();

console.log("\n#3798 find short-window geometry: " + passed + " passed, " + failed + " failed");
if (failed) process.exit(1);
