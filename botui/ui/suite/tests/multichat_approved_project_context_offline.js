"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const sent = [];
const tab = {
  id: "tab-project-review",
  botId: "bot-review",
  userId: "user-review",
  sessionId: "session-review",
  switchers: new Set(),
  ws: { readyState: 1, send: (wire) => sent.push(JSON.parse(wire)) },
  boundSocket: null,
  boundOwner: "owner-review",
  pane: {},
};
tab.boundSocket = tab.ws;

const MC = {
  tabs: { [tab.id]: tab },
  socketOwner: () => "owner-review",
  appendToContainer() {},
  pushScrollback() {},
  schedulePersist() {},
  connectTab() { throw new Error("connected tab should send immediately"); },
};
const window = { GBMultiChat: MC };
const context = {
  window,
  WebSocket: { OPEN: 1, CLOSING: 2 },
  setTimeout() { return 1; },
  clearTimeout() {},
  setInterval() { return 1; },
  Date,
  Promise,
  JSON,
  Array,
  Set,
};
const source = fs.readFileSync("botui/ui/suite/chat/modules/multichat/05_send.js", "utf8");
const routerSource = fs.readFileSync("botui/ui/suite/chat/modules/multichat/07_boot.js", "utf8");
assert.match(routerSource, /var routed = function \(messageContent, extra\)/,
  "the active multichat router accepts the approved-send context");
assert.match(routerSource, /MC\.sendInTab\(t\.id, text, files, extra\)/,
  "the router forwards approval context to the selected tab");
vm.runInNewContext(source, context);

MC.sendInTab(tab.id, "Read the approved project", [], {
  project_context: { project_id: "reviewed-project", project_name: "Reviewed Project" },
  project_id: "reviewed-project",
  project_name: "Reviewed Project",
});

assert.equal(sent.length, 1, "the reviewed request is sent to its selected chat tab");
const payload = JSON.parse(JSON.stringify(sent[0]));
assert.deepEqual(payload.project_context, {
  project_id: "reviewed-project",
  project_name: "Reviewed Project",
}, "the one-shot approval's project context reaches the per-tab websocket payload");
assert.equal(payload.project_id, "reviewed-project");
assert.equal(payload.project_name, "Reviewed Project");

console.log("issue 4344 multichat approved project context offline regression: PASS");
