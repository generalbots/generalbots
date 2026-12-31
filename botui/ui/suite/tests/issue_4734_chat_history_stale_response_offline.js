#!/usr/bin/env node
"use strict";
/* #4734 — a late history response cannot replace the newly selected session. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/chat/chat-session.js", "utf8");
const start = source.indexOf("  function loadSessionHistory(sessionId, replace) {");
const end = source.indexOf("\n  }", start) + "\n  }".length;
assert.ok(start >= 0 && end > start, "history loader remains available");
const moreStart = source.indexOf("  function loadMoreHistory(sessionId) {");
const moreEnd = source.indexOf("\n  window.loadMoreHistory", moreStart);
assert.ok(moreStart >= 0 && moreEnd > moreStart, "history pagination loader remains available");

const content = [];
const pane = {
  get childElementCount() { return content.length; },
  set innerHTML(value) { if (value === "") content.length = 0; }
};
const pending = {};
const ChatState = {};
const context = {
  ChatState,
  window: { GBChatVirtual: null },
  document: {
    getElementById(id) { return id === "messages" ? pane : null; },
    createElement() { throw new Error("stale page must not create a temporary pane"); },
    body: { appendChild() { throw new Error("stale page must not append a temporary pane"); } }
  },
  fetchSessionHistory(sessionId) {
    const key = sessionId + ":" + (arguments[1] || 0);
    return Promise.resolve({ ok: true, json() {
      return new Promise(resolve => { pending[key] = resolve; });
    } });
  },
  renderHistoryMessages(messages) { content.push(...messages.map(message => message.content)); },
  restoreLocalHistory() { content.push("local history"); },
  scrollToBottom() {},
  insertShowMoreControl() {},
  setTimeout() {},
  HISTORY_PAGE_TURNS: 500,
  scheduleScrollbarMarkers() {},
  removeShowMoreControl() {},
  String,
  Array,
  Promise
};
vm.runInNewContext(
  "var historyLoadSequence = 0;\nvar HISTORY_PAGE_TURNS = 500;\n" +
  source.slice(moreStart, moreEnd) + "\n" + source.slice(start, end) +
  "\nthis.loadSessionHistory = loadSessionHistory; this.loadMoreHistory = loadMoreHistory;",
  context
);

(async () => {
  const older = context.loadSessionHistory("session-A", true);
  const current = context.loadSessionHistory("session-B", true);
  await Promise.resolve();
  pending["session-B:0"]({ messages: [{ role: "user", content: "current B" }] });
  await current;
  pending["session-A:0"]({ messages: [{ role: "user", content: "stale A" }] });
  await older;
  assert.deepEqual(content, ["current B"], "the older response cannot replace the selected conversation");
  assert.equal(ChatState.historySessionId, "session-B");

  ChatState.historyHasMore = true;
  ChatState.historyOffsetTurns = 500;
  const oldPage = context.loadMoreHistory("session-B");
  await Promise.resolve();
  const switched = context.loadSessionHistory("session-C", true);
  await Promise.resolve();
  pending["session-C:0"]({ messages: [{ role: "user", content: "current C" }] });
  await switched;
  pending["session-B:500"]({ messages: [{ role: "assistant", content: "stale page B" }] });
  await oldPage;
  assert.deepEqual(content, ["current C"], "a late older page cannot prepend into the newly selected conversation");
  assert.equal(ChatState.historySessionId, "session-C");
  console.log("issue 4734 Chat history stale response: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
