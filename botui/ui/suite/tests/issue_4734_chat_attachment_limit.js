#!/usr/bin/env node
"use strict";
/* #4734 — file picker and message send path share the 50 MB per-file limit. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const listeners = {};
const notifications = [];
const fileButton = { addEventListener() {} };
const chip = { style: {}, textContent: "", title: "", addEventListener() {} };
const fileInput = {
  value: "",
  files: [],
  addEventListener(name, handler) { listeners[name] = handler; },
  closest() { return null; }
};
const nodes = { fileBtn: fileButton, messageFile: fileInput, fileChip: chip };
const context = {
  window: { addEventListener() {} },
  document: {
    getElementById(id) { return nodes[id] || null; },
    addEventListener() {}
  },
  DataTransfer: function () {},
  formatAttachSize: (bytes) => bytes + " bytes",
  notify: (message, severity) => notifications.push({ message, severity }),
  gbT: (_key, fallback) => fallback
};

vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../chat/chat-session.js"), "utf8"),
  context
);

fileInput.files = [{ name: "sample.bin", size: 30 * 1024 * 1024 }];
listeners.change();
assert.strictEqual(notifications.length, 0, "a file under the send limit is accepted by the picker");
assert.strictEqual(chip.style.display, "inline-flex");

fileInput.files = [{ name: "large.bin", size: 50 * 1024 * 1024 + 1 }];
listeners.change();
assert.strictEqual(notifications.length, 1);
assert.match(notifications[0].message, /50 MB per file limit/);
assert.strictEqual(fileInput.value, "", "oversized selection is cleared");
console.log("issue 4734 Chat attachment limit: PASS");
