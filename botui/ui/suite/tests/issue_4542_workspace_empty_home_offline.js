#!/usr/bin/env node
"use strict";
/* #4542 — the empty Workspace home must actually be visible with no page selected. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/workspace/workspace-inline.js");
const helper = source.match(/function setWorkspaceHomeVisible\(visible\) \{[\s\S]*?\n    \}/);
assert.ok(helper, "workspace empty-home visibility helper exists");

function node() {
  const classes = new Set(["hidden"]);
  return { classes, classList: { toggle(name, active) { if (active) classes.add(name); else classes.delete(name); } } };
}
const home = node();
const pageContent = node();
const sandbox = { document: { getElementById(id) { return id === "empty-state" ? home : id === "page-content" ? pageContent : null; } } };
const setHomeVisible = vm.runInNewContext(`${helper[0]}\nsetWorkspaceHomeVisible;`, sandbox);
setHomeVisible(true);
assert.strictEqual(home.classes.has("hidden"), false, "home is visible when no page is selected");
assert.strictEqual(pageContent.classes.has("hidden"), true, "editor is hidden on the empty home");
setHomeVisible(false);
assert.strictEqual(home.classes.has("hidden"), true, "home hides after selecting a page");
assert.strictEqual(pageContent.classes.has("hidden"), false, "editor returns after selecting a page");

assert.match(source, /if \(first\) openWorkspacePage\(first\.dataset\.pageId\);\s*else setWorkspaceHomeVisible\(true\);/,
  "empty page-tree response reveals the home");
assert.match(source, /currentPageId = pageId;[\s\S]*?setWorkspaceHomeVisible\(false\);/,
  "successful page open hides the home");
assert.match(read("botui/ui/suite/workspace/workspace-inline.css"), /\.page-content\.hidden\s*\{\s*display:\s*none;/,
  "hidden editor state has a layout rule");
assert.match(read("botbook/src/07-user-interface/apps/workspace.md"),
  /When no page is selected, Workspace shows shortcuts for enabled apps/);
console.log("issue 4542 Workspace empty home visibility: PASS");
