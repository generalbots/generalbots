#!/usr/bin/env node
"use strict";

/*
 * #3933 — the Vibe entry still loaded a second, parallel code editor
 * (five dialog-code modules, a Monaco host and a global Ctrl+S listener)
 * while the visible Editor command opens the shared Editor. The parallel
 * implementation is retired; this guard keeps it from coming back.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_3933_vibe_single_editor_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "../../..");

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function read(relative) {
  return fs.readFileSync(path.join(ROOT, relative), "utf8");
}

const partial = read("botui/ui/suite/partials/vibe.html");
const toolbar = read("botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js");
const dialogs = read("botui/ui/suite/vibe/vibe-dialogs.js");
const runContext = read("botui/ui/suite/vibe/vibe-run-context.js");

check(!/dialog-code\//.test(partial), "the Vibe entry loads no dialog-code module");
check(!/vibe-code-editor|vibeCodeFileList|vibeMonacoHost/.test(partial),
  "the Vibe entry ships no parallel code-editor host");
check(/openSharedApp\("editor"/.test(toolbar), "the visible Editor command opens the shared Editor");
check(/register\("db"/.test(read("botui/ui/suite/vibe/dialog-db/99_register.js")),
  "the dialog host still registers the retained Database dialog");
check(!/register\(\s*"code"/.test(dialogs), "the dialog host does not register a code dialog");
check(/code && code\.state && code\.state\.current/.test(runContext),
  "the run-context reader guards the retired code dialog state");

console.log("issue_3933_vibe_single_editor: " + passed + " checks passed");
