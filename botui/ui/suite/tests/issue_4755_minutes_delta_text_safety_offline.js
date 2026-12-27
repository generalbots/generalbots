#!/usr/bin/env node
"use strict";
/* #4755 — minutes delta text must stay text, never become executable markup. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/minutes/modules/13_delta.js"), "utf8");
const appended = [];
function element(tagName) {
  return {
    tagName,
    textContent: "",
    children: [],
    appendChild(child) { this.children.push(child); },
  };
}
const host = { appendChild(node) { appended.push(node); } };
let apply;
const context = {
  window: { GBDocDelta: { register(_name, handler) { apply = handler; } } },
  document: { querySelector: () => host, createElement: element },
};
vm.runInNewContext(source, context);
assert.strictEqual(typeof apply, "function");

const title = '<img src=x onerror="run()">';
const text = "<script>run()</script>";
apply({ ops: [{ op: "append_section", title, text }] });
assert.strictEqual(appended.length, 1);
assert.deepStrictEqual(appended[0].children.map((child) => child.tagName), ["h3", "p"]);
assert.strictEqual(appended[0].children[0].textContent, title);
assert.strictEqual(appended[0].children[1].textContent, text);

process.stdout.write("Minutes delta text safety checks passed\n");
