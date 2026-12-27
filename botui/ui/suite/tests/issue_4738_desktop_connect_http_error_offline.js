#!/usr/bin/env node
"use strict";

/* #4738: a denied desktop connect should retain the HTTP status in its toast. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const sourcePath = path.resolve(__dirname, "../desktop/vdi-modules/02_sessions.js");
const source = fs.readFileSync(sourcePath, "utf8");
const toasts = [];
const context = {
  window: {
    VDI: {
      toast(message, kind) { toasts.push({ message, kind }); },
      switchView() {},
      drawStatusScreen() {},
    },
  },
  document: { getElementById() { return null; } },
  fetch: async () => ({ ok: false, status: 403 }),
  Promise,
  Map,
  Set,
  Math,
  Date,
  JSON,
  String,
  Number,
  Array,
  Object,
  Error,
  console,
};
vm.runInNewContext(source, context, { filename: "vdi-sessions.js" });
context.window.VDI.startSession("192.0.2.1", 3389, "rdp");

setImmediate(() => {
  assert.strictEqual(toasts.length, 1);
  assert.match(toasts[0].message, /Could not connect: HTTP 403/);
  assert.strictEqual(toasts[0].kind, "error");
  console.log("issue 4738 desktop connect HTTP error: PASS");
});
