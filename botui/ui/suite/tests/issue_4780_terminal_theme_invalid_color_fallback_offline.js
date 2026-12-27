"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/terminal/modules/00_terminal_theme.js", "utf8");
const start = source.indexOf("    function channels(cssColor) {");
const end = source.indexOf("\n\n    /* Resolve any CSS colour", start);
assert.ok(start >= 0 && end > start, "terminal canvas color conversion remains isolated");

let fillStyle = "#000000";
const ctx = {
  clearRect() {},
  fillRect() {},
  getImageData() { return { data: [10, 20, 30, 255] }; },
  get fillStyle() { return fillStyle; },
  set fillStyle(value) {
    if (value === "rgba(1, 2, 3, 0)" || value === "color(srgb 0.1 0.2 0.3)") {
      fillStyle = value === "color(srgb 0.1 0.2 0.3)" ? "rgba(10, 20, 30, 1)" : value;
    }
    // A browser ignores invalid CSS assignments and retains the previous value.
  },
};
const context = {
  document: { createElement() { return { getContext() { return ctx; } }; } },
  Number,
};
vm.runInNewContext("var canvas = null;\n" + source.slice(start, end) + "\nthis.channels = channels;", context);

assert.equal(context.channels("not-a-color"), "", "invalid token is rejected rather than read as stale paint");
assert.equal(context.channels("color(srgb 0.1 0.2 0.3)"), "rgba(10, 20, 30, 1.000)");

console.log("issue 4780 Terminal invalid theme color fallback: PASS");
