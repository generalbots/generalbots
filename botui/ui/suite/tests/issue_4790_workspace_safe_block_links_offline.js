#!/usr/bin/env node
"use strict";
/* #4790 — block URLs with active schemes must not become clickable links. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/workspace/workspace-inline.js"), "utf8");
const start = source.indexOf("function blockType(");
const end = source.indexOf("\n    function renderBlocks", start);
assert.ok(start >= 0 && end > start, "block renderer remains isolated");

function makeNode(tagName) {
  return {
    tagName,
    dataset: {},
    children: [],
    attributes: {},
    className: "",
    textContent: "",
    appendChild(child) { this.children.push(child); },
    setAttribute(name, value) { this.attributes[name] = value; },
  };
}
const context = {
  document: { createElement: makeNode },
  wsT: (_key, fallback) => fallback,
  textOfRich: () => "",
};
vm.runInNewContext(source.slice(start, end) + "\nthis.blockNode = blockNode;", context);

const unsafe = context.blockNode({ type: "bookmark", content: { url: "javascript:alert(1)", caption: "Unsafe link" } }, 0);
assert.strictEqual(unsafe.children.length, 0);
assert.strictEqual(unsafe.textContent, "Unsafe link");
assert.strictEqual(unsafe.attributes["data-block-opaque"], "1");

const safe = context.blockNode({ type: "bookmark", content: { url: "https://example.test/page", caption: "Reference" } }, 1);
assert.strictEqual(safe.children.length, 1);
assert.strictEqual(safe.children[0].tagName, "a");
assert.strictEqual(safe.children[0].href, "https://example.test/page");
assert.strictEqual(safe.children[0].rel, "noopener noreferrer");

process.stdout.write("Workspace block URL checks passed\n");
