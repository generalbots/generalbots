"use strict";

// #3433 — page numbers are computed from the real article layout, keep their
// start number, and survive edits as fields/templates instead of fake text.
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MODULES = path.resolve(__dirname, "..", "docs", "modules");
var failures = [];
function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}
function fallbackTranslate(key, fallback, params) {
  var text = String(fallback == null ? key : fallback);
  if (!params) return text;
  return text.replace(/\{\s*\$?(\w+)\s*\}/g, function (match, name) {
    return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match;
  });
}

var stored = {};
function block(tagName, id, height, text) {
  var node = {
    tagName: tagName,
    id: id,
    textContent: text,
    children: [],
    attrs: {},
    classList: { contains: function () { return false; } },
    getBoundingClientRect: function () { return { height: height }; },
    offsetHeight: height,
    parentNode: null,
    getAttribute: function (name) { return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null; },
    setAttribute: function (name, value) { node.attrs[name] = value; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  };
  return node;
}

var article = {
  tagName: "ARTICLE",
  attrs: {},
  children: [],
  classList: { contains: function () { return false; } },
  getAttribute: function (name) { return Object.prototype.hasOwnProperty.call(article.attrs, name) ? article.attrs[name] : null; },
  setAttribute: function (name, value) { article.attrs[name] = value; },
  querySelector: function () { return null; },
  querySelectorAll: function () { return []; },
  contains: function () { return false; },
  ownerDocument: { createElement: function () { return block("DIV", "", 0, ""); } }
};
var first = block("H1", "sec-1", 400, "Introduction");
var second = block("P", "gb-block-1", 400, "Body text");
var third = block("H2", "sec-2", 400, "Second heading");
[first, second, third].forEach(function (node) { node.parentNode = article; });
article.children = [first, second, third];

var sandbox = {
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  Date: Date,
  JSON: JSON,
  Math: Math,
  localStorage: {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(stored, key) ? stored[key] : null; },
    setItem: function (key, value) { stored[key] = value; }
  },
  document: {
    querySelector: function () { return article; },
    querySelectorAll: function () { return []; },
    getElementById: function () { return null; },
    createElement: function () { return block("DIV", "", 0, ""); }
  }
};
sandbox.window = sandbox;
sandbox.gbT = fallbackTranslate;
sandbox.DocsNav = {
  readStore: function (name, fallback) {
    return Object.prototype.hasOwnProperty.call(stored, name) ? JSON.parse(stored[name]) : fallback;
  },
  writeStore: function (name, value) { stored[name] = JSON.stringify(value); return true; },
  getArticle: function () { return article; },
  tr: fallbackTranslate
};
[
  "42_structure_core.js",
  "43_structure_numbering.js",
  "44_structure_fields.js",
  "44b_page_numbers.js",
  "75_layout_state.js",
  "76_layout_geometry.js",
  "77_layout_rules.js",
  "78_layout_paginate.js",
  "79_layout_headers.js",
  "81_layout_nav_ui.js"
].forEach(function (name) {
  vm.runInNewContext(fs.readFileSync(path.join(MODULES, name), "utf8"), sandbox, { filename: name });
});

var NS = sandbox.DocsStructure;
check(!!NS, "DocsStructure is exposed");
if (!NS) process.exit(1);
NS.setPageConfig({ enabled: true, placement: "footer", start: 3, format: "page-n-of-total" });
sandbox.DocsLayout.loadState();

check(NS.pageTemplate({ format: "n" }) === "{page}", "the bare format stores a PAGE token");
check(NS.pageTemplate({ format: "page-n" }) === "Page {page}", "the page format stores a PAGE token with a label");
check(NS.pageTemplate({ format: "page-n-of-total" }) === "Page {page} of {pages}",
  "the page-of-total format stores PAGE and NUMPAGES tokens");

check(NS.label({ page: "7", number: "2.1", text: "Intro", prefix: "Figure" }, "page") === "7",
  "a page cross-reference renders the computed page");
check(NS.label({ page: "", number: "2.1", text: "Intro", prefix: "Figure" }, "page") === "",
  "a page cross-reference never invents a number");

var result = NS.paginateArticle();
check(!!result, "the article is paginated");
check(result.totalPages === 2, "three measured blocks flow onto two pages: " + (result && result.totalPages));
check(NS.pageMap["sec-1"] === 3, "the first page honours the starting number 3");
check(NS.pageMap["sec-2"] === 4, "the second page continues from 4");
check(NS.pageOf("sec-2") === "4", "pageOf returns the computed page for a target");

var config = NS.pageConfig();
check(config.start === 3 && config.placement === "footer" && config.format === "page-n-of-total",
  "the page numbering settings round-trip through the document store");

var unapplied = NS.prepareExport("pdf");
check(!!unapplied && unapplied.indexOf("not applied") !== -1,
  "configured but unapplied page numbering is disclosed before export");
check(NS.needsPagination(article) === false, "an article without page fields is not repaginated on every edit");

article.querySelector = function (selector) {
  if (selector.indexOf("data-gb-page-numbering") !== -1) return block("DIV", "footer", 20, "Page {page} of {pages}");
  if (selector === ".docs-footer-zone") return block("DIV", "footer", 20, "Page {page} of {pages}");
  return null;
};
article.querySelectorAll = function (selector) {
  if (selector === "[data-gb-field-format='page']") return [block("SPAN", "ref", 10, "4")];
  return [];
};
check(NS.prepareExport("pdf") === null, "an applied footer with no page references needs no PDF warning");
var notice = NS.prepareExport("html");
check(!!notice && notice.indexOf("does not paginate") !== -1,
  "an unpaged export discloses that page numbers are plain editor text");

if (failures.length) {
  console.log("\n" + failures.length + " failure(s)");
  process.exit(1);
}
console.log("\nall docs page-number checks passed");
