#!/usr/bin/env node
"use strict";
/* #4777 — catalog category values are data, not markup. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../store/store-nav.js"), "utf8");
const window = {};
const document = { activeElement: null };
vm.runInNewContext(source, { window, document, Array, String });
const nav = {
  innerHTML: "",
  querySelectorAll() { return []; },
};
const payload = '\"><img src=x onerror=alert(1)>';
window.GBStoreNav.render(nav, [{ category: payload }], "all", () => {});
assert.ok(nav.innerHTML.includes("&quot;&gt;&lt;img src=x onerror=alert(1)&gt;"),
  "category label is escaped as text");
assert.ok(!nav.innerHTML.includes('<img src=x'), "catalog cannot inject markup into category navigation");
console.log("issue 4777 Store category markup escaping: PASS");
