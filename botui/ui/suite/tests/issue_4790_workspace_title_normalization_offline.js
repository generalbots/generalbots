#!/usr/bin/env node
"use strict";
/* #4790 — the page title input should match the value saved by the server. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/workspace/workspace-inline.js"), "utf8");
const match = source.match(/function normalizedPageTitle\(value\) \{[\s\S]*?\n    \}/);
assert.ok(match, "title normalization helper is present");
const normalize = new Function("wsT", `${match[0]}; return normalizedPageTitle;`)(
  (key, fallback) => key === "workspace-untitled" ? "Untitled" : fallback);
assert.strictEqual(normalize("  Project plan  "), "Project plan", "saved titles are trimmed");
assert.strictEqual(normalize("  \t "), "Untitled", "blank titles normalize to the localized default");
assert.strictEqual(normalize(null), "Untitled", "missing title values normalize safely");
assert.match(source, /var editedValue = title\.value;[\s\S]*?var savedValue = normalizedPageTitle\(editedValue\);[\s\S]*?savePage\(\{ title: savedValue \}, targetPageId\)\.then/,
  "the displayed title updates only after the normalized value is saved");
assert.match(source, /title\.value === editedValue\) title\.value = savedValue/,
  "a newer title draft is not overwritten by an older save response");
assert.match(source, /savePage\(\{ title: savedValue \}, targetPageId\)\.then\(function \(\) \{[\s\S]*?refreshSidebar\(\);/,
  "a confirmed title save refreshes the page tree without waiting for reload");
assert.match(source, /savePage\(\{ title: savedValue \}, targetPageId\)\.then\(function \(\) \{[\s\S]*?if \(title\.value === editedValue\) title\.value = savedValue;/,
  "a confirmed title save reconciles the input only when the draft is unchanged");
console.log("issue 4790 Workspace title normalization: PASS");
