#!/usr/bin/env node
"use strict";

/*
 * #4204 — pivot preview must read the live grid after an edit instead of the
 * stale loaded workbook snapshot. Source-level regression for the shared
 * pivot context overlay.
 */

const fs = require("fs");
const path = require("path");
const SUITE = path.resolve(__dirname, "..");
const files = [
  path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "22c_pivot_shell.js"),
  path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "22_panels.js"),
];

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) passed += 1;
  else { failures.push(label); console.error("FAIL " + label); }
}

for (const file of files) {
  const source = fs.readFileSync(file, "utf8");
  check(source.includes("function liveWorksheet(sheet, index, inst)"), path.basename(file) + " defines liveWorksheet");
  check(source.includes("grid.cells.forEach(overlay)"), path.basename(file) + " overlays grid cells");
  check(source.includes("var worksheet = liveWorksheet(sheet, index, inst);"), path.basename(file) + " pivotContext uses the live worksheet");
}

if (failures.length) {
  console.error("#4204 pivot preview offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4204 pivot preview offline checks passed: " + passed);
