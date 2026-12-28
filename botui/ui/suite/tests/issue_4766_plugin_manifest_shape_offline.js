#!/usr/bin/env node
"use strict";
/* #4766 — reject malformed capability shapes before showing an install preview. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const state = fs.readFileSync(path.join(root, "botui/ui/suite/plugins/plugins-state.js"), "utf8");
const context = { window: {}, String, JSON, Array, Object };
vm.runInNewContext(state, context);
const api = context.window.GBPluginState((_key, fallback) => fallback);
assert.ok(api && typeof api.validateManifest === "function",
  "manifest validator remains available in the plugin state module");
const validateManifest = api.validateManifest;

const valid = {
  name: "Calendar tools",
  version: "1.0.0",
  permissions: ["calendar.read"],
  functions: [{
    name: "list_events",
    method: "GET",
    path: "/events",
    parameters: [{ name: "limit", param_type: "integer", required: false }],
  }],
};
assert.ok(validateManifest(JSON.stringify(valid)).manifest, "valid capability contract is accepted");
assert.match(validateManifest(JSON.stringify({ ...valid, functions: [{}] })).error, /Functions must include/,
  "a function missing its execution shape is refused");
assert.match(validateManifest(JSON.stringify({ ...valid, functions: [{ ...valid.functions[0], parameters: {} }] })).error,
  /Functions must include/, "parameters must be a list");
assert.match(validateManifest(JSON.stringify({ ...valid, functions: [{ ...valid.functions[0], method: "TRACE" }] })).error,
  /Functions must include/, "unsupported methods are rejected before upload");
assert.match(validateManifest(JSON.stringify({ ...valid, functions: [{ ...valid.functions[0], path: "/events/../admin" }] })).error,
  /Functions must include/, "traversal paths are rejected before upload");
assert.match(validateManifest(JSON.stringify({ ...valid, functions: [{ ...valid.functions[0], path: "events" }] })).error,
  /Functions must include/, "non-absolute paths are rejected before upload");
assert.match(validateManifest(JSON.stringify({ ...valid, permissions: [" "] })).error,
  /Permissions must be a list/, "blank permission names are refused");
assert.match(validateManifest(JSON.stringify({ ...valid, permissions: [2] })).error,
  /Permissions must be a list/, "non-string permission names are refused");

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const file = path.join(root, "botlib/locales", locale, "ui-app-workflows.ftl");
  const catalog = fs.readFileSync(file, "utf8");
  assert.match(catalog, /^plugins-invalid-functions = .+$/m, `${locale} has the function-shape message`);
  assert.match(catalog, /^plugins-invalid-permissions = .+$/m, `${locale} has the permission-shape message`);
}
console.log("issue 4766 plugin manifest capability validation: PASS");
