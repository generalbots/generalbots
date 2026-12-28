#!/usr/bin/env node
"use strict";

// #4363 — an idle shell still has a live position after Find scrolls back.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const document = { readyState: "loading", addEventListener() {}, getElementById() { return null; } };
const window = { GBTerminalTabsView: { render() {} } };
const context = vm.createContext({ window, document, WebSocket: { OPEN: 1 } });
for (const name of ["terminal-find", "terminal-toolbar", "terminal"]) {
  const file = require.resolve("../js/" + name + ".js");
  vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
}
const app = window.GBTerminalTabs;
app.liveBtn = { addEventListener(type, fn) { this[type] = fn; } };
app.liveCount = {};
window.GBTerminalToolbar.bind(app);

function makeTab() {
  const active = { viewportY: 50, baseY: 50 };
  const term = {
    rows: 24, buffer: { active },
    onResize() {}, onData(fn) { this.data = fn; }, onScroll(fn) { this.scroll = fn; },
    focus() {}, select() {}, write() {},
    scrollToLine(row) { active.viewportY = row; this.scroll(row); },
    scrollToBottom() { this.scrollToLine(active.baseY); }
  };
  const tab = {
    term, pending: 0, state: "connected", pane: { classList: { toggle() {} } },
    ws: { readyState: 1, send() { assert.fail("navigation sent terminal input"); } },
    search: { matches: [{ row: 12, col: 0, len: 4 }] }
  };
  app.wireTab(tab);
  app.tabs.push(tab);
  return tab;
}

const first = makeTab();
const second = makeTab();
app.switchTab(0);
assert.equal(app.liveBtn.disabled, true);
window.GBTerminalFind.goto(app, first, 0);
assert.equal(first.term.buffer.active.viewportY, 4);
assert.equal(app.liveBtn.disabled, false, "Find must allow return before any new output");
assert.equal(app.liveCount.hidden, true);
app.switchTab(1);
assert.equal(app.liveBtn.disabled, true);
second.term.scrollToLine(20);
app.writeOutput(second, "other tab\n");
assert.equal(app.liveCount.textContent, "1 new");
app.switchTab(0);
assert.equal(app.liveBtn.disabled, false);
assert.equal(app.liveCount.hidden, true);
app.liveBtn.click();
assert.equal(first.term.buffer.active.viewportY, 50);
assert.equal(app.liveBtn.disabled, true);
assert.equal(second.term.buffer.active.viewportY, 20);
assert.equal(second.pending, 1);
app.switchTab(1);
second.term.scrollToBottom();
assert.equal(app.liveBtn.disabled, true);
assert.equal(second.pending, 0);
console.log("#4363 Terminal return to live output: PASS");
