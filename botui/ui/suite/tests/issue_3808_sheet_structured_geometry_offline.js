#!/usr/bin/env node
"use strict";

/*
 * #3808 — live UAT on the real desktop opened Scenarios at 1280x800 and found
 * `.sheet-dialog-layer` clamped to the taskbar strip: 1280x30 at y=770. The
 * card then became 640x14 and its Save button covered Add. The dialog layer is
 * body-level, so `visibleRegion` must use the owning sheet window's usable body,
 * not the taskbar that only marks the workspace floor.
 *
 * Offline geometry regression:
 *   1. the layer fills the sheet window body at 1280x800 (height > 400);
 *   2. it never reaches the taskbar strip;
 *   3. Add (body) and Save (footer) occupy separate, ordered rows.
 *
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3808_sheet_structured_geometry_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const CSS_REL = "botui/ui/suite/sheet/css/11_structured.css";
const MODULES = [
  "botui/ui/suite/sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38_structured_core.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];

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

function memoryStorage() {
  const map = new Map();
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
  };
}

function setRect(node, left, top, width, height) {
  node._rect = { left, top, width, height, right: left + width, bottom: top + height };
  return node;
}

function makeEnvironment(width, height) {
  const document = createDocument();
  document.body.innerHTML =
    '<div class="workspace-v15" id="desktop-content">' +
    '<div class="window-element-glass" id="window-sheet" data-window-id="sheet">' +
    '<div class="window-header-glass"><div class="window-title">Sheet</div></div>' +
    '<div class="window-body-glass" id="window-body-sheet"><div id="sheet-app">' +
    '<div id="sheet-content"></div><div class="modal-host" id="sheet-modal-container"></div>' +
    "</div></div><div class=\"window-statusbar\">Ready</div></div></div>" +
    '<footer class="toolbar-v15" id="taskbar"></footer>';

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
    innerWidth: width,
    innerHeight: height,
    localStorage: memoryStorage(),
    sessionStorage: memoryStorage(),
    gbT: (key, fallback) => (fallback === undefined ? key : fallback),
    sheetNotify: () => {},
    SheetAdvanced: {
      getSelection: () => ({ startRow: 0, startCol: 0, endRow: 0, endCol: 0 }),
    },
    SheetUndo: null,
    SheetVirtualGrid: { cells: new Map(), lastRenderedRange: null, requestRange: () => {} },
    __LOADED_SHEET: { id: "sheet-3808", worksheets: [{ name: "Sheet1", cells: {} }] },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  MODULES.forEach((rel) => vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) }));
  return { document, sandbox };
}

/* The desktop shell: workspace client box stops above the 30px taskbar; the
   sheet window and its scrolling body sit inside that usable box. */
function layoutDesktop(env, width, height, taskbarHeight) {
  const document = env.document;
  const workspace = document.getElementById("desktop-content");
  setRect(workspace, 0, 0, width, height);
  workspace.clientLeft = 0;
  workspace.clientTop = 0;
  workspace.clientWidth = width;
  workspace.clientHeight = height - taskbarHeight;
  setRect(document.getElementById("window-sheet"), 8, 8, width - 16, height - taskbarHeight - 16);
  setRect(document.getElementById("window-body-sheet"), 8, 42, width - 16,
    height - taskbarHeight - 16 - 34 - 24);
  setRect(document.getElementById("taskbar"), 0, height - taskbarHeight, width, taskbarHeight);
}

function button(dialog, text) {
  return dialog.querySelectorAll("button").filter((node) => node.textContent.trim() === text)[0] || null;
}

function main() {
  const cssText = read(CSS_REL);
  check(/grid-template-rows:\s*auto minmax\(0, 1fr\) auto/.test(cssText),
    "the card keeps header / scrolling body / footer rows");
  check(/\.sheet-dialog-layer \.ss-structured-footer button \{[^}]*min-block-size:\s*44px/.test(cssText),
    "footer actions keep the 44px contract");

  const env = makeEnvironment(1280, 800);
  layoutDesktop(env, 1280, 800, 30);
  env.document.getElementById("sheet-content").focus();
  env.sandbox.SheetStructuredScenarios.open();

  const layer = env.document.querySelector(".sheet-dialog-layer");
  const dialog = layer && layer.querySelector(".ss-structured-dialog");
  check(!!layer && !!dialog, "the scenarios dialog mounts a layer");
  if (!layer || !dialog) return;

  const top = parseFloat(layer.style.getPropertyValue("--sheet-dialog-top"));
  const left = parseFloat(layer.style.getPropertyValue("--sheet-dialog-left"));
  const width = parseFloat(layer.style.getPropertyValue("--sheet-dialog-width"));
  const height = parseFloat(layer.style.getPropertyValue("--sheet-dialog-height"));

  check(height > 400, "1280x800: layer height > 400, not the 30px taskbar strip", String(height));
  check(Math.round(height) === 696, "1280x800: layer covers the sheet window body height", String(height));
  check(Math.round(width) === 1264, "1280x800: layer covers the sheet window body width", String(width));
  check(Math.round(left) === 8 && Math.round(top) === 42,
    "1280x800: layer starts at the sheet body origin", left + "," + top);
  check(top + height <= 770,
    "1280x800: layer stops above the taskbar", (top + height) + " > 770");
  check(top >= 8, "1280x800: layer does not slide under the window header", String(top));

  const add = button(dialog, "Add");
  const save = button(dialog, "Save scenario");
  check(!!add && !!save, "1280x800: Add and Save are both in the dialog");
  if (!add || !save) return;
  const body = add.closest(".ss-structured-body");
  const footer = save.closest(".ss-structured-footer");
  check(!!body && !!footer && body !== footer,
    "1280x800: Add lives in the body and Save in the footer");

  /* Rows resolved the way the CSS lays them out: layer padding 8, header keeps
     the 44px Close, footer keeps the 44px actions. */
  const cardHeight = Math.min(1200, height - 16);
  const headerHeight = 44 + 12 * 2 + 1;
  const footerHeight = 44 + 10 * 2 + 1;
  const bodyHeight = cardHeight - headerHeight - footerHeight;
  const bodyTop = top + 8 + headerHeight;
  const footerTop = top + 8 + cardHeight - footerHeight;
  check(cardHeight > 400, "1280x800: the card is not collapsed to the taskbar height", String(cardHeight));
  check(bodyHeight >= 44, "1280x800: the scrolling body keeps a full action row", String(bodyHeight));
  check(footerTop >= bodyTop + 44,
    "1280x800: Add and Save occupy separate rows (no overlap)",
    "bodyTop=" + bodyTop + " footerTop=" + footerTop);
}

main();

console.log("\n#3808 structured dialog geometry: " + passed + " passed, " + failed + " failed");
if (failed) process.exit(1);
