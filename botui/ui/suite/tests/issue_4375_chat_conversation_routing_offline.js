#!/usr/bin/env node
"use strict";
/* #4375 — a chat frame from another conversation must not enter this transcript. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/chat/chat-websocket_b.js", "utf8");
assert.match(
  source,
  /if \(!gbChatFrameMatchesSession\(data, requested\.session\)\) return;/,
  "the default socket applies the conversation guard",
);
const start = source.indexOf("function gbChatFrameMatchesSession");
const end = source.indexOf("\nwindow.gbChatFrameMatchesSession", start);
assert.ok(start >= 0 && end > start, "session frame guard remains available");

const context = { window: {} };
vm.runInNewContext(
  source.slice(start, end) + "\nthis.gbChatFrameMatchesSession = gbChatFrameMatchesSession;",
  context,
);

assert.equal(
  context.gbChatFrameMatchesSession({ session_id: "conversation-A" }, "conversation-A"),
  true,
  "frames for the connected conversation are accepted",
);
assert.equal(
  context.gbChatFrameMatchesSession({ session_id: "conversation-B" }, "conversation-A"),
  false,
  "late frames for another conversation are rejected",
);
assert.equal(
  context.gbChatFrameMatchesSession({ type: "chat_status" }, "conversation-A"),
  true,
  "sessionless connection status frames remain accepted",
);

console.log("issue 4375 Chat conversation routing: PASS");
