"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../..");
const sent = [];
const tabs = Object.create(null);
function makeTab(id, sessionId) {
  const tab = {
    id,
    botId: "bot-review",
    userId: "user-review",
    sessionId,
    switchers: new Set(),
    ws: { readyState: 1, send: (wire) => sent.push({ tabId: id, payload: JSON.parse(wire) }) },
    boundSocket: null,
    boundOwner: "owner-review",
    pane: {},
  };
  tab.boundSocket = tab.ws;
  tabs[id] = tab;
  return tab;
}
makeTab("tab-origin", "session-origin");
makeTab("tab-other", "session-other");

const MC = {
  tabs,
  activeId: "tab-origin",
  socketOwner: () => "owner-review",
  appendToContainer() {},
  pushScrollback() {},
  schedulePersist() {},
  connectTab() { throw new Error("connected tab should send immediately"); },
  q(id) {
    return id === "messageInput" ? { value: "", focus() {} } : null;
  },
};
const listeners = Object.create(null);
const document = {
  readyState: "loading",
  addEventListener(name, handler) { listeners[name] = handler; },
  createElement() {
    return {
      className: "",
      dataset: {},
      textContent: "",
      setAttribute() {},
      appendChild() {},
    };
  },
};
const window = {
  GBMultiChat: MC,
  GBTabs: {},
  ChatState: { currentSessionId: "session-origin" },
  currentProjectId: "reviewed-project",
  GBConsentUi: { swapOutcome() {} },
  addEventListener() {},
  addMessage() {},
  sendMessage() { throw new Error("multichat router was not installed"); },
};
const context = {
  window,
  document,
  GBTabs: window.GBTabs,
  ChatState: window.ChatState,
  WebSocket: { OPEN: 1, CLOSING: 2 },
  setTimeout() { return 1; },
  clearTimeout() {},
  setInterval() { return 1; },
  Date,
  Promise,
  JSON,
  Array,
  Object,
  Set,
  console,
};
function load(relativePath) {
  vm.runInNewContext(fs.readFileSync(`${root}/${relativePath}`, "utf8"), context, {
    filename: relativePath,
  });
}
load("botui/ui/suite/chat/modules/multichat/05_send.js");
load("botui/ui/suite/chat/modules/multichat/07_boot.js");
MC.installSendRouter();
load("botui/ui/suite/chat/modules/41_consent_cards_vibe.js");

function cardFor(tabId) {
  const card = {
    dataset: {},
    classList: { add() {} },
    appendChild() {},
    querySelector() { return null; },
  };
  const message = {
    closest(selector) {
      return selector === ".chat-pane" ? { __mcTabId: tabId } : null;
    },
  };
  window.GBConsentVibe.bindRequest(card, request, message);
  return card;
}
const request = {
  request_id: "request-origin",
  detail: {
    command: "vibe.run",
    project_id: "reviewed-project",
    project_name: "Reviewed Project",
    intent: "Inspect the reviewed project",
    params: { project_id: "reviewed-project", intent: "Inspect the reviewed project" },
    resume: { kind: "vibe_run" },
  },
};
function deferred() {
  let resolve;
  const promise = new Promise((done) => { resolve = done; });
  return { promise, resolve };
}
async function finishPendingApproval(card, pending) {
  pending.resolve({ status: "resolved" });
  await pending.promise;
  window.GBConsentVibe.onApproved(card, request, "allow_once");
}

