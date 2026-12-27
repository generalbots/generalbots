#!/usr/bin/env node
"use strict";
/* #4643 — the Vibe code dialog keeps its textarea fallback if AMD module load fails. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

let script;
let amdError;
let readyCalled = false;
const editorHost = { style: { display: "block" } };
const textarea = { style: { display: "none" }, value: "user code" };
const M = { __code: null, editorHost, textarea, state: { current: "main.rs", savedContent: "user code" } };
const window = { VibeDialogs: { __code: M }, monaco: null };
const document = {
  getElementById() { return null; },
  createElement() { return {}; },
  head: { appendChild(value) { script = value; } }
};
function amdRequire(_modules, onReady, onError) { amdError = onError; }
amdRequire.config = () => {};

vm.runInNewContext(fs.readFileSync(path.join(__dirname,
  "../vibe/dialog-code/02_monaco.js"), "utf8"), { window, document, require: amdRequire });
window.VibeDialogs.__code.loadMonaco(() => { readyCalled = true; });
assert.ok(script, "the AMD loader script is requested");
script.onload();
assert.strictEqual(typeof amdError, "function", "the AMD module error callback is registered");
amdError(new Error("editor.main failed"));
assert.strictEqual(editorHost.style.display, "none");
assert.strictEqual(textarea.style.display, "block");
assert.strictEqual(textarea.value, "user code", "fallback preserves the loaded source");
assert.strictEqual(readyCalled, false, "failed Monaco load cannot signal readiness");
console.log("issue 4643 AMD module failure fallback: PASS");
