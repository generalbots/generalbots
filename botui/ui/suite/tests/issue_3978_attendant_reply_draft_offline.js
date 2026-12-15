"use strict";

/*
 * #3978 — a confirmed reply clears only the draft version it submitted.
 *
 * Runs the shipped draft store plus the shipped `sendMessage` in a DOM sandbox
 * and drives them with a delayed transport: text typed while the reply is in
 * flight (or a second conversation's draft) must survive the confirmation.
 *
 * Offline only — no browser, no server, no real customer.
 *
 * Run: node botui/ui/suite/tests/issue_3978_attendant_reply_draft_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const dom = require("../../../tests/lib/apps_dom.js");

const SUITE = dom.SUITE;
const DRAFTS = "attendant/attendant-drafts.js";
const TRANSFER = "attendant/attendant-events/02_chat_transfer.js";

let passed = 0;
function check(condition, label, detail) {
  assert.ok(condition, label + (detail === undefined ? "" : " :: " + JSON.stringify(detail)));
  passed += 1;
}

/* A transport whose response the test resolves: one pending reply at a time. */
function delayedTransport() {
  const calls = { payloads: [], reloads: [], queues: 0, smart: [], toasts: [] };
  let pending = null;
  function api(url, options) {
    calls.payloads.push(JSON.parse(options.body));
    return new Promise((resolve, reject) => {
      pending = { resolve, reject };
    });
  }
  return {
    calls,
    api,
    succeed(value) { pending.resolve(value || {}); },
    fail(error) { pending.reject(error || new Error("offline")); },
  };
}

function boot(sessionId) {
  const document = dom.makeDocument({ readyState: "complete" });
  const input = document.register("chatInput", "textarea");
  const sendButton = document.register("sendBtn", "button");
  const session = dom.memoryStorage();
  const transport = delayedTransport();
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    sessionStorage: session,
    CustomEvent: function CustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    currentSessionId: sessionId || "session-a",
    attendantJoined: true,
    currentAttendantId: "attendant-1",
    conversationHistory: [],
    llmAssistConfig: { smart_replies_enabled: true },
    at(key, fallback) { return fallback == null ? key : fallback; },
    showToast(text, tone) { transport.calls.toasts.push({ text, tone }); },
    attendantApi: transport.api,
    attendantApiError(error) { return "error:" + (error && error.message ? error.message : error); },
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  dom.runIn(context, DRAFTS);
  dom.runIn(context, TRANSFER);
  // The shipped file declares its own loadMessages/addMessage; the console
  // reload is not what this regression measures, so replace it after loading.
  sandbox.loadMessages = async function (id) { transport.calls.reloads.push(id); };
  sandbox.loadQueue = async function () { transport.calls.queues += 1; };
  sandbox.loadSmartReplies = function (id) { transport.calls.smart.push(id); };
  return { sandbox, document, input, sendButton, session, transport, drafts: sandbox.GBAttendantDrafts };
}

function type(app, text) {
  app.input.value = text;
  app.input.dispatchEvent({ type: "input", target: app.input });
}

function draftOf(app, id) {
  return app.session.getItem("gb-attendant-draft:" + id);
}

async function secondSentenceSurvivesConfirmation() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();
  check(app.transport.calls.payloads.length === 1, "Send submits one payload");
  check(app.transport.calls.payloads[0].message === "First", "the first draft is submitted");

  type(app, "Second");
  app.transport.succeed();
  await sending;

  check(app.input.value === "Second", "text typed before confirmation stays in the composer");
  check(draftOf(app, "session-a") === "Second", "the newer draft is stored for its thread");
  check(app.transport.calls.payloads.length === 1, "the confirmation never resends");
  check(app.sandbox.conversationHistory.length === 1
    && app.sandbox.conversationHistory[0].content === "First",
    "only the submitted reply enters the thread history");
  check(app.transport.calls.reloads.length === 1
    && app.transport.calls.reloads[0] === "session-a", "the sent thread is reloaded once");
  check(app.sendButton.disabled === false && app.sendButton.getAttribute("aria-busy") === null,
    "the send button is usable again");
}

async function editThatReturnsToSameTextIsNotCleared() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();
  type(app, "Second");
  type(app, "First");
  app.transport.succeed();
  await sending;
  check(app.input.value === "First", "an edited-then-restored draft is not erased");
  check(draftOf(app, "session-a") === "First", "the restored draft remains stored");
}

async function unchangedDraftClearsExactlyOnce() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();
  app.transport.succeed();
  await sending;
  check(app.input.value === "", "an untouched successful draft clears once");
  check(draftOf(app, "session-a") === null, "the cleared draft leaves no stored copy");
  check(app.transport.calls.reloads.length === 1, "one confirmation reloads one thread");
}

async function keyboardAndButtonShareTheGuard() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();      // Enter
  const clicked = app.sandbox.sendMessage();      // Send button, same turn
  check(app.sendButton.disabled === true, "the button is busy while the reply is pending");
  check(app.sendButton.getAttribute("aria-busy") === "true", "the busy state is announced");
  check(app.transport.calls.payloads.length === 1, "a second submission is ignored in flight");
  app.transport.succeed();
  await Promise.all([sending, clicked]);
  check(app.transport.calls.payloads.length === 1, "still one payload after the reply");
  check(app.input.value === "", "the untouched draft clears exactly once");
}

