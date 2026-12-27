"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../memory/memory-modals.js"),
  "utf8"
);
const start = source.indexOf("async function exportMemories() {");
const end = source.indexOf("\n\nfunction memNormalizeImportItems", start);
assert.ok(start >= 0 && end > start, "export action remains available");

let clicked = false;
let revoked = [];
let delayedRevoke = null;
const link = {
  click() { clicked = true; },
  remove() {},
};
const context = {
  Blob,
  URL: {
    createObjectURL() { return "blob:memory-export"; },
    revokeObjectURL(url) { revoked.push(url); },
  },
  Date,
  document: {
    body: { appendChild() {} },
    createElement(tag) {
      assert.equal(tag, "a");
      return link;
    },
  },
  memApi: async () => ({ items: [{ kind: "fact", content: "sample" }] }),
  memT: (_key, fallback) => fallback,
  memSetState() {},
  setTimeout(callback, delay) {
    assert.equal(delay, 2000);
    delayedRevoke = callback;
    return 1;
  },
};

vm.runInNewContext(source.slice(start, end) + "\nthis.exportMemories = exportMemories;", context);
(async () => {
  await context.exportMemories();
  assert.equal(clicked, true, "export starts a browser download");
  assert.deepEqual(revoked, [], "download URL stays valid after click dispatch");
  assert.equal(typeof delayedRevoke, "function", "URL cleanup is scheduled");
  delayedRevoke();
  assert.deepEqual(revoked, ["blob:memory-export"], "URL is eventually released");
  console.log("issue 4753 Memory export URL lifetime: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
