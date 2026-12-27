"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/people/modules/people-io.js", "utf8");
const start = source.indexOf("    function peopleT(key, fallback, params) {");
const end = source.indexOf("\n\n    function exportParameters()", start);
assert.ok(start >= 0 && end > start, "People import-review translation helper remains available");

const window = { gbT(_key, fallback) { return fallback; } };
const context = { window };
vm.runInNewContext(source.slice(start, end) + "\nthis.peopleT = peopleT;", context);
assert.equal(
  context.peopleT("people-import-review-row", "Line {line}: {values}", { line: 4, values: "no email" }),
  "Line 4: no email"
);
window.gbT = () => "Linha {$line}: {$values}";
assert.equal(
  context.peopleT("people-import-review-row", "Line {line}: {values}", { line: 7, values: "sem e-mail" }),
  "Linha 7: sem e-mail"
);

console.log("issue 4762 People import review interpolation: PASS");
