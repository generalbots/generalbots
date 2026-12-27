#!/usr/bin/env node
"use strict";
/* #4833 — save payload measurements use UTF-8 bytes, including non-ASCII text. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/docs/modules/94d_virtual_revision.js", "utf8");
const window = { DocsLarge: { Virtual: { Model: {}, Editor: {} } } };
vm.runInNewContext(source, { window, Number, String, Math, Object, isFinite });
const modelApi = window.DocsLarge.Virtual.Model;
const model = { revision: 2, blocks: [{ id: "block-1", html: "<p>plain</p>" }] };
modelApi.captureSaveBase(model, 4);
model.blocks[0].html = "<p>Résumé 🌦</p>";

const result = modelApi.savePatch(model, { expectedVersion: 4 });
assert.ok(result && result.payload, "a changed block produces a delta payload");
assert.equal(
  result.bytes,
  Buffer.byteLength(JSON.stringify(result.payload), "utf8"),
  "the request byte count matches its UTF-8 JSON encoding"
);
assert.equal(
  result.fullBytes,
  Buffer.byteLength(model.blocks[0].html, "utf8"),
  "the full-body comparison uses UTF-8 bytes too"
);
assert.ok(result.bytes > JSON.stringify(result.payload).length, "multibyte text is not counted as UTF-16 units");
console.log("issue 4833 Docs UTF-8 payload bytes: PASS");
