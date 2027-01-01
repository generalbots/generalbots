"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const pendingCreates = [];
const killedSessions = [];
const killHeaders = [];
const sockets = [];
const makeElement = () => ({
  textContent: "", dataset: {}, classList: { add() {}, remove() {} },
  addEventListener() {}, appendChild() {}, remove() {}, querySelector() { return null; },
  setAttribute() {}, focus() {},
});
const elements = {
  "term-body": makeElement(),
  "term-tabs": Object.assign(makeElement(), { querySelector() { return null; } }),
  "term-status-text": Object.assign(makeElement(), { dataset: {} }),
  "term-dimensions": makeElement(),
  "term-ws-status": makeElement(),
};
const app = {
  _vm: {
    isReady: () => true,
    capabilityMessage: () => "",
    getContextMessage: () => "",
    getSelectedContainer: () => "vm-test",
    getWsUrl: (id) => "ws://localhost/?id=" + id,
  },
};
class TerminalMock {
  constructor() { this.cols = 80; this.rows = 24; this.options = {}; }
  loadAddon() {}
  open() {}
  onData() {}
  onResize() {}
  write() {}
  clear() {}
  focus() {}
  dispose() {}
}
class WebSocketMock {
  constructor(url) { this.url = url; this.readyState = 0; sockets.push(this); }
  close() { this.readyState = 3; if (this.onclose) this.onclose(); }
  send() {}
}
class ResizeObserverMock { observe() {} disconnect() {} }

const context = {
  Terminal: TerminalMock,
  FitAddon: { FitAddon: class { fit() {} } },
  WebSocket: WebSocketMock,
  ResizeObserver: ResizeObserverMock,
  console,
  setTimeout() { return 1; },
  clearTimeout() {},
  setInterval() { return 1; },
  clearInterval() {},
  fetch(url, init) {
    if (url === "/api/terminal/kill") {
      killedSessions.push(JSON.parse(init.body).id);
      killHeaders.push(init.headers);
      return Promise.resolve({ ok: true });
    }
    if (url === "/api/terminal/create") {
      return new Promise((resolve) => pendingCreates.push(resolve));
    }
    throw new Error("Unexpected request: " + url);
  },
  document: {
    getElementById(id) { return elements[id] || null; },
    createElement() { return makeElement(); },
    querySelectorAll() { return []; },
    addEventListener() {},
  },
  window: {
    GBTerminal: app,
    GBSecurity: { buildAuthHeaders(headers) { return Object.assign({}, headers, { Authorization: "Bearer test" }); } },
  },
};
context.window.window = context.window;
vm.runInNewContext(
  fs.readFileSync("botui/ui/suite/terminal/modules/02a_terminal_connection.js", "utf8"),
  context
);
vm.runInNewContext(
  fs.readFileSync("botui/ui/suite/terminal/modules/02_terminal_tabs.js", "utf8"),
  context
);

async function flush() {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

(async () => {
  app.addTab();
  assert.equal(pendingCreates.length, 2, "two tabs request independent sessions");
  app.closeTab(1);
  pendingCreates[1]({ ok: true, text: async () => JSON.stringify({ id: "late-session", capability: "cap" }) });
  await flush();
  assert.deepEqual(killedSessions, ["late-session"], "late session is released after its tab closes");
  assert.equal(killHeaders[0].Authorization, "Bearer test", "cleanup request uses authenticated headers");
  assert.equal(sockets.length, 0, "a closed tab does not open a late socket");
  console.log("issue 4780 Terminal closed-tab session cleanup: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
