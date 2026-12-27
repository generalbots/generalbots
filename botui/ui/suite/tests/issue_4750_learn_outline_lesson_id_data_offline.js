#!/usr/bin/env node
"use strict";
/* #4750 — API-provided lesson IDs must not enter an inline JavaScript handler. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/learn/learn-enroll.js");
const start = source.indexOf("function outlineHtml(course)");
const end = source.indexOf("\n  function renderPreview", start);
assert.ok(start >= 0 && end > start, "lesson outline renderer is present");
const renderer = source.slice(start, end);
assert.match(renderer, /data-learn-lesson-id=.*escapeHtml\(lesson\.id\)/,
  "lesson IDs are HTML-escaped into data attributes");
assert.doesNotMatch(renderer, /onclick=.*lesson\.id/, "lesson IDs do not form inline JavaScript");
assert.match(source, /function bindOutlineActions[\s\S]*?closest\("\[data-learn-lesson-id\]"\)[\s\S]*?openLesson\(button\.getAttribute\("data-learn-lesson-id"\)\)/,
  "delegated clicks open the ID carried by the selected outline button");
assert.match(source, /api = context \|\| \{\};\s*bindOutlineActions\(\)/,
  "the outline handler is installed when Learn initializes");
assert.match(read("botbook/src/07-user-interface/apps/learn.md"),
  /Lesson-outline buttons carry their lesson IDs as escaped data values/);
console.log("issue 4750 Learn outline lesson ID handling: PASS");
