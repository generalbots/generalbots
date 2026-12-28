#!/usr/bin/env node
"use strict";
/* #4362 — a malformed or unreadable manifest can be selected again. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(
  path.join(root, "botui/ui/suite/plugins/plugins-workflow.js"),
  "utf8",
);
const clearStart = source.indexOf("    function clearUploadInput() {");
const clearEnd = source.indexOf("\n\n    function installButton()", clearStart);
const openStart = source.indexOf("    function openPreview(file) {");
const openEnd = source.indexOf("\n    function closePreview()", openStart);
assert.ok(clearStart >= 0 && clearEnd > clearStart && openStart > clearEnd && openEnd > openStart,
  "plugin upload retry helpers remain in the workflow");

function runFailure(kind) {
  const input = { value: "manifest.json" };
  const statuses = [];
  function FileReader() {}
  FileReader.prototype.readAsText = function () {
    if (kind === "read") {
      this.onerror();
    } else {
      this.result = "{}";
      this.onload();
    }
  };

  const context = {
    el: (id) => id === "fileInput" ? input : null,
    supported: () => true,
    signingMissing: () => false,
    stateApi: {
      loadState: () => "",
      validateManifest: () => ({ error: "invalid manifest" }),
      setStatus: (message) => statuses.push(message),
    },
    t: (_key, fallback) => fallback,
    FileReader,
  };
  vm.runInNewContext(
    source.slice(clearStart, clearEnd) +
      source.slice(openStart, openEnd) +
      "\nthis.openPreview = openPreview;",
    context,
  );
  context.openPreview({ name: "manifest.json" });
  assert.strictEqual(input.value, "", `${kind} failure clears the input for retry`);
  assert.deepStrictEqual(statuses, [kind === "read" ? "Upload failed" : "invalid manifest"],
    `${kind} failure remains visible without replacing the plugin list`);
}

runFailure("read");
runFailure("validation");
console.log("issue 4362 plugin manifest retry: PASS");
