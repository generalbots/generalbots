#!/usr/bin/env node
"use strict";
/* #4750 — certificate fields from the API are text, and malformed requirements do not abort the list. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const repo = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(repo, "botui/ui/suite/learn/learn-app.js"), "utf8");
const escapeMatch = source.match(/function escapeHtml\(value\) \{[\s\S]*?\n  \}/);
const renderMatch = source.match(/function renderCertifications\(\) \{[\s\S]*?\n  \}/);
assert.ok(escapeMatch && renderMatch, "certificate renderer and escaping helper exist");
const grid = { innerHTML: "" };
const context = {
  certifications: [null, {
    earned: true,
    name: "<img src=x onerror=alert(1)>",
    description: "<svg onload=alert(2)>",
    earned_date: "<script>alert(3)</script>",
    requirements: [null, { text: "<b>Finish</b>", completed: true }],
  }, { name: "Malformed", requirements: "not-an-array" }],
  document: { getElementById: (id) => id === "la-certs-grid" ? grid : null },
  t: (_key, fallback, params) => Object.keys(params || {}).reduce((text, key) =>
    text.replace("{" + key + "}", String(params[key])), fallback),
  learnIcon: () => "",
};
vm.runInNewContext(escapeMatch[0] + "\n" + renderMatch[0] +
  "\nthis.renderCertifications = renderCertifications;", context);
assert.doesNotThrow(() => context.renderCertifications(),
  "malformed rows and requirements do not abort certificate rendering");
assert.doesNotMatch(grid.innerHTML, /<img|<svg|<script|<b>/,
  "certificate text cannot create markup");
assert.match(grid.innerHTML, /&lt;img src=x onerror=alert\(1\)&gt;/,
  "certificate name is escaped");
assert.match(grid.innerHTML, /&lt;b&gt;Finish&lt;\/b&gt;/,
  "requirement text is escaped");
assert.match(grid.innerHTML, /&lt;script&gt;alert\(3\)&lt;\/script&gt;/,
  "earned date is escaped");
console.log("issue 4750 Learn certificate field rendering: PASS");
