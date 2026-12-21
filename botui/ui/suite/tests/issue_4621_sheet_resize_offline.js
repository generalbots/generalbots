#!/usr/bin/env node
"use strict";
/*
 * #4621 — Sheets resize wiring is rebound to fresh header/body nodes when
 * init() reopens a workbook and exposes hover grips, header menu, autofit and
 * persistence through /api/sheet/resize.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const widths = read("botui/ui/suite/sheet/js/modules-sheet-advanced/14_widths_b.js");
assert.match(widths, /g\.headerRow\.__gbDragResizeWired = true/);
assert.match(widths, /if \(g\.headerRow\.__gbDragResizeWired === true\) return;/);
for (const token of ["pointerdown", "pointermove", "dblclick", "contextmenu", "keydown", "autofitColumn", "showHeaderMenu", "/api/sheet/resize", "Math.round(Number(normalized.width))", "Math.round(Number(normalized.height))"]) {
  assert.ok(widths.includes(token), `widths missing ${token}`);
}
assert.match(read("botui/ui/suite/sheet/js/constants/03_grid_render.js"), /window\.SheetWidths\.apply\(\)/);
const css = read("botui/ui/suite/sheet/css/02_grid.css");
assert.match(css, /\.ss-col-head\.ss-resize-hover::after/);
assert.match(css, /\.ss-row-header\.ss-resize-hover::after/);
assert.match(css, /@media \(pointer: coarse\)/);
for (const loc of ["en","pt-BR","es","fr","de","it","ja","ko","ru","zh-CN"]) {
  const ftl = read(`botlib/locales/${loc}/sheet-controls.ftl`);
  for (const key of ["sheet-resize-hint","sheet-resize-grip-column","sheet-resize-grip-row","sheet-resize-column","sheet-autofit-column","sheet-reset-column"]) {
    assert.match(ftl, new RegExp(`^${key}\\s*=`, "m"), `${loc}: ${key}`);
  }
}
console.log("issue 4621 sheet resize affordances: PASS");
