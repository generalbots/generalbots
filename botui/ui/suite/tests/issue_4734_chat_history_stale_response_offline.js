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

const content = [];
const pane = {
  get childElementCount() { return content.length; },
  set innerHTML(value) { if (value === "") content.length = 0; }
};
const pending = {};
const ChatState = {};
const context = {
  ChatState,
  window: {},
  document: { getElementById(id) { return id === "messages" ? pane : null; } },
  fetchSessionHistory(sessionId) {
    return Promise.resolve({ ok: true, json() {
      return new Promise(resolve => { pending[sessionId] = resolve; });
    } });
  },
  renderHistoryMessages(messages) { content.push(...messages.map(message => message.content)); },
  restoreLocalHistory() { content.push("local history"); },
  scrollToBottom() {},
  insertShowMoreControl() {},
  setTimeout() {},
  HISTORY_PAGE_TURNS: 500,
  scheduleScrollbarMarkers() {},
  String,
  Array,
  Promise
};
vm.runInNewContext(
  "var historyLoadSequence = 0;\nvar HISTORY_PAGE_TURNS = 500;\n" +
  source.slice(start, end) + "\nthis.loadSessionHistory = loadSessionHistory;",
  context
);

(async () => {
  const older = context.loadSessionHistory("session-A", true);
  const current = context.loadSessionHistory("session-B", true);
  await Promise.resolve();
  pending["session-B"]({ messages: [{ role: "user", content: "current B" }] });
  await current;
  pending["session-A"]({ messages: [{ role: "user", content: "stale A" }] });
  await older;
  assert.deepEqual(content, ["current B"], "the older response cannot replace the selected conversation");
  assert.equal(ChatState.historySessionId, "session-B");
  console.log("issue 4734 Chat history stale response: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
