#!/usr/bin/env node
"use strict";
/* #4761 — Paper toolbar/export controls bind on first load even when partials arrive after scripts. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

function makeClassList() {
  const values = new Set();
  return {
    add(name) { values.add(name); },
    remove(name) { values.delete(name); },
    contains(name) { return values.has(name); },
    toggle(name) { if (values.has(name)) values.delete(name); else values.add(name); },
  };
}
function makeElement(attrs) {
  return {
    attrs: Object.assign({}, attrs || {}),
    listeners: {},
    dataset: {},
    classList: makeClassList(),
    nodeType: 1,
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    setAttribute(name, value) { this.attrs[name] = String(value); },
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    focus() { this.focused = (this.focused || 0) + 1; },
    contains() { return true; },
    closest() { return null; },
  };
}

const bold = makeElement({ "data-cmd": "bold" });
bold.dataset.cmd = "bold";
const exportBtn = makeElement({ id: "export-btn" });
const modal = makeElement({ id: "export-modal" });
modal.classList.add("hidden");
const toolbar = makeElement({ id: "editor-toolbar" });
toolbar.querySelectorAll = (selector) => (selector === "[data-cmd]" ? [bold] : []);
const editor = makeElement({ id: "editor-content" });
const scope = makeElement({ id: "paper-app" });
editor.closest = () => scope;
let controls = {};
scope.querySelector = (selector) => controls[selector] || null;
scope.querySelectorAll = () => [];
const documentListeners = {};
const documentStub = {
  currentScript: null,
  body: null,
  documentElement: null,
  querySelector() { return null; },
  querySelectorAll() { return []; },
  addEventListener(type, fn) { (documentListeners[type] = documentListeners[type] || []).push(fn); },
};

const formats = [];
const context = {
  document: documentStub,
  setTimeout,
  MutationObserver: function () { this.observe = () => {}; },
  window: {
    PaperActions: { restore() {} },
    gbFormat(cmd, value) { formats.push([cmd, value]); },
    __gbPaperTextColor: { bind() {} },
  },
};
context.window.document = documentStub;
context.window.__gbPaper = { boot() {} };
context.window.gbFormat = context.window.gbFormat;
context.gbFormat = (cmd, value) => { formats.push([cmd, value]); };
const source = read("botui/ui/suite/paper/modules/02_paper_toolbar.js");
vm.runInNewContext(source, context);
const app = context.window.__gbPaper;
assert.equal(typeof app.bindToolbar, "function", "toolbar module exposes bindToolbar");

const ctx = { editor, sidebar: null, aiPanel: null, slashMenu: null, hideSlashMenu() {}, executeSlashCommand() {}, insertTodo() {}, insertTable() {}, insertImage() {} };
app.bindToolbar(ctx);
assert.equal((bold.listeners.click || []).length, 0, "toolbar not yet loaded: no buttons exist");

// Simulate htmx inserting the toolbar/export partial after core initialization.
controls = {
  "#editor-toolbar": toolbar,
  "#export-btn": exportBtn,
  "#export-modal": modal,
  ".editor-content": editor,
};
(documentListeners["htmx:afterSwap"] || []).forEach((fn) => fn({ detail: { target: scope } }));
assert.equal((bold.listeners.click || []).length, 1, "afterSwap binds the late toolbar buttons");
assert.equal((exportBtn.listeners.click || []).length, 1, "afterSwap binds the late export button");

bold.listeners.click[0].call(bold);
assert.deepEqual(formats[0], ["bold", undefined], "Bold works on first load");
assert.ok(editor.focused >= 1, "Bold returns focus to the editor");

exportBtn.listeners.click[0].call(exportBtn);
assert.equal(modal.classList.contains("hidden"), false, "Export opens the modal on first load");

app.bindToolbar(ctx);
(documentListeners["htmx:afterSwap"] || []).forEach((fn) => fn({ detail: { target: scope } }));
assert.equal((bold.listeners.click || []).length, 1, "rebinding is idempotent");
assert.equal((exportBtn.listeners.click || []).length, 1, "export binding is idempotent");

const html = read("botui/ui/suite/paper/paper.html");
assert.match(html, /hx-swap="innerHTML"/, "partial slots swap innerHTML instead of racing outerHTML removal");
assert.ok(!html.includes('hx-swap="outerHTML"'), "no outerHTML partial slot remains");
assert.ok(html.includes("/suite/chat/chat-sanitize.js"), "Paper loads the shared sanitizer");
const statusPartial = read("botui/ui/suite/paper/partials/06_status_bar.html");
assert.ok(!statusPartial.includes("</main>"), "status partial does not close the shared main element");
assert.ok(!read("botui/ui/suite/paper/partials/02_toolbar.html").trimEnd().endsWith("-->"), "toolbar partial has no trailing sibling comment");
const actions = read("botui/ui/suite/paper/modules/03_paper_actions.js");
assert.ok(actions.includes('closest("#paperNextStepsBtn")'), "next-steps button uses late-safe delegation");
assert.ok(read("botui/ui/suite/paper/modules/15_paper_history.js").includes('loadHistory({ keepStatus: true })'),
  "history restore keeps its success message visible");
console.log("issue 4761 Paper toolbar race, htmx load slots and restore status: PASS");
