#!/usr/bin/env node
"use strict";
/* #4767 — valid attachment paths may match inherited object property names. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/js/preview-window/02_files.js", "utf8");
const preview = {};
const context = { window: {}, document: { __gb_mod_preview_window: preview } };
vm.runInNewContext(source, context);

assert.deepEqual(
  Array.from(preview.siblingPaths(["constructor", "toString", "__proto__", "folder/a", "folder/a"])),
  ["constructor", "toString", "__proto__", "folder/a"],
  "prototype-like filenames are kept and ordinary duplicate paths are removed"
);
console.log("issue 4767 preview sibling paths with prototype names offline: PASS");
