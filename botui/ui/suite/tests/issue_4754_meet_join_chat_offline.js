#!/usr/bin/env node
"use strict";

/* #4754 — a participant joining the call is announced in in-meeting chat.
 * This is intentionally offline: it exercises the signaling message branch
 * without opening a browser, media device, WebSocket, or server connection.
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const meetDir = path.resolve(__dirname, "..", "meet");
const read = (name) => fs.readFileSync(path.join(meetDir, "modules", name), "utf8");

const signals = [];
const offers = [];
const chat = [];
let socket;

class FakeWebSocket {
  constructor(url) {
    this.url = url;
    this.readyState = 0;
    socket = this;
  }

  close() {
    this.readyState = 3;
  }
}

const context = {
  console,
  Promise,
  JSON,
  String,
  Object,
  Array,
  Math,
  encodeURIComponent,
  setTimeout,
  clearTimeout,
  location: { protocol: "https:", host: "meet.example.test" },
  navigator: { mediaDevices: {} },
  document: { body: { addEventListener() {} }, getElementById() { return null; } },
  GBAppLifecycle: { begin() {} },
  WebSocket: FakeWebSocket,
  gbLog: { debug() {} },
  addEventListener() {},
};
context.window = context;
context.GBMeetInternal = {
  generateId: () => "alice-id",
  fetchIceServers: () => Promise.resolve([]),
  sendSignal: (message) => signals.push(message),
  addChatMessage: (sender, content) => chat.push({ sender, content }),
  createOffer: (participantId) => offers.push(participantId),
  handleOffer() {},
  handleAnswer() {},
  handleIceCandidate() {},
  removeRemoteVideo() {},
  showFloatingReaction() {},
  startTimer() {},
  stopTimer() {},
};
vm.createContext(context);
vm.runInContext(read("00_core.js"), context, { filename: "00_core.js" });
context._meetState.limitedMedia = true;
vm.runInContext(read("30_room.js"), context, { filename: "30_room.js" });

(async () => {
  await context.joinRoom("room-4754", "Alice");
  assert.ok(socket, "joining creates a signaling socket");
  socket.onopen();
  assert.equal(signals[0].type, "join", "the local participant joins the room");

  socket.onmessage({
    data: JSON.stringify({
      type: "user_joined",
      participant_id: "bob-id",
      participant_name: "Bob",
    }),
  });

  assert.deepEqual(offers, ["bob-id"], "the new participant receives an offer");
  assert.deepEqual(chat, [{ sender: "System", content: "Bob joined the meeting" }],
    "the join event is announced in in-meeting chat");
  console.log("issue 4754 Meet participant join chat: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