async function otherThreadDraftAndHistoryStayUntouched() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();

  app.drafts.swapThread("session-b");
  app.sandbox.currentSessionId = "session-b";
  app.sandbox.conversationHistory = [];
  type(app, "draft for B");
  app.transport.succeed();
  await sending;

  check(app.input.value === "draft for B", "the visible thread keeps its own draft");
  check(draftOf(app, "session-b") === "draft for B", "B's draft is stored untouched");
  check(app.sandbox.conversationHistory.length === 0, "A's reply never enters B's history");
  check(app.transport.calls.reloads.length === 0, "a background confirmation does not reload B");
  check(app.transport.calls.smart.length === 0, "smart replies are not generated for B");
  check(app.transport.calls.queues >= 1, "the shared queue still refreshes");

  app.drafts.swapThread("session-a");
  app.sandbox.currentSessionId = "session-a";
  check(app.input.value === "", "the submitted version is cleared from A even while away");
  check(draftOf(app, "session-a") === null, "A keeps no copy of the sent reply");
}

async function failedReplyPreservesNewerInput() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();
  type(app, "Second");
  app.transport.fail(new Error("timeout"));
  await sending;

  check(app.input.value === "Second", "a failure never replaces newer input");
  check(draftOf(app, "session-a") === "Second", "the newer draft stays recoverable");
  const last = app.transport.calls.toasts[app.transport.calls.toasts.length - 1];
  check(last && last.tone === "error", "the failure is reported");
  check(app.transport.calls.reloads.length === 0, "a failed reply does not reload the thread");
}

async function failedReplyKeepsSubmittedText() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();
  app.transport.fail(new Error("offline"));
  await sending;
  check(app.input.value === "First", "the submitted text is recoverable after a failure");
  check(draftOf(app, "session-a") === "First", "the submitted text stays in its draft");
}

async function failedReplyWhileAwayKeepsBothThreads() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  type(app, "First");
  const sending = app.sandbox.sendMessage();
  app.drafts.swapThread("session-b");
  app.sandbox.currentSessionId = "session-b";
  type(app, "draft for B");
  app.transport.fail(new Error("offline"));
  await sending;

  check(app.input.value === "draft for B", "B's draft survives A's failure");
  check(draftOf(app, "session-a") === "First", "A's submitted text is still recoverable");
  app.drafts.swapThread("session-a");
  app.sandbox.currentSessionId = "session-a";
  check(app.input.value === "First", "returning to A restores the failed draft");
}

async function programmaticDraftClearsAfterSwitchingAway() {
  const app = boot("session-a");
  app.drafts.swapThread("session-a");
  // A quick reply sets the field without an input event.
  app.input.value = "Quick";
  const sending = app.sandbox.sendMessage();
  app.drafts.swapThread("session-b");
  app.sandbox.currentSessionId = "session-b";
  type(app, "draft for B");
  app.transport.succeed();
  await sending;

  check(draftOf(app, "session-a") === null,
    "the submitted version is persisted at submit and cleared while away");
  app.drafts.swapThread("session-a");
  app.sandbox.currentSessionId = "session-a";
  check(app.input.value === "", "the sent quick reply is not restored as a draft");
}

function sourceContract() {
  const drafts = fs.readFileSync(path.join(SUITE, DRAFTS), "utf8");
  const transfer = fs.readFileSync(path.join(SUITE, TRANSFER), "utf8");
  const queue = fs.readFileSync(path.join(SUITE, "attendant/attendant-events/01_init_queue.js"), "utf8");
  const templates = fs.readFileSync(path.join(SUITE, "attendant/attendant-templates.js"), "utf8");
  check(drafts.indexOf("snapshot: snapshot") !== -1 && drafts.indexOf("revision: revisionFor") !== -1,
    "the draft store exposes the submitted version");
  check(transfer.indexOf("replyInFlight") !== -1, "both submission paths share one in-flight guard");
  check(transfer.indexOf("clearSentDraft(sent, input)") !== -1, "success clears the submitted version only");
  check(transfer.indexOf("input.value = \"\";\n        input.style.height = \"auto\";") === -1,
    "success no longer clears the composer blindly");
  check(transfer.indexOf("session_id: sessionId") !== -1, "the submitted thread id is snapshotted");
  check(queue.indexOf("sendMessage();") !== -1, "Enter goes through the guarded send");
  check(templates.indexOf('bind("sendBtn", function () { sendMessage(); })') !== -1,
    "the Send button goes through the same guarded send");
}

(async function run() {
  await secondSentenceSurvivesConfirmation();
  await editThatReturnsToSameTextIsNotCleared();
  await unchangedDraftClearsExactlyOnce();
  await keyboardAndButtonShareTheGuard();
  await otherThreadDraftAndHistoryStayUntouched();
  await failedReplyPreservesNewerInput();
  await failedReplyKeepsSubmittedText();
  await failedReplyWhileAwayKeepsBothThreads();
  await programmaticDraftClearsAfterSwitchingAway();
  sourceContract();
  console.log("issue #3978 offline: " + passed
    + " checks passed (in-flight draft survives, thread/history isolation, failure recovery)");
})();
