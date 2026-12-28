#!/usr/bin/env node
"use strict";
/* #4753 — import dry-run and result summaries use translated catalog entries. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/memory/memory-modals.js"), "utf8");
const keys = [
  "memory-import-dry-run-complete",
  "memory-import-complete",
  "memory-import-created",
  "memory-import-updated",
  "memory-import-skipped",
  "memory-import-errors",
];
assert.match(source, /isDryRun\s*\?\s*memT\("memory-import-dry-run-complete"/);
assert.match(source, /memT\("memory-import-complete"/);
keys.slice(2).forEach((key) => assert.match(source, new RegExp('memT\\("' + key + '"')));
assert.doesNotMatch(source, /"(?:Dry run complete — nothing was written\.|Import complete\.|Created: |Updated: |Skipped: |Errors \()'/);

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = fs.readFileSync(path.join(root, "botlib/locales", locale, "memory.ftl"), "utf8");
  for (const key of keys) assert.match(catalog, new RegExp("^" + key + " = .+", "m"), `${locale}: ${key}`);
}

process.stdout.write("Memory import localization checks passed\n");
