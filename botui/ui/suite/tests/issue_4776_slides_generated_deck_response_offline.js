#!/usr/bin/env node
"use strict";
/* #4776 — generation success requires an identifiable, non-empty deck. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const source = fs.readFileSync(require.resolve("../slides/modules/86_deck_prompt.js"), "utf8");
assert.match(source, /function hasGeneratedDeck\(result\)[\s\S]*?typeof deck\.id === "string"[\s\S]*?Array\.isArray\(deck\.slides\) && deck\.slides\.length > 0/,
  "generation response validation requires an id and at least one slide");
assert.match(source, /if\s*\(!hasGeneratedDeck\(result\)\)\s*throw/,
  "malformed successful HTTP responses follow the failure state");
assert.match(source, /Generated \{count\} slides\.[\s\S]*?loadDeckById\(deckId\)/,
  "success UI only follows validated deck adoption");
console.log("issue 4776 Slides generated deck response: PASS");