(async function () {
  const card = cardFor("tab-origin");
  const pending = deferred();
  const completion = finishPendingApproval(card, pending);

  // The user changes tabs while POST /api/consent/resolve is in flight.
  MC.activeId = "tab-other";
  window.ChatState.currentSessionId = "session-other";
  await completion;

  assert.equal(sent.length, 0, "approval completion after a tab switch sends no message");
  assert.equal(card.dataset.vibeRunDispatched, undefined,
    "a switched conversation never receives the approved intent");

  // The actual multichat router still sends to the captured tab when identity
  // has not changed, and the approved project arrives on the real wire payload.
  MC.activeId = "tab-origin";
  window.ChatState.currentSessionId = "session-origin";
  const validCard = cardFor("tab-origin");
  const validPending = deferred();
  await finishPendingApproval(validCard, validPending);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].tabId, "tab-origin");
  assert.deepEqual(JSON.parse(JSON.stringify(sent[0].payload.project_context)), {
    project_id: "reviewed-project",
    project_name: "Reviewed Project",
  });

  MC.activeId = "tab-origin";
  window.ChatState.currentSessionId = "session-origin";
  const changedProjectCard = cardFor("tab-origin");
  window.currentProjectId = "another-project";
  await finishPendingApproval(changedProjectCard, deferred());
  assert.equal(sent.length, 1, "changed project fails closed");

  window.currentProjectId = "reviewed-project";
  tabs["tab-origin"].sessionId = "session-origin";
  const changedSessionCard = cardFor("tab-origin");
  tabs["tab-origin"].sessionId = "replacement-session";
  await finishPendingApproval(changedSessionCard, deferred());
  assert.equal(sent.length, 1, "replaced conversation fails closed");

  tabs["tab-origin"].sessionId = "session-origin";
  const removedTabCard = cardFor("tab-origin");
  delete tabs["tab-origin"];
  await finishPendingApproval(removedTabCard, deferred());
  assert.equal(sent.length, 1, "removed source tab fails closed");

  const consentCards = fs.readFileSync(`${root}/botui/ui/suite/chat/modules/40_consent_cards.js`, "utf8");
  const vibeConsent = fs.readFileSync(`${root}/botui/ui/suite/chat/modules/41_consent_cards_vibe.js`, "utf8");
  const partial = fs.readFileSync(`${root}/botui/ui/suite/partials/chat.html`, "utf8");
  const bootBudget = fs.readFileSync(`${root}/botui/ui/suite/js/boot-budget.js`, "utf8");
  const desktop = fs.readFileSync(`${root}/botui/ui/suite/desktop.html`, "utf8");
  const registry = fs.readFileSync(`${root}/botui/ui/suite/js/window-manager/01_registry.js`, "utf8");
  const sidebar = fs.readFileSync(`${root}/botui/ui/suite/js/sidebar_a_core.js`, "utf8");
  const compat = fs.readFileSync(`${root}/botui/ui/suite/js/window-manager/01b_compat.js`, "utf8");
  const backendContext = fs.readFileSync(`${root}/botserver/src/core/bot/pipeline/exec/context.rs`, "utf8");
  const backendRoute = fs.readFileSync(`${root}/botserver/src/core/bot/pipeline/vibe_route.rs`, "utf8");
  assert.match(consentCards, /window\.GBConsentVibe\.bindRequest\(card, req, messageEl\)/,
    "the consent renderer binds provenance when it builds the card");
  assert.match(vibeConsent, /if \(!originStillActive\(card, detail\)\)/,
    "approval completion rechecks the captured tab, session, and project");
  assert.match(partial, /40_consent_cards\.js\?v=14/);
  assert.match(partial, /41_consent_cards_vibe\.js\?v=2/);
  assert.match(bootBudget, /multichat\/05_send\.js\?v=67/);
  assert.match(bootBudget, /multichat\/07_boot\.js\?v=68/);
  assert.match(bootBudget, /72_surface_forms\.js\?v=8/);
  assert.match(desktop, /boot-budget\.js\?v=6/);
  assert.match(desktop, /01_registry\.js\?v=138/);
  assert.match(desktop, /01b_compat\.js\?v=3/);
  assert.match(desktop, /sidebar_a_core\.js\?v=22/);
  assert.match(registry, /partials\/chat\.html\?v=90/);
  assert.match(sidebar, /partials\/chat\.html\?v=90/);
  assert.match(compat, /partials\/chat\.html\?v=90/);
  assert.match(backendContext, /parsed\.get\("project_context"\)\.cloned\(\)/,
    "the backend executor reads the project context emitted by multichat");
  assert.match(backendRoute, /ctx\.get\("project_id"\)/,
    "the Vibe route consumes the reviewed project id");

  console.log("approved project context, pending consent tab/session guard, and asset keys: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
