#!/usr/bin/env node
"use strict";
/* #4762 — parse quoted CSV records across physical lines before importing. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/people/modules/people-io.js"), "utf8");
const start = source.indexOf("        function parseCsvRecords(text) {");
const end = source.indexOf("\n\n        window.importCsv", start);
assert.ok(start >= 0 && end > start, "CSV record parser remains in the import path");
const context = { String };
vm.runInNewContext(source.slice(start, end) + "\nthis.parseCsvRecords = parseCsvRecords;", context);

const parsed = context.parseCsvRecords(
  'first name,last name,email,company\r\nAda,Lovelace,ada@example.test,"Analytical\r\nEngines, Ltd."\r\nGrace,Hopper,grace@example.test,"Navy ""Code"" Office"\r\n'
);
assert.strictEqual(parsed.errorLine, 0, "valid quoted multiline CSV parses");
assert.deepStrictEqual(JSON.parse(JSON.stringify(parsed.records)), [
  { line: 1, fields: ["first name", "last name", "email", "company"] },
  { line: 2, fields: ["Ada", "Lovelace", "ada@example.test", "Analytical\nEngines, Ltd."] },
  { line: 4, fields: ["Grace", "Hopper", "grace@example.test", 'Navy "Code" Office'] },
]);
const malformed = context.parseCsvRecords('first name,email\nAda,"ada@example.test');
assert.strictEqual(malformed.records.length, 0, "unclosed quoted fields do not yield partial rows");
assert.strictEqual(malformed.errorLine, 2, "malformed CSV reports the quoted field start line");
assert.match(source, /people-import-csv-invalid/, "the importer reports malformed CSV before creating contacts");
assert.match(source, /records\[i\]\.fields\.join\(", "\)\.slice\(0, 120\)/, "review fallback uses the parsed record");
assert.doesNotMatch(source, /lines\[i\]/, "the importer no longer references physical-line rows");

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = fs.readFileSync(path.join(root, "botlib/locales", locale, "contacts.ftl"), "utf8");
  assert.match(catalog, /^people-import-csv-invalid = .+\{ \$line \}.+$/m, `${locale} has the CSV error message`);
}
console.log("issue 4762 people multiline CSV import: PASS");
