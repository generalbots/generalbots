#!/usr/bin/env node
"use strict";
/*
 * #4836 — offline regression for Paste Special modes, clipboard HTML/TSV
 * serialization, formula translation, dialog wiring and locale catalogs.
 * Run: node botui/ui/suite/sheet/tests/issue_4836_paste_special_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const P = require(path.join(SHEET, "js/sheet-paste-special.js"));

// --- mode parsing: four independent modes plus combinations ---
assert.deepStrictEqual(P.parseMode(""), { mode: "all", contents: "formulas", formats: true });
assert.deepStrictEqual(P.parseMode("all"), { mode: "all", contents: "formulas", formats: true });
assert.deepStrictEqual(P.parseMode("values"), { mode: "values", contents: "values", formats: false });
assert.deepStrictEqual(P.parseMode("formulas"), { mode: "formulas", contents: "formulas", formats: false });
assert.deepStrictEqual(P.parseMode("formats"), { mode: "formats", contents: null, formats: true });
assert.deepStrictEqual(P.parseMode("values+formats"), { mode: "values+formats", contents: "values", formats: true });
assert.deepStrictEqual(P.parseMode("formulas+formats"), { mode: "formulas+formats", contents: "formulas", formats: true });
assert.strictEqual(P.parseMode("mystery"), null);

// --- formula translation: relative refs, anchors, sheets, strings, functions ---
assert.strictEqual(P.translateFormula("=B2*2", 2, 1), "=C4*2");
assert.strictEqual(P.translateFormula("=$B$2+B2", 1, 1), "=$B$2+C3");
assert.strictEqual(P.translateFormula("=SUM(B2:B3)", 1, 0), "=SUM(B3:B4)");
assert.strictEqual(P.translateFormula("=Sheet1!B2+'Bob''s Data'!B2", 1, 1), "=Sheet1!C3+'Bob''s Data'!C3");
assert.strictEqual(P.translateFormula("=\"B2\"&B2", 1, 1), "=\"B2\"&C3");
assert.strictEqual(P.translateFormula("=LOG10(B2)", 1, 1), "=LOG10(C3)");
assert.strictEqual(P.translateFormula("=B2", 0, 0), "=B2");

// --- clipboard serialization keeps all three flavors, not flattened values ---
const source = [
  { row: 1, col: 1, value: "5", formula: "=B1+1", style: { font_weight: "bold", background: "#ff0000" }, format: "0.00" },
  { row: 1, col: 2, value: "plain", formula: null, style: null, format: null }
];
const payload = P.serializeRange(source, { startRow: 1, startCol: 1, endRow: 1, endCol: 2 });
assert.strictEqual(payload.version, 1);
assert.strictEqual(payload.type, "gb-sheet-clipboard");
assert.deepStrictEqual(payload.range, { start_row: 1, start_col: 1, end_row: 1, end_col: 2 });
assert.strictEqual(payload.cells.length, 2);
assert.strictEqual(payload.cells[0].formula, "=B1+1");
assert.strictEqual(payload.cells[0].format, "0.00");
assert.strictEqual(payload.cells[0].style.font_weight, "bold");
assert.strictEqual(payload.tsv, "5\tplain");
assert(payload.html.includes("data-formula=\"=B1+1\""));
assert(payload.html.includes("data-format=\"0.00\""));
assert(payload.html.includes("font-weight:bold"));
assert(payload.html.includes("background-color:#ff0000"));
assert(payload.html.includes(">5</td>"));
assert(payload.html.includes(">plain</td>"));

// TSV quoting round-trips tabs/newlines/quotes; blank trailing rows drop.
assert.deepStrictEqual(P.parseTsv("a\t\"b\tc\"\n\"x\ny\"\tz\n"), [["a", "b\tc"], ["x\ny", "z"]]);
assert.deepStrictEqual(P.parseTsv("\"a\"\"b\"\t1"), [["a\"b", "1"]]);

// --- plans: values drop formulas, formulas keep them, formats only presentation ---
const range = { startRow: 1, startCol: 1, endRow: 1, endCol: 2 };
const valuesPlan = P.buildPlan({
  mode: "values", startRow: 3, startCol: 2, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
assert.strictEqual(valuesPlan.mode, "values");
assert.strictEqual(valuesPlan.cells.length, 2);
const v0 = valuesPlan.cells[0];
assert.strictEqual(v0.ref, "C4");
assert.strictEqual(v0.hasValue, true);
assert.strictEqual(v0.isFormula, false);
assert.strictEqual(v0.formula, null);
assert.strictEqual(v0.value, "5", "values mode uses the displayed result");
assert.strictEqual(v0.hasFormat, false);
assert.strictEqual(v0.style, null);
assert.strictEqual(v0.format, null, "values mode never copies number formats");
assert.strictEqual(valuesPlan.cells[1].value, "plain");

const formulasPlan = P.buildPlan({
  mode: "formulas", startRow: 4, startCol: 2, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
const f0 = formulasPlan.cells[0];
assert.strictEqual(f0.ref, "C5");
assert.strictEqual(f0.isFormula, true);
assert.strictEqual(f0.formula, "=C4+1", "relative refs translate by paste offset");
assert.strictEqual(f0.hasFormat, false);
assert.strictEqual(f0.style, null);
assert.strictEqual(formulasPlan.cells[1].value, "plain", "constants still paste in formulas mode");
assert.strictEqual(formulasPlan.cells[1].isFormula, false);

const formatsPlan = P.buildPlan({
  mode: "formats", startRow: 1, startCol: 1, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
const t0 = formatsPlan.cells[0];
assert.strictEqual(t0.hasValue, false, "formats mode never writes values");
assert.strictEqual(t0.value, "");
assert.strictEqual(t0.isFormula, false);
assert.strictEqual(t0.formula, null);
assert.strictEqual(t0.hasFormat, true);
assert.strictEqual(t0.style.font_weight, "bold");
assert.strictEqual(t0.format, "0.00");
assert.strictEqual(formatsPlan.cells[1].hasFormat, true);
assert.strictEqual(formatsPlan.cells[1].style, null);

const allPlan = P.buildPlan({
  mode: "all", startRow: 1, startCol: 1, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
assert.strictEqual(allPlan.cells[0].hasValue, true);
assert.strictEqual(allPlan.cells[0].formula, "=B1+1");
assert.strictEqual(allPlan.cells[0].hasFormat, true);
assert.strictEqual(allPlan.cells[0].style.background, "#ff0000");

// Values + formats is a combination; protected destinations are skipped.
const combo = P.buildPlan({
  mode: "values+formats", startRow: 1, startCol: 1, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26, protectedRef: (ref) => ref === "B2"
});
assert.strictEqual(combo.mode, "values+formats");
assert.strictEqual(combo.cells.length, 1);
assert.strictEqual(combo.cells[0].ref, "C2");
assert.deepStrictEqual(combo.skipped, ["B2"]);
assert.strictEqual(combo.cells[0].value, "plain");
assert.strictEqual(combo.cells[0].hasFormat, true);

// Plain-text clipboard fallback reads formulas as formulas and values as values.
const tsvCells = P.fromTsv("=B1+1\tplain", 0, 0);
assert.strictEqual(tsvCells[0].formula, "=B1+1");
assert.strictEqual(tsvCells[0].value, "");
const textFormula = P.buildPlan({
  mode: "formulas", startRow: 2, startCol: 2, sourceCells: tsvCells, totalRows: 100, totalCols: 26
});
assert.strictEqual(textFormula.cells[0].formula, "=D3+1");
const textValues = P.buildPlan({
  mode: "values", startRow: 2, startCol: 2, sourceCells: tsvCells, totalRows: 100, totalCols: 26
});
assert.strictEqual(textValues.cells[0].isFormula, false);
assert.strictEqual(textValues.cells[0].value, "", "values mode does not retrieve a formula without a cached value");

// --- shipped UI/module source contracts ---
const html = read("botui/ui/suite/sheet/sheet.html");
assert(html.includes("sheet-paste-special.js"));
assert(html.includes("05c_paste_special.js"));
assert(html.includes("id=\"sheetPasteSpecialBtn\""));
assert(html.indexOf("sheet-paste-special.js") < html.indexOf("05_clipboard.js"));
assert(html.indexOf("05b_clipboard_paste.js") < html.indexOf("05c_paste_special.js"));

const clipboard = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05_clipboard.js");
assert(clipboard.includes("__gbClipboardPayload"));
assert(clipboard.includes("writeClipboardFlavors"));
assert(clipboard.includes("text/html"));
assert(clipboard.includes("e.altKey || e.shiftKey"));
assert(clipboard.includes("SheetPasteSpecial"));
const paste = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05b_clipboard_paste.js");
assert(paste.includes("SheetValidationPreflight") && paste.includes("snapshots.forEach"),
  "normal paste preflight/rollback from #4834 stays intact");
const dialog = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05c_paste_special.js");
assert(dialog.includes("sheet-paste-special-title"));
assert(dialog.includes("data-paste-mode"));
assert(dialog.includes("mode: \"all\"") || dialog.includes('["all"'));
assert(dialog.includes("/api/sheet/paste"));
assert(dialog.includes("sheet-paste-special-no-formats"));
assert(dialog.includes("SheetValidationPreflight") || dialog.includes("/api/sheet/paste"),
  "paste special goes through server/paste validation");

const rustPaste = read("botserver/crates/botsheet/src/handlers/paste.rs");
assert(rustPaste.includes("PasteContents::ValuesOnly"));
assert(rustPaste.includes("PasteContents::FormulasOrValues"));
assert(rustPaste.includes("formats_only"));
assert(rustPaste.includes("Unsupported paste mode"));
const rustHtml = read("botserver/crates/botsheet/src/handlers/paste_html.rs");
assert(rustHtml.includes("data-formula"));
assert(rustHtml.includes("data-format"));
assert(rustHtml.includes("mso-number-format"));
assert(rustHtml.includes("font-weight"));
assert(!rustHtml.includes("border: Some(s.to_string())"), "raw CSS is no longer shoved into border");

// --- dialog smoke: modes render, labels and aria wiring exist ---
const context = {
  console, Promise, Date, Math, JSON, Array, Object, String, Number, RegExp, Error,
  setTimeout, clearTimeout,
  document: undefined,
  navigator: {},
  __gbClipboardPayload: payload,
  __gbClipboard: payload.tsv,
  GBSheetPasteSpecial: P,
  SheetCore: { colName: P.colName, currentSheetId: () => "sheet-4836", wsIndex: () => 0 },
  SheetAdvanced: { getSelection: () => ({ startRow: 1, startCol: 1, endRow: 1, endCol: 1 }) },
  SheetVirtualGrid: { cells: new Map(), totalRows: 100, totalCols: 26 },
  SheetDefaults: { WORKSHEET_INDEX: 0 },
};
context.window = context;
context.globalThis = context;
vm.createContext(context);
vm.runInContext(dialog, context, { filename: "05c_paste_special.js" });
assert(context.SheetPasteSpecial && typeof context.SheetPasteSpecial.open === "function");
assert(typeof context.SheetPasteSpecial.readClipboard === "function");
assert(context.SheetPasteSpecial.readClipboard.toString().includes("payload"));

// --- all ten locale catalogs carry every key and placeholder variable ---
const required = [
  "sheet-paste-special-title", "sheet-paste-special-hint", "sheet-paste-special-ready",
  "sheet-paste-all", "sheet-paste-all-hint", "sheet-paste-values", "sheet-paste-values-hint",
  "sheet-paste-formulas", "sheet-paste-formulas-hint", "sheet-paste-formats",
  "sheet-paste-formats-hint", "sheet-paste-special-cancel", "sheet-paste-special-apply",
  "sheet-paste-special-applying", "sheet-paste-special-applied",
  "sheet-paste-special-refused", "sheet-paste-special-failed",
  "sheet-paste-special-empty", "sheet-paste-special-no-formats"
];
const locales = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
for (const locale of locales) {
  const ftl = read("botlib/locales/" + locale + "/sheet-paste-special.ftl");
  for (const key of required) {
    assert(new RegExp("^" + key.replace(/-/g, "\\-") + "\\s*=", "m").test(ftl),
      "missing " + key + " in " + locale);
  }
  assert(ftl.includes("$range") && ftl.includes("$count") && ftl.includes("$message"),
    "placeholders mirrored in " + locale);
}
const book = read("botbook/src/07-user-interface/apps/sheet.md");
assert(book.includes("Paste Special (values, formulas, formats)"));
assert(book.includes("Ctrl+Alt+V"));
assert(!/\|\s*`Ctrl\+Alt\+V`\s*\|\s*Paste Special\s*\|\s*\n\s*\|\s*`Alt\+Enter`/.test(book),
  "Ctrl+Alt+V is documented as implemented, not planned");
const apiDoc = read("botbook/src/08-rest-api-tools/sheets-api.md");
assert(apiDoc.includes('"formulas"') && apiDoc.includes("values+formats"));
console.log("#4836 offline checks passed");
