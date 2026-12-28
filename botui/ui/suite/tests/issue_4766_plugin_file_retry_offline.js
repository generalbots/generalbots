#!/usr/bin/env node
"use strict";

/* #4766 — failed plugin file reads/validation must allow selecting the same file again. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const repo = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(repo,
  "botui/ui/suite/plugins/plugins-workflow.js"), "utf8");
const start = source.indexOf("    function clearUploadInput() {");
const end = source.indexOf("\n    function closePreview()", start);
assert.ok(start >= 0 && end > start, "upload retry handlers remain available");

function runFailure(kind) {
  const input = { value: "selected-manifest.json" };
  const statuses = [];
  function FileReader() {}
  FileReader.prototype.readAsText = function () {
    if (kind === "read") this.onerror();
    else {
      this.result = "{}";
      this.onload();
    }
  };
  const context = {
    el: (id) => id === "fileInput" ? input : null,
    supported: () => true,
    signingMissing: () => false,
    stateApi: {
      loadState: () => null,
      validateManifest: () => ({ error: "invalid manifest" }),
      setStatus: (message) => statuses.push(message),
    },
    t: (_key, fallback) => fallback,
    FileReader,
  };
  vm.runInNewContext(source.slice(start, end) +
    "\nthis.openPreview = openPreview;", context);
  context.openPreview({ name: "selected-manifest.json" });
  assert.strictEqual(input.value, "", `${kind} failure clears the input so the same file can be reselected`);
  assert.strictEqual(statuses.length, 1, `${kind} failure remains visible`);
}

runFailure("read");
runFailure("validation");
console.log("issue 4766 plugin file retry after failure: PASS");
