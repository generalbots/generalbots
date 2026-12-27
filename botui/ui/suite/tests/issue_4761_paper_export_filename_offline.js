#!/usr/bin/env node
"use strict";
/* #4761 — Paper export filenames support standard Content-Disposition forms. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/paper/partials/07_export_modal.html"), "utf8");
const start = source.indexOf("        function filenameFrom(headers, format) {");
const end = source.indexOf("\n\n        function exportAs", start);
assert.ok(start >= 0 && end > start, "Paper export filename parser remains isolated");
const context = {};
vm.runInNewContext(source.slice(start, end) + "\nthis.filenameFrom = filenameFrom;", context);
function headers(value) { return { get: name => name === "Content-Disposition" ? value : null }; }
assert.equal(context.filenameFrom(headers('attachment; filename="Meeting notes.pdf"'), "pdf"), "Meeting notes.pdf");
assert.equal(context.filenameFrom(headers("attachment; filename=paper.txt"), "txt"), "paper.txt");
assert.equal(context.filenameFrom(headers("attachment; filename*=UTF-8''minutes%20%E2%9C%93.docx"), "docx"), "minutes ✓.docx");
assert.equal(context.filenameFrom(headers('attachment; filename="../unsafe\\name.pdf"'), "pdf"), "name.pdf");
assert.equal(context.filenameFrom(headers("attachment; filename*=UTF-8''bad%2"), "pdf"), "paper.pdf");
console.log("issue 4761 paper export filename parsing: PASS");
