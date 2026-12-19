"use strict";
/* #4207 — imported Word tables stay usable at print width and in a narrow
 * window: fixed print layout with wrapping cells and a narrow-screen clamp.
 * Run: node botui/ui/suite/tests/issue_4207_table_layout_offline.js */
var h = require("./shared_ui_harness");
var test = h.test, assert = h.assert;
var fs = require("fs");
var path = require("path");
var root = path.resolve(__dirname, "../../../..");
var css = fs.readFileSync(path.resolve(__dirname, "../docs/docs-tables.css"), "utf8");
var html = fs.readFileSync(path.join(root, "botserver/crates/botdocs/src/docx_table/html.rs"), "utf8");
var tableHtml = fs.readFileSync(path.join(root, "botserver/crates/botdocs/src/docx_table/html_table.rs"), "utf8");
var source = fs.readFileSync(path.join(root, "botserver/crates/botdocs/src/storage_docx_upgrade.rs"), "utf8");

test("print width keeps the authored grid and wraps cell content", function () {
  assert(/@media print[\s\S]*?table\.docs-table\s*\{[^}]*width:\s*100%\s*!important[^}]*table-layout:\s*fixed/.test(css),
    "print rule fixes the table to the page width");
  assert(/@media print[\s\S]*?table\.docs-table th,\s*\.docs-doc-view table\.docs-table td\s*\{[^}]*overflow-wrap:\s*anywhere/.test(css),
    "print cells wrap long right-to-left/financial labels");
  assert(/@media print[\s\S]*?thead\s*\{[^}]*display:\s*table-header-group/.test(css),
    "repeating header rows stay grouped when printing across pages");
});

test("narrow window clamps the table and cells", function () {
  assert(/@media screen and \(max-width: 760px\)[\s\S]*?table\.docs-table\s*\{[^}]*max-width:\s*100%/.test(css),
    "narrow layout clamps the table to the window");
  assert(/@media screen and \(max-width: 760px\)[\s\S]*?min-width:\s*0[^}]*overflow-wrap:\s*anywhere/.test(css),
    "narrow cells can shrink and wrap");
});

test("inherited formatting is distinguishable from authored cell overrides", function () {
  assert(html.indexOf("data-docx-direct") >= 0 && html.indexOf("data-docx-inherited") >= 0,
    "cell markup tags direct overrides and inherited defaults separately");
  assert(tableHtml.indexOf("data-docx-direct") >= 0 && tableHtml.indexOf("data-docx-inherited") >= 0,
    "table markup tags direct overrides and inherited defaults separately");
  assert(source.indexOf("upgrade_stored_table_html") >= 0,
    "existing paragraph-only documents upgrade to the table model");
});

h.finish();
