#!/usr/bin/env node
"use strict";
/* #4785 — late language-detection replies cannot overwrite the current source. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.join(__dirname, "../translation/modules/05_actions.js"), "utf8");
const start = source.indexOf("  function detectLanguage() {");
const end = source.indexOf("\n\n  function createGlossary()", start);
assert.ok(start >= 0 && end > start, "detectLanguage remains available");
let text = "";
const pending = [];
const host = { textContent: "" };
const select = { value: "" };
const A = {
  state: {},
  t: (key, params) => params ? `${key}:${params.language}` : key,
  setStatus() {},
};
const context = {
  A,
  api: { detect(value) {
    return new Promise((resolve, reject) => pending.push({ value, resolve, reject }));
  } },
  document: { getElementById(id) { return id === "trDetected" ? host : id === "trSourceLang" ? select : null; } },
  value() { return text; },
};
vm.runInNewContext("var detectSequence = 0;\n" + source.slice(start, end) +
  "\nthis.detectLanguage = detectLanguage;", context);

(async () => {
  text = "hola mundo";
  context.detectLanguage();
  text = "bonjour monde";
  context.detectLanguage();
  pending[1].resolve({ language: "fr", label: "French", confidence: 99 });
  await Promise.resolve();
  pending[0].resolve({ language: "es", label: "Spanish", confidence: 98 });
  await Promise.resolve();
  assert.strictEqual(A.state.detected.language, "fr", "the older response cannot replace the latest detection");
  assert.strictEqual(select.value, "fr", "the source-language control keeps the latest result");

  text = "deutscher Text";
  context.detectLanguage();
  text = "edited before the response";
  pending[2].resolve({ language: "de", label: "German", confidence: 97 });
  await Promise.resolve();
  assert.strictEqual(A.state.detected.language, "fr", "a response for changed source text is ignored");
  console.log("issue 4785 translation latest detection: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
