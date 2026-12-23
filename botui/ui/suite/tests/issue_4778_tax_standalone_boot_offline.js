#!/usr/bin/env node
"use strict";

/*
 * #4778 — tax.js booted with bare gbFormatDate/gbFormatDateTime/gbFormatCurrency
 * calls. The standalone Tax page does not load gb-datetime/gb-shared, so page
 * initialization threw ReferenceError and every use case was unreachable.
 * Run: node botui/ui/suite/tests/issue_4778_tax_standalone_boot_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const tax = read("botui/ui/suite/tax/tax.js");

assert.ok(tax.includes("function safeFormatDate("), "tax.js defines safeFormatDate");
assert.ok(tax.includes("function safeFormatDateTime("), "tax.js defines safeFormatDateTime");
assert.ok(tax.includes("function safeFormatCurrency("), "tax.js defines safeFormatCurrency");
assert.ok(!/(?<!window\.)(?<!typeof )\bgbFormatDate\s*\(/.test(tax), "no bare gbFormatDate call");
assert.ok(!/(?<!window\.)(?<!typeof )\bgbFormatDateTime\s*\(/.test(tax), "no bare gbFormatDateTime call");
assert.ok(!/(?<!window\.)(?<!typeof )\bgbFormatCurrency\s*\(/.test(tax), "no bare gbFormatCurrency call");

const currentDate = { textContent: "" };
const emptyList = Object.assign([], { forEach() {}, addEventListener() {} });
function makeElement() {
  return {
    style: {}, className: "", value: "", checked: false, hidden: false, dataset: {},
    textContent: "", innerHTML: "",
    classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
    addEventListener() {}, removeEventListener() {}, appendChild() {}, remove() {},
    setAttribute() {}, getAttribute() { return null; }, removeAttribute() {},
    querySelector() { return null; }, querySelectorAll() { return []; },
    closest() { return null; }, focus() {},
  };
}
const root = {
  querySelector(selector) { return selector === "#currentDate" ? currentDate : makeElement(); },
  querySelectorAll() { return emptyList; },
};
const documentStub = {
  currentScript: {},
  readyState: "complete",
  documentElement: { lang: "pt-BR" },
  querySelector() { return root; },
  querySelectorAll() { return emptyList; },
  getElementById() { return makeElement(); },
  createElement() { return makeElement(); },
  addEventListener() {},
};
const ctx = {
  console,
  window: null,
  document: documentStub,
  setTimeout,
  clearTimeout,
  fetch() {
    return Promise.resolve({
      ok: true,
      status: 200,
      json() { return Promise.resolve({ items: [], periods: [] }); },
      text() { return Promise.resolve("{}"); },
    });
  },
  Intl,
  Date,
  Promise,
  Number,
  String,
  Object,
  Array,
};
ctx.window = ctx;
vm.runInNewContext(tax, ctx, { filename: "tax.js" });

assert.ok(ctx.window.GBTax, "Tax app initialized and exposed window.GBTax");
assert.ok(currentDate.textContent && currentDate.textContent.length > 0,
  "currentDate rendered via fallback date formatter without gbFormatDate");
assert.ok(typeof ctx.window.GBTax.spedUnavailableReason === "function", "SPED API exposed");

console.log("issue 4778 Tax standalone boot fallback: PASS");
