#!/usr/bin/env node
"use strict";

/*
 * #3684 — the Notepad command bar must not overflow between the phone
 * breakpoint and the full desktop: the compact window wraps its secondary
 * controls instead of pushing Delete past the right edge.
 *
 * Run: node botui/ui/suite/tests/issue_3684_notepad_bar_wrap_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const css = fs.readFileSync(path.join(ROOT, "botui/ui/suite/notepad/notepad.css"), "utf8");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

check(/@media\s*\(max-width:\s*900px\)\s*\{[\s\S]*?\.gb-notepad-bar\s*\{[^}]*flex-wrap:\s*wrap/.test(css),
  "the command bar wraps from 900px so secondary controls stay on screen");
check(/@media\s*\(max-width:\s*900px\)\s*\{[\s\S]*?\.gb-notepad-select\s*\{[^}]*max-width:\s*none/.test(css),
  "the filename select shares the wrapped row");
check(/\.gb-notepad-text\s*\{[^}]*font-family:\s*var\(--id-font-mono\)/.test(css),
  "the writing surface keeps plain monospace text");

console.log("issue_3684_notepad_bar_wrap: " + passed + " checks passed");
