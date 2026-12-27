#!/usr/bin/env node
"use strict";

/*
 * #4204 — standalone Sheets modals must sit above the grid. The shared
 * standalone bootstrap has to load the layout token scale (--z-modal etc.),
 * otherwise advanced chart/pivot dialogs use z-index:auto and controls are
 * not clickable in a browser. Loaded by the shared standalone bootstrap so
 * both Docs and Sheets resolve the same z-index scale.
 */

const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const bootstrap = fs.readFileSync(
  path.join(ROOT, "botui", "ui", "suite", "js", "standalone-security-bootstrap.js"),
  "utf8"
);
const tokens = fs.readFileSync(
  path.join(ROOT, "botui", "ui", "suite", "css", "standalone-layout-tokens.css"),
  "utf8"
);
const sheetCss = fs.readFileSync(
  path.join(ROOT, "botui", "ui", "suite", "sheet", "css", "10_charting.css"),
  "utf8"
);

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) passed += 1;
  else { failures.push(label); console.error("FAIL " + label); }
}

check(bootstrap.includes('href="/suite/css/standalone-layout-tokens.css"'), "bootstrap loads standalone layout tokens");
check(/--z-modal:\s*1300\s*;/.test(tokens), "layout tokens define --z-modal");
check(/--z-modal-backdrop:\s*1200\s*;/.test(tokens), "layout tokens define --z-modal-backdrop");
check(/--z-dropdown:\s*1000\s*;/.test(tokens), "layout tokens define --z-dropdown");
check(/--text-2xs:\s*var\(--id-text-xs\)/.test(tokens), "layout tokens alias --text-2xs");
check(sheetCss.includes("z-index: var(--z-modal)"), "charting dialog consumes --z-modal");

if (failures.length) {
  console.error("#4204 standalone charting layer checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4204 standalone charting layer checks passed: " + passed);
