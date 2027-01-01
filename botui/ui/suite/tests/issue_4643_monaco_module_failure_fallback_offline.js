#!/usr/bin/env node
"use strict";
/* #4643 — the Vibe code dialog keeps its textarea fallback if the local editor engine fails. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

let script;
const editorHost = { style: { display: "block" } };
const textarea = { style: { display: "none" }, value: "user code" };
const M = { editorHost, textarea };
const window = { VibeDialogs: { __code: M } };
const document = {
  getElementById() { return script || null; },
  createElement() { return { remove() { script = null; } }; },
  head: { appendChild(value) { script = value; } }
};

vm.runInNewContext(fs.readFileSync(path.join(__dirname,
  "../vibe/dialog-code/02_editor_engine.js"), "utf8"), { window, document });
let loadResult = null;
M.loadEditorEngine((ok) => { loadResult = ok; if (!ok) M.useTextareaFallback(); });
assert.ok(script, "the local editor loader script is requested");
assert.match(script.src, /editor-engine-loader\.js$/);
script.onerror();
assert.strictEqual(loadResult, false, "loader failure reports false");
assert.strictEqual(editorHost.style.display, "none");
assert.strictEqual(textarea.style.display, "block");
assert.strictEqual(M.getValue(), "user code", "fallback preserves the loaded source");
assert.strictEqual(script, null, "failed script tag is removed for retry");
let ready = false;
M.loadEditorEngine((ok) => { ready = ok; });
window.GBEditorEngine = {};
script.onload();
assert.strictEqual(ready, true, "retry can succeed once the engine is available");
console.log("issue 4643 Vibe editor engine failure fallback: PASS");
