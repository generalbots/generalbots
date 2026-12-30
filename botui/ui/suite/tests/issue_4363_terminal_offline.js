#!/usr/bin/env node
"use strict";

/* #4363 — offline terminal tab isolation, find navigation and disconnect/reconnect.
 * Run: node botui/ui/suite/tests/issue_4363_terminal_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const TERMINAL = fs.readFileSync(path.join(SUITE, "js/terminal.js"), "utf8");
const SESSION = fs.readFileSync(path.join(SUITE, "js/terminal-session.js"), "utf8");
const FIND = fs.readFileSync(path.join(SUITE, "js/terminal-find.js"), "utf8");
const TOOLBAR = fs.readFileSync(path.join(SUITE, "js/terminal-toolbar.js"), "utf8");
const created = [];
class FakeTerminal {
  constructor() { this.options = {}; this.buffer = { active: { viewportY: 0, baseY: 0 } }; this.writes = []; }
  open() {} loadAddon() {} onData(fn) { this.data = fn; } onResize() {} onScroll() {}
  focus() {} write(s) { this.writes.push(s); } dispose() {} clear() {}
  scrollToLine(n) { this.scrolled = n; } scrollToBottom() {} select(c, r, l) { this.selection = [c, r, l]; }
  clearSelection() {}
  static get instances() { return created; }
}
const document = {
  readyState: "complete", addEventListener() {},
  createElement() { return { dataset: {}, classList: { toggle() {} }, remove() {} }; },
  querySelector() { return null; }, getElementById() { return null; }
};
const window = { Terminal: FakeTerminal, location: { protocol: "http:", host: "localhost" },
  addEventListener() {}, removeEventListener() {}, setTimeout, clearTimeout };
const context = vm.createContext({ window, document, console, WebSocket: { OPEN: 1 }, setTimeout, clearTimeout });
vm.runInContext(SESSION, context);
vm.runInContext(FIND, context);
window.GBTerminalTabsView = { render() {}, stateText: (state) => state };
vm.runInContext(TOOLBAR, context);
vm.runInContext(TERMINAL, context);

// The callbacks belonging to a deliberately closed socket are detached before
// close(), so a delayed onclose cannot clear/schedule work against a new socket.
assert.match(TERMINAL, /ws\.onopen = ws\.onmessage = ws\.onerror = ws\.onclose = null;/);
assert.match(TERMINAL, /search: \{ query: "", matches: \[\], index: -1 \}/);
assert.match(SESSION, /tab\.preReady = \[\];/);
assert.match(SESSION, /if \(tab\.intentional \|\| tab\.failureShown/);
assert.match(SESSION, /if \(stateName === "ready"\) \{[\s\S]*?tab\.attempts = 0;/);
assert.match(TERMINAL, /previous commands are not resent/);

// Search state is stored on each tab and navigation selects the active tab's match.
const line = (value) => ({ isWrapped: false, length: value.length,
  translateToString: () => value, getCell: (col) => ({ getChars: () => value[col] }) });
function tab(text) { return { term: { buffer: { active: { length: 1, getLine: () => line(text) } },
  rows: 24, scrollToLine(n) { this.scrolled = n; }, select(c, r, l) { this.selection = [c, r, l]; } },
  search: { query: "", matches: [], index: -1 } }; }
const one = tab("alpha beta alpha"), two = tab("beta only");
const app = { activeTab: () => one, findBar: { hidden: false }, findInput: { value: "alpha" }, findCount: { textContent: "" } };
const matches = window.GBTerminalFind.matches(app, one, "alpha");
assert.strictEqual(matches.length, 2);
one.search = { query: "alpha", matches, index: 0 };
window.GBTerminalFind.step(app, 1);
assert.strictEqual(one.term.selection[0], 11);
window.GBTerminalFind.step(app, -1);
assert.strictEqual(one.term.selection[0], 0);
assert.strictEqual(window.GBTerminalFind.matches(app, two, "alpha").length, 0);

// Disconnect acts only on its selected tab, preserves scrollback, and makes
// reconnect an explicit one-tab action with input disabled until the new shell.
function socket() {
  return { readyState: 1, onopen() {}, onmessage() {}, onerror() {}, onclose() {},
    closed: 0, close() { this.closed += 1; }, send() { assert.fail("unexpected terminal input"); } };
}
function terminalTab(label) {
  const output = [];
  return {
    label, state: "connected", generation: 0, disposed: false,
    term: { options: {}, buffer: { active: { viewportY: 2, baseY: 2 } },
      write: (text) => output.push(String(text)), focus() {} },
    output, ws: socket(), sessionId: null, pending: 0,
    search: { query: "", matches: [], index: -1 }
  };
}
const terminalApp = window.GBTerminalTabs;
const firstShell = terminalTab("first");
const otherShell = terminalTab("other");
terminalApp.tabs = [firstShell, otherShell];
terminalApp.active = 0;
const oldSocket = firstShell.ws;
terminalApp.disconnect();
assert.strictEqual(firstShell.state, "disconnected");
assert.strictEqual(firstShell.term.options.disableStdin, true);
assert.ok(firstShell.output.join("").includes("Disconnected."));
assert.strictEqual(firstShell.ws, null);
assert.strictEqual(oldSocket.closed, 1);
assert.strictEqual(oldSocket.onclose, null);
assert.strictEqual(otherShell.state, "connected");
assert.strictEqual(otherShell.ws.readyState, 1);

let reconnects = 0;
const realConnect = window.GBTerminalSession.connect;
window.GBTerminalSession.connect = (owner, selected) => {
  reconnects += 1;
  assert.strictEqual(owner, terminalApp);
  assert.strictEqual(selected, firstShell);
};
terminalApp.reconnect();
assert.strictEqual(reconnects, 1);
assert.strictEqual(firstShell.intentional, false);
assert.strictEqual(firstShell.term.options.disableStdin, true);
assert.strictEqual(otherShell.state, "connected");
window.GBTerminalSession.connect = realConnect;
console.log("#4363 terminal offline checks passed");
