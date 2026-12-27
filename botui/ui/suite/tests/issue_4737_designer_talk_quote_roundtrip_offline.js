#!/usr/bin/env node
"use strict";
/* #4737 — Designer TALK literals round-trip embedded quotes through BAS. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.join(__dirname, "../designer/designer-io.js"), "utf8");
const start = source.indexOf("function quoteBasicString(value) {");
const end = source.indexOf("\nfunction saveDesign()", start);
assert.ok(start >= 0 && end > start, "BASIC string helpers are defined");
const context = {};
vm.runInNewContext(source.slice(start, end) +
  "\nthis.quoteBasicString = quoteBasicString; this.parseBasicStringLiteral = parseBasicStringLiteral;", context);

for (const value of ["plain message", 'say "hi"', "a \"quoted\" answer"]) {
  const emitted = "TALK " + context.quoteBasicString(value);
  assert.strictEqual(context.parseBasicStringLiteral(emitted), value, `TALK literal round-trips: ${value}`);
}
assert.strictEqual(context.parseBasicStringLiteral("TALK answer + suffix"), null,
  "expressions remain distinguishable from quoted literals");
assert.strictEqual((source.match(/TALK \$\{quoteBasicString\(/g) || []).length, 2,
  "save and export both use the quote-safe serializer");
assert.match(source, /parseBasicStringLiteral\(trimmed\)/, "the BAS importer uses the matching parser");
console.log("issue 4737 Designer TALK quote round-trip: PASS");
