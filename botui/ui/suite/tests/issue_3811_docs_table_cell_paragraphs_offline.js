#!/usr/bin/env node
"use strict";

/*
 * #3811 — a résumé table cell holds several paragraphs (job title, dates,
 * description). The server imports each `<w:p>` as its own block; the Docs
 * client must not split or merge them while it renders, virtualizes or
 * sanitizes the article.
 *
 * Runs the real client model module against a résumé-shaped cell and checks the
 * DOM/sanitize sources that could flatten a `<td>`.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3811_docs_table_cell_paragraphs_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODEL = "botui/ui/suite/docs/modules/94_virtual_model.js";
const DOM = "botui/ui/suite/docs/modules/95_virtual_dom.js";
const SANITIZE = "botui/ui/suite/docs/docs-sanitize.js";
const VIEW_HTML = "botui/ui/suite/docs/docs-view-html.js";
const IMPORT = "botserver/crates/botdocs/src/storage_docx.rs";
const OPEN = "botserver/crates/botdocs/src/ooxml.rs";
const SCAN = "botserver/crates/botdocs/src/math_omml_scan.rs";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.log("FAIL " + message + (detail ? " :: " + detail : ""));
}

function read(relative) {
  return fs.readFileSync(path.join(ROOT, relative), "utf8");
}

function loadModel() {
  const sandbox = { window: undefined };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MODEL), sandbox, { filename: MODEL });
  const model = sandbox.DocsLarge && sandbox.DocsLarge.Virtual && sandbox.DocsLarge.Virtual.Model;
  if (!model || typeof model.build !== "function") {
    throw new Error("the Docs virtual model did not load from " + MODEL);
  }
  return model;
}

const CELL_A =
  "<td><p>Principal AI Architect</p><p>HELIX DYNAMICS 2021 - PRESENT</p>" +
  "<p>Led the platform team that shipped the assistant</p></td>";
const CELL_B = "<td><p>Staff Engineer</p><p>ORBIT LABS 2018 - 2021</p></td>";
const TABLE =
  '<table style="border-collapse:collapse;width:100%"><tbody>' +
  "<tr>" + CELL_A + "</tr><tr>" + CELL_B + "</tr>" +
  "</tbody></table>";
const ARTICLE = "<h1>ALEX RIVERA</h1>" + TABLE + "<p>Education</p>";

const M = loadModel();
const model = M.build(ARTICLE);

check(model.blocks.length === 3, "one top-level block per element", JSON.stringify(model.blocks.map(function (block) {
  return block.kind;
})));
check(model.blocks[1].kind === "table", "the résumé table is one block", model.blocks[1].kind);
check(
  (model.blocks[1].html.match(/<p>/g) || []).length === 5,
  "the table block keeps all five cell paragraphs",
  String((model.blocks[1].html.match(/<p>/g) || []).length)
);
check(
  model.blocks[1].html.indexOf("Principal AI Architect") <
    model.blocks[1].html.indexOf("HELIX DYNAMICS"),
  "the cell paragraphs stay in document order"
);
check(
  M.serialize(model) === ARTICLE,
  "serializing the model hands the article back unchanged"
);
check(
  model.blocks.every(function (block) {
    if (block.html.indexOf("<td") === -1) return true;
    var trimmed = block.html.trim();
    return trimmed.slice(0, 6) === "<table" && trimmed.slice(-8) === "</table>";
  }),
  "no block starts inside a cell"
);

const windowed = M.windowFor(model, 0, 400, { overscan: 0 });
check(
  windowed.start <= 1 && windowed.end > 1,
  "the page window mounts the table as one whole block",
  JSON.stringify(windowed)
);
check(
  model.blocks.filter(function (block) {
    return block.html.indexOf("HELIX DYNAMICS") !== -1;
  }).length === 1,
  "the dates paragraph lives in exactly one block"
);

const dom = read(DOM);
check(
  /function childNodes[\s\S]*?article\.childNodes \|\| article\.children/.test(dom),
  "the virtual DOM reads only top-level children of the article"
);
check(
  dom.indexOf('querySelectorAll("p")') === -1 && dom.indexOf("querySelectorAll('p')") === -1,
  "the virtual DOM never re-splits paragraphs inside a cell"
);
check(
  /htmlForNode[\s\S]*?node\.outerHTML/.test(dom),
  "a mounted block is read back as one outerHTML node"
);

const sanitize = read(SANITIZE);
check(
  sanitize.indexOf('"td"') === -1 && sanitize.indexOf("'td'") === -1,
  "the sanitizer does not drop table cells"
);
check(
  sanitize.indexOf("BLOCKED_TAGS") !== -1 && sanitize.indexOf('"table"') === -1,
  "tables are not in the blocked tag list"
);
check(
  sanitize.indexOf("return doc.body.innerHTML") !== -1,
  "the sanitizer returns the parsed body, not flattened text"
);
check(
  read(VIEW_HTML).indexOf("DocsSanitize") !== -1,
  "the Docs view uses the shared sanitizer"
);

const imported = read(IMPORT);
check(
  /TableCellContent::Paragraph\(para\) => \{\s*html\.push_str\(&paragraph_block_html\(para, images, ""\)\);/.test(imported),
  "the converter renders one block per cell paragraph"
);
check(
  /fn push_table_html[\s\S]*?TableCellContent::Paragraph\(para\) =>[\s\S]*?paragraph_block_html\(para, images, ""\)[\s\S]*?html\.push_str\("<\/td>"\);/.test(
    imported
  ),
  "the cell loop emits a block per paragraph and closes the cell itself"
);

const open = read(OPEN);
check(
  /scan_paragraphs\(xml\)/.test(open),
  "the open-for-editing path enumerates every w:p"
);
check(
  read(SCAN).indexOf('Piece::Text("<br>".to_string())') !== -1,
  "a w:br inside a cell paragraph becomes an explicit line break"
);

// ---------------------------------------------------------------------------
// Edit path: a caret inside a résumé cell belongs to the whole table block.
// The virtual editor rebuilds that one block on input and restores it on undo,
// so an edit and its undo can never take a cell paragraph out of its table.
const EDITOR = "botui/ui/suite/docs/modules/95_virtual_editor.js";
const SELECTION = "botui/ui/suite/docs/modules/95b_virtual_selection.js";

const tableBlock = model.blocks[1];
const cellShapes = tableBlock.html.split("<td").slice(1).map(function (cell) {
  return (cell.split("</td>")[0].match(/<p>/g) || []).length;
});
check(
  cellShapes.join("/") === "3/2",
  "the table block keeps the résumé shape: 3 paragraphs, then 2",
  cellShapes.join("/")
);

const cellTextOffset = tableBlock.text.indexOf("HELIX DYNAMICS");
const caretBlock = M.offsetToBlock(model, tableBlock.textStart + cellTextOffset);
check(
  caretBlock.index === 1 && caretBlock.offset === cellTextOffset,
  "a caret inside a cell resolves to the whole table block",
  JSON.stringify(caretBlock)
);

const editedTableHtml = tableBlock.html.replace(
  "HELIX DYNAMICS 2021 - PRESENT",
  "HELIX DYNAMICS 2021 - PRESENT (edited)"
);
const editedBlock = M.build(editedTableHtml);
check(
  editedTableHtml !== tableBlock.html &&
    editedBlock.blocks.length === 1 &&
    editedBlock.blocks[0].kind === "table" &&
    (editedBlock.blocks[0].html.match(/<p>/g) || []).length === 5,
  "an edit inside a cell rebuilds one table block with all five paragraphs",
  editedBlock.blocks.length + " block(s)"
);

const editModel = M.build(
  model.blocks[0].html + editedTableHtml + model.blocks[2].html
);
const editedArticleHtml = M.serialize(editModel);
check(
  editedArticleHtml ===
    ARTICLE.replace(
      "HELIX DYNAMICS 2021 - PRESENT",
      "HELIX DYNAMICS 2021 - PRESENT (edited)"
    ),
  "the edit changes only the one paragraph inside the cell"
);

const undoModel = M.build(
  editModel.blocks[0].html + tableBlock.html + editModel.blocks[2].html
);
check(
  M.serialize(undoModel) === ARTICLE,
  "undo restores the article, cell paragraphs included, byte for byte"
);

const editor = read(EDITOR);
check(
  /function applyBlockHtml[\s\S]*?M\.build\(html\)\.blocks\[0\]/.test(editor),
  "an input edit rebuilds exactly the one block the caret is in"
);
check(
  /blockFor[\s\S]*?closest\("\[data-vblock\]"\)/.test(read(SELECTION)),
  "a caret is resolved to its mounted block, never to an inner cell"
);
check(
  /function ensureMount[\s\S]*?ctrl\.mountWindow\(M\.windowFor/.test(read(SELECTION)),
  "a saved caret in an unmounted cell remounts around that block"
);

console.log(
  "\nissue #3811 docs table-cell paragraphs: " + passed + " passed, " + failed + " failed"
);
process.exit(failed ? 1 : 0);
