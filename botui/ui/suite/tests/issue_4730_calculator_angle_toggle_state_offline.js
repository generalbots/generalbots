#!/usr/bin/env node
"use strict";
/* #4730 — DEG/RAD exposes its current toggle state to assistive technology. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/calculator/modules/02_render.js"), "utf8");
const attributes = {};
const button = {
  textContent: "",
  setAttribute(name, value) { attributes[name] = value; },
};
const box = {
  querySelector(selector) { return selector === "#gb-calc-angle" ? button : null; },
};
const app = { state: { angle: "deg", tab: "standard" } };
const context = {
  window: { GBCalc: app, GBCalcEngine: null },
  document: { getElementById: () => box },
};
vm.runInNewContext(source, context);

app.renderAngle();
assert.strictEqual(button.textContent, "DEG");
assert.strictEqual(attributes["aria-pressed"], "false");
app.state.angle = "rad";
app.renderAngle();
assert.strictEqual(button.textContent, "RAD");
assert.strictEqual(attributes["aria-pressed"], "true");

process.stdout.write("Calculator angle toggle state checks passed\n");
