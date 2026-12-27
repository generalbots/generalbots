#!/usr/bin/env node
"use strict";
/* #4781 — AI response content is text, never executable ticket-app markup. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/tickets/tickets.js");
const start = source.indexOf("window.requestAiSuggestion = function");
const end = source.indexOf("\n    document.addEventListener(\"keydown\"", start);
assert.ok(start >= 0 && end > start, "AI suggestion renderer is present");
const renderer = source.slice(start, end);
assert.match(renderer, /detail\.textContent = String\(suggestion\)/,
  "server-provided reasoning and category values are inserted as text");
assert.match(renderer, /heading\.textContent = window\.gbT/, "heading is localized and inserted as text");
assert.match(renderer, /el\.replaceChildren\(card\)/, "the status region is rebuilt from DOM nodes");
assert.doesNotMatch(renderer, /el\.innerHTML\s*=.*suggestion/, "AI response is never concatenated into HTML");
for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/suite-tickets.ftl`);
  assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith("tickets-ai-suggestion =")).length, 1,
    `${locale} has one AI suggestion heading`);
}
assert.match(read("botbook/src/07-user-interface/apps/tickets.md"),
  /suggestion text is rendered as text/);
console.log("issue 4781 Tickets AI suggestion text rendering: PASS");
