#!/usr/bin/env node
"use strict";
/* #4375 — creating a new chat tab must not prune the previous active tab. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/chat/modules/multichat/06_events.js", "utf8");
const start = source.indexOf("  function pruneTabs() {");
const end = source.indexOf("\n  var titlesSynced", start);
assert.ok(start >= 0 && end > start, "pruneTabs remains available");

function prune(tabs, activeId, currentSession) {
  const removedPanes = [];
  const MC = {
    tabs: {
      "tab-default": { pane: null },
      "tab-1": { pane: { parentNode: { removeChild() { removedPanes.push("tab-1"); } } } },
      "tab-2": { pane: { parentNode: { removeChild() { removedPanes.push("tab-2"); } } } },
      "tab-3": { pane: { parentNode: { removeChild() { removedPanes.push("tab-3"); } } } },
    },
  };
  const GBTabs = {
    state: { tabs: tabs.map(function (tab) { return Object.assign({}, tab); }), activeTabId: activeId },
    schedulePersist() {},
  };
  const window = {
    GBTabs,
    ChatState: { currentSessionId: currentSession },
    dispatchEvent() {},
  };
  const context = {
    window,
    GBTabs,
    MC,
    ChatState: window.ChatState,
    Date,
    setTimeout(fn) { fn(); },
    CustomEvent: function CustomEvent(name, init) { this.name = name; this.detail = init && init.detail; },
  };
  vm.runInNewContext(source.slice(start, end) + "\nthis.pruneTabs = pruneTabs;", context);
  context.pruneTabs();
  return { tabs: GBTabs.state.tabs, removedPanes, activeId: GBTabs.state.activeTabId };
}

const now = Date.now();
const first = prune([
  { id: "tab-default", title: "Default", sessionId: "default-session" },
  { id: "tab-1", title: "Chat 1", sessionId: "session-A", fresh: now },
  { id: "tab-2", title: "Chat 2", sessionId: null, fresh: now },
], "tab-2", "session-A");
assert.equal(
  JSON.stringify(first.tabs.map(function (tab) { return tab.id; })),
  JSON.stringify(["tab-default", "tab-1", "tab-2"]),
  "the just-previous active tab survives creating a new active tab",
);
assert.equal(JSON.stringify(first.removedPanes), "[]", "no chat pane is disposed");

const duplicateActive = prune([
  { id: "tab-default", title: "Default", sessionId: "default-session" },
  { id: "tab-1", title: "Chat 1", sessionId: "session-A" },
  { id: "tab-2", title: "Chat 2", sessionId: "session-A" },
], "tab-2", "session-A");
assert.equal(
  JSON.stringify(duplicateActive.tabs.map(function (tab) { return tab.id; })),
  JSON.stringify(["tab-default", "tab-2"]),
  "non-active duplicate of the active session is still pruned",
);

const duplicatePair = prune([
  { id: "tab-default", title: "Default", sessionId: "default-session" },
  { id: "tab-1", title: "Chat 1", sessionId: "session-X" },
  { id: "tab-2", title: "Chat 2", sessionId: "session-X" },
  { id: "tab-3", title: "Chat 3", sessionId: "session-Y" },
], "tab-3", "session-Y");
assert.equal(
  JSON.stringify(duplicatePair.tabs.map(function (tab) { return tab.id; })),
  JSON.stringify(["tab-default", "tab-1", "tab-3"]),
  "duplicate non-active sessions still collapse to one tab",
);

console.log("issue 4375 Chat tab preservation: PASS");
