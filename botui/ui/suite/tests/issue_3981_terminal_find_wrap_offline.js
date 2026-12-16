#!/usr/bin/env node
"use strict";

/*
 * #3981 — Find missed a word split by a soft wrap when the terminal narrowed.
 * Loads the shipped js/terminal-find.js with a synthetic xterm buffer.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_3981_terminal_find_wrap_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SOURCE = path.resolve(__dirname, "../js/terminal-find.js");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function line(text, wrapped) {
  return {
    isWrapped: wrapped === true,
    length: text.length,
    translateToString() { return text; },
    getCell(column) {
      return { getChars() { return text[column] || ""; } };
    },
  };
}

function tab(rows) {
  return { term: { buffer: { active: { length: rows.length, getLine: (row) => rows[row] || null } } } };
}

const sandbox = { window: {}, console };
sandbox.window.console = console;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: SOURCE });
const find = sandbox.window.GBTerminalFind;
check(Boolean(find && typeof find.matches === "function"), "GBTerminalFind.matches is exposed");

// 1. The 20-column baseline: one physical row.
let hits = find.matches({}, tab([line("12345ALPHA", false)]), "ALPHA");
check(hits.length === 1 && hits[0].row === 0 && hits[0].col === 5,
  "20-column buffer finds ALPHA at row 0 column 5 (got " + JSON.stringify(hits) + ")");

// 2. The 8-column buffer: the same text split across a soft wrap.
hits = find.matches({}, tab([line("12345ALP", false), line("HA", true)]), "ALPHA");
check(hits.length === 1 && hits[0].row === 0 && hits[0].col === 5,
  "soft-wrapped ALPHA is still found at its exact source cell (got " + JSON.stringify(hits) + ")");

// 3. A control: an explicit newline remains a match boundary.
hits = find.matches({}, tab([line("12345", false), line("ALPHA", false)]), "ALPHA");
check(hits.length === 1 && hits[0].row === 1 && hits[0].col === 0,
  "explicit newline keeps ALPHA on the next line at column 0 (got " + JSON.stringify(hits) + ")");

// 4. Case-insensitive and repeated matches still work.
hits = find.matches({}, tab([line("alpha ALPHA", false)]), "alpha");
check(hits.length === 2 && hits[0].col === 0 && hits[1].col === 6,
  "both case-insensitive occurrences are reported (got " + JSON.stringify(hits) + ")");

console.log("issue_3981_terminal_find_wrap: " + passed + " checks passed");
