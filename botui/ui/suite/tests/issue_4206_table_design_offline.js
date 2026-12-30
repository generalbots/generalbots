#!/usr/bin/env node
"use strict";

/*
 * #4206 — offline regression for Docs table designs, regions, edge controls
 * and the insert-table size grid. No browser/server/cargo.
 * Run: node botui/ui/suite/tests/issue_4206_table_design_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODEL = path.join(SUITE, "docs", "modules", "33_tables_model.js");
const COMMIT = path.join(SUITE, "docs", "modules", "33b_tables_commit.js");
const FORMAT = path.join(SUITE, "docs", "modules", "34b_tables_format.js");
const UI = path.join(SUITE, "docs", "modules", "35_tables_ui.js");
const DIALOGS = path.join(SUITE, "docs", "modules", "35b_tables_dialogs.js");
const AUTHORING = path.join(SUITE, "docs", "modules", "09_authoring.js");
const CSS = path.join(SUITE, "docs", "docs-tables.css");
const VIEW_HTML = path.join(SUITE, "docs", "docs-view-html.js");
const PLACEMENT = path.join(SUITE, "docs", "modules", "35c_tables_toolbar_placement.js");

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
function read(file) { return fs.readFileSync(file, "utf8"); }

const model = read(MODEL);
const commit = read(COMMIT);
const format = read(FORMAT);
const ui = read(UI);
const dialogs = read(DIALOGS);
const authoring = read(AUTHORING);
const css = read(CSS);
const viewHtml = read(VIEW_HTML);
const placement = read(PLACEMENT);

// --- presets, recent choices, clear formatting, custom style --------------
["plain", "grid", "banded", "accent", "minimal", "light", "medium", "dark", "custom"].forEach(function (key) {
  check(model.indexOf(key + ": { className: \"docs-tbl-style-" + key) !== -1, "model defines preset " + key);
});
check(dialogs.indexOf('["light", "docs-tables-style-light"') !== -1 &&
  dialogs.indexOf('["medium", "docs-tables-style-medium"') !== -1 &&
  dialogs.indexOf('["dark", "docs-tables-style-dark"') !== -1,
  "style picker offers light, medium and dark designs");
check(dialogs.indexOf("UI.customStyles") !== -1 &&
  dialogs.indexOf("gb-docs-table-custom-styles") !== -1 &&
  dialogs.indexOf("UI.openCustomStyleDialog") !== -1 &&
  dialogs.indexOf("gb-dtbl-custom-head-bg") !== -1,
  "custom reusable style is persisted and applied through CSS variables");
check(dialogs.indexOf("UI.recentStyles") !== -1 &&
  dialogs.indexOf("gb-dtbl-recent-style") !== -1 &&
  dialogs.indexOf("gb-dtbl-clear-formatting") !== -1 &&
  dialogs.indexOf("clearFormatting") !== -1,
  "picker shows recent choices and Clear formatting");
check(format.indexOf("OPS.clearFormatting") !== -1 &&
  format.indexOf("OPS.setCellFill") !== -1 &&
  format.indexOf("OPS.setBorders") !== -1 &&
  format.indexOf("OPS.setRegions") !== -1,
  "ops implement clear formatting, cell fill, line/edge borders and regions");

// --- toolbar exposes fill, line/edges and regions -------------------------
["cellFill", "bordersOptions", "regions"].forEach(function (action) {
  check(ui.indexOf('["' + action + '"') !== -1, "toolbar exposes " + action);
});
check(ui.indexOf("UI.openFillDialog") !== -1 &&
  ui.indexOf("UI.openBorderDialog") !== -1 &&
  ui.indexOf("UI.openRegionsDialog") !== -1 &&
  ui.indexOf('"mixed"') !== -1,
  "toolbar opens fill/border/region dialogs and tracks mixed state");
check(dialogs.indexOf("gb-dtbl-border-color") !== -1 &&
  dialogs.indexOf("gb-dtbl-border-style") !== -1 &&
  dialogs.indexOf("gb-dtbl-border-width") !== -1 &&
  dialogs.indexOf("data-docs-table-edge") !== -1,
  "border dialog supports colour, width, dash style and edges");
check(dialogs.indexOf("data-docs-table-region") !== -1 &&
  dialogs.indexOf("totalRow") !== -1 &&
  dialogs.indexOf("firstCol") !== -1 &&
  dialogs.indexOf("lastCol") !== -1 &&
  dialogs.indexOf("bandCols") !== -1,
  "regions dialog exposes total row, first/last column and column bands");

// --- CSS paints every new design, region and theme variant ----------------
["docs-tbl-style-light", "docs-tbl-style-medium", "docs-tbl-style-dark",
  "docs-tbl-style-custom", 'data-docs-tbl-total-row', 'data-docs-tbl-first-col',
  'data-docs-tbl-last-col', 'data-docs-tbl-col-banded', 'data-theme="dark"',
  "--gb-dtbl-line-color", "--gb-dtbl-line-style", "--gb-dtbl-custom-head-bg"].forEach(function (token) {
  check(css.indexOf(token) !== -1, "CSS covers " + token);
});

// --- imported Word shading and fragment contrast (#4206) ------------------
const applyStyleBlock = format.slice(format.indexOf("OPS.applyStyle ="), format.indexOf("function refSetStyleProp"));
check(applyStyleBlock.indexOf("NS.clearDesignOverrides(clone, true)") !== -1,
  "applying a preset clears stale table line/edge/custom overrides");
check(applyStyleBlock.indexOf('NS.toggleClass(cell, "docs-cell-shade", false)') !== -1,
  "applying a preset clears imported docs-cell-shade class");
const bordersBlock = format.slice(format.indexOf("OPS.toggleBorders ="), format.indexOf("OPS.toggleShading ="));
check(bordersBlock.indexOf("if (!design.borders && NS.clearDesignOverrides) NS.clearDesignOverrides(clone, false)") !== -1,
  "turning borders off clears stale line/edge overrides without dropping custom style colours");
const fillBlock = format.slice(format.indexOf("OPS.setCellFill ="), format.indexOf("OPS.setBorders ="));
check(/if \(sel\.indexes\.indexOf\(p\.ref\._idx\) < 0\) return;\s*refClass\(p\.ref, "docs-cell-shade", false\);/.test(fillBlock),
  "setting or clearing a cell fill always drops the imported shade class");
check(applyStyleBlock.indexOf('stripInlineDesignProps(clone, "full")') !== -1 &&
  format.indexOf('node.removeAttribute("bgcolor")') !== -1,
  "applying a preset strips imported inline shading attributes");
check(css.indexOf("background-color: var(--gb-surface, var(--id-surface-solid))") !== -1,
  "table base resolves an opaque theme surface for contrast");
check(css.indexOf('td.docs-cell-shade,\n.docs-doc-view table.docs-table:not([data-docs-tbl-style]):not([class*="docs-tbl-style-"]) th.docs-cell-shade') !== -1,
  "imported Word shading paints through the theme shade unless a preset is active");
const shadeRule = css.slice(css.indexOf("td.docs-cell-shade,"), css.indexOf("td.docs-cell-valign-top"));
check(shadeRule.length > 0 && shadeRule.indexOf("!important") === -1,
  "imported Word shading never uses !important so authored #hex inline fills win");
check(css.indexOf('table.docs-table[data-docs-tbl-style="accent"] th') !== -1 &&
  /table\.docs-tbl-style-accent th[^}]*background-color:\s*var\(--gb-accent/.test(css),
  "accent preset header paint works through class and attribute selectors");
check(/@media \(max-width: 900px\), \(max-height: 560px\)[\s\S]*?flex-wrap:\s*nowrap[\s\S]*?overflow-x:\s*auto/.test(css),
  "narrow/short viewports keep the fixed table toolbar on one compact scrollable row");
check(placement.indexOf("safeBottom - height") !== -1 &&
  placement.indexOf("cellRect && overlaps(box, cellRect)") !== -1 &&
  placement.indexOf("alternateBox") !== -1,
  "toolbar placement avoids the active cell in narrow and long-table layouts");
const clearBlock = format.slice(format.indexOf("OPS.clearFormatting ="), format.indexOf("OPS.setCellFill ="));
check(applyStyleBlock.indexOf("modelToTable") === -1 &&
  applyStyleBlock.indexOf("replaceTable") === -1 &&
  "applying a preset updates design attrs in place without rebuilding header cells");
check(clearBlock.indexOf("modelToTable") === -1 &&
  clearBlock.indexOf("replaceTable") === -1 &&
  clearBlock.indexOf('"thead"') === -1 &&
  clearBlock.indexOf('"th"') === -1,
  "clear formatting keeps table section and header cell semantics");
check(viewHtml.indexOf("function normalizeArticle") !== -1 &&
  viewHtml.indexOf("normalizeArticle(article)") !== -1 &&
  viewHtml.indexOf("background-color") !== -1,
  "server view fragments strip legacy article inline chrome before render");
check(/@media print[\s\S]*?\.gb-dtbl-backdrop,\s*\.gb-dtbl-dialog\s*\{\s*display:\s*none/.test(css),
  "print hides table dialogs and toolbars");
check(/@media print[\s\S]*?table\.docs-table th,\s*\.docs-doc-view table\.docs-table td\s*\{[^}]*print-color-adjust:\s*exact[\s\S]*?-webkit-print-color-adjust:\s*exact/.test(css),
  "print keeps preset cell paint exact");
check(/@media print[\s\S]*?\.docs-doc-view \.gb-dtbl-selected\s*\{\s*box-shadow:\s*none/.test(css) &&
  /@media print[\s\S]*?table\.docs-table td:focus,\s*\.docs-doc-view table\.docs-table th:focus\s*\{\s*outline:\s*none/.test(css),
  "print removes selection highlights and editing focus outlines");

const LOCALE_NAMES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const enKeys = read(path.resolve(SUITE, "..", "..", "..", "botlib", "locales", "en", "docs-tables.ftl"))
  .match(/^[A-Za-z0-9_-]+(?=\s*=)/gm) || [];
LOCALE_NAMES.forEach(function (locale) {
  const catalog = read(path.resolve(SUITE, "..", "..", "..", "botlib", "locales", locale, "docs-tables.ftl"));
  const keys = catalog.match(/^[A-Za-z0-9_-]+(?=\s*=)/gm) || [];
  check(catalog.indexOf("docs-tables-fit-applied = ") !== -1, locale + " catalog has docs-tables-fit-applied");
  check(enKeys.every(function (key) { return keys.indexOf(key) !== -1; }), locale + " table catalog has every English key");
});
function runViewHtml() {
  const sandbox = { console: console };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(viewHtml, sandbox, { filename: "docs-view-html.js" });
  return sandbox.DocsViewHtml;
}
const VH = runViewHtml();
const fakeArticle = {
  style: "padding:48px 64px;line-height:1.8;color:#cbd5e1;font-size:15px;background:#0f172a;min-height:60vh;outline:none;font-family:Georgia,serif;--keep:1",
  attrs: { style: "padding:48px 64px;line-height:1.8;color:#cbd5e1;font-size:15px;background:#0f172a;min-height:60vh;outline:none;font-family:Georgia,serif;--keep:1" },
  getAttribute: function (name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
  setAttribute: function (name, value) { this.attrs[name] = String(value); },
  removeAttribute: function (name) { delete this.attrs[name]; }
};
VH.normalizeArticle(fakeArticle);
check(!/background\s*:|color\s*:|padding\s*:/.test(fakeArticle.getAttribute("style") || ""),
  "legacy dark article chrome is stripped from the view fragment");
check((fakeArticle.getAttribute("style") || "").indexOf("--keep:1") !== -1,
  "unrelated article style declarations are preserved");

// --- insert table size grid, explicit header and blank table --------------
check(authoring.indexOf("docs-tbl-size-cell") !== -1 &&
  authoring.indexOf("data-table-rows") !== -1 &&
  authoring.indexOf("TABLE_GRID_ROWS = 8") !== -1 &&
  authoring.indexOf("TABLE_GRID_COLS = 8") !== -1,
  "insert dialog renders an 8x8 size grid");
check(authoring.indexOf("TABLE_ROWS_MAX = 200") !== -1 &&
  authoring.indexOf("TABLE_COLS_MAX = 26") !== -1 &&
  authoring.indexOf("max=\"' + TABLE_ROWS_MAX + '\"") !== -1 &&
  authoring.indexOf("max=\"' + TABLE_COLS_MAX + '\"") !== -1,
  "validated numeric entry allows larger tables up to 200x26");
check(authoring.indexOf("tbl-header") !== -1 &&
  authoring.indexOf("tbl-blank") !== -1 &&
  authoring.indexOf("Header row") !== -1 &&
  authoring.indexOf("Blank table") !== -1 &&
  authoring.indexOf("Final size:") !== -1,
  "insert dialog offers explicit header choice, blank table and final dimensions");
check(authoring.indexOf("if (blank) td.innerHTML = \"\"") !== -1 &&
  authoring.indexOf("th.textContent = blank ? \"\"") !== -1 &&
  authoring.indexOf("hasHeader") !== -1,
  "blank tables avoid exported placeholder text and header choice is applied");

// --- runtime model: new presets resolve and sync attrs --------------------
function Element(tag) {
  this.tagName = String(tag || "table").toUpperCase();
  this.attrs = {};
  this.children = [];
  this.nodeType = 1;
}
Element.prototype.setAttribute = function (name, value) { this.attrs[name] = String(value); };
Element.prototype.getAttribute = function (name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; };
Element.prototype.removeAttribute = function (name) { delete this.attrs[name]; };
Element.prototype.getElementsByTagName = function () { return []; };
Element.prototype.querySelectorAll = function () { return []; };
function runModel() {
  const sandbox = {
    window: {},
    document: {
      querySelector: function () { return null; },
      createElement: function (tag) { return new Element(tag); }
    },
    console: console,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout
  };
  sandbox.window.DocsNav = { tr: function (key, fallback) { return fallback || key; }, escapeHtml: function (x) { return String(x); } };
  sandbox.window.window = sandbox.window;
  vm.createContext(sandbox);
  vm.runInContext(model, sandbox, { filename: "33_tables_model.js" });
  vm.runInContext(commit, sandbox, { filename: "33b_tables_commit.js" });
  return sandbox.window.DocsTables;
}
const NS = runModel();
const table = new Element("table");
["light", "medium", "dark", "custom"].forEach(function (name) {
  NS.setDesignState(table, { style: name });
  const design = NS.resolveDesign(table);
  check(design.style === name, "runtime resolves " + name + " preset");
  check(design.className === "docs-tbl-style-" + name, "runtime sets class for " + name);
});
NS.setDesignState(table, { style: "plain", borders: false, banded: false });
const plain = NS.resolveDesign(table);
check(plain.borders === false && plain.banded === false, "runtime clear-formatting design state is plain/no borders");

const overridden = new Element("table");
["data-docs-tbl-line-color", "data-docs-tbl-line-width", "data-docs-tbl-line-style", "data-docs-tbl-edges"].forEach(function (attr) {
  overridden.setAttribute(attr, "4px");
});
overridden.setAttribute("style", "width:80%;--gb-dtbl-line-width:4px;--gb-dtbl-outer-width:4px;--gb-dtbl-custom-head-bg:#112233;color:#123456");
NS.clearDesignOverrides(overridden, false);
check(overridden.getAttribute("data-docs-tbl-line-width") === null &&
  overridden.getAttribute("data-docs-tbl-edges") === null,
  "runtime clears stale border/edge attributes");
check(/width:80%/.test(overridden.getAttribute("style") || "") &&
  /--gb-dtbl-custom-head-bg:#112233/.test(overridden.getAttribute("style") || "") &&
  !/--gb-dtbl-line-width/.test(overridden.getAttribute("style") || ""),
  "runtime removes line override variables while keeping width and custom style colours");
NS.clearDesignOverrides(overridden, true);
check(!/--gb-dtbl-custom-head-bg/.test(overridden.getAttribute("style") || "") &&
  /color:#123456/.test(overridden.getAttribute("style") || ""),
  "preset cleanup removes stale custom variables while preserving unrelated inline styles");

if (failures.length) {
  console.error("#4206 offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4206 offline checks passed: " + passed);
