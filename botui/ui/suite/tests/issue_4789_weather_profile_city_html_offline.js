#!/usr/bin/env node
"use strict";
/* #4789 — profile city restoration tolerates encoded text and attribute order. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../weather/weather.js"),
  "utf8"
);
const start = source.indexOf("  function cityFromProfileHtml(html) {");
const end = source.indexOf("\n\n  function persistCityToProfile(", start);
assert.ok(start >= 0 && end > start, "profile city parser remains isolated");

const context = {
  DOMParser: class {
    parseFromString(html, type) {
      assert.equal(type, "text/html");
      const tag = (String(html).match(/<input\b[^>]*>/i) || [""])[0];
      const name = (tag.match(/\bname=["']([^"']*)["']/i) || [])[1];
      const value = (tag.match(/\bvalue=["']([^"']*)["']/i) || [])[1] || "";
      return {
        querySelector(selector) {
          assert.equal(selector, 'input[name="location"]');
          return name === "location" ? { value: value.replace(/&amp;/g, "&") } : null;
        }
      };
    }
  }
};
vm.runInNewContext(source.slice(start, end) + "\nthis.parseCity = cityFromProfileHtml;", context);

assert.equal(
  context.parseCity('<input value="Porto &amp; Gaia" name="location">'),
  "Porto & Gaia"
);
assert.equal(context.parseCity('<input name="email" value="alice@example.test">'), "");

console.log("issue 4789 Weather profile city HTML parsing: PASS");
