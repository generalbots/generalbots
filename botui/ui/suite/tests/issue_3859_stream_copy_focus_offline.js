#!/usr/bin/env node
"use strict";

/* #3859 — streaming must not remove the focused Copy button.
   The message action bar shares `.message-content` with the streamed prose, so
   the reconciler must treat it as preserved chrome. Focus then survives new
   paragraphs and chunks, the Copy button updates its own state in place, and
   finalization moves focus to the same action on the settled message.
   No jsdom/npm dependency: CI runs this file as-is. */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var dom = require("./issue_3843_stream_selection_dom");

var GDocument = dom.GDocument;
var escapeHtml = dom.escapeHtml;
var SUITE_DIR = path.resolve(__dirname, "..");

var PASS = 0;
var FAIL = 0;

async function test(name, fn) {
  try {
    await fn();
    PASS++;
    console.log("PASS " + name);
  } catch (error) {
    FAIL++;
    console.log("FAIL " + name + " — " + (error && error.message));
  }
}
function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
}
function tick() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}
function readFile(rel) {
  return fs.readFileSync(path.join(SUITE_DIR, rel), "utf8");
}

/* The #3843 DOM deliberately has no focus or event layer. Add the small
   subset #3859 needs (focus/activeElement, click dispatch and focus loss when
   the focused node is detached). */
var GNodeProto = Object.getPrototypeOf(new GDocument().createElement("div"));
var originalRemoveChild = GNodeProto.removeChild;
GNodeProto.addEventListener = function (type, handler) {
  if (!this._listeners) this._listeners = {};
  (this._listeners[type] || (this._listeners[type] = [])).push(handler);
};
GNodeProto.removeEventListener = function (type, handler) {
  var list = this._listeners && this._listeners[type];
  if (!list) return;
  var at = list.indexOf(handler);
  if (at >= 0) list.splice(at, 1);
};
/* `.message-actions` is `visibility: hidden` unless the message is hovered,
   focus-within or explicitly revealed. A hidden button cannot take focus, so
   model that refusal instead of accepting every `focus()` call. */
function actionOwner(el) {
  var node = el;
  while (node && !(node.classList && node.classList.contains("message"))) node = node.parentNode;
  if (!node) return null;
  var bar = node.querySelector(".message-actions");
  return bar && (bar === el || bar.contains(el)) ? node : null;
}
GNodeProto.focus = function () {
  var doc = this.ownerDocument;
  if (!doc) return;
  var message = actionOwner(this);
  if (message) {
    var active = doc.activeElement;
    var revealed = message.classList.contains("gb-actions-open") ||
      (active && active !== doc.body && message.contains(active));
    if (!revealed) return; // visibility:hidden refuses focus
  }
  doc.activeElement = this;
};
GNodeProto.blur = function () {
  var doc = this.ownerDocument;
  if (!doc || doc.activeElement !== this) return;
  doc.activeElement = doc.body;
  var handler = this;
  ((this._listeners && this._listeners.blur) || []).slice().forEach(function (fn) {
    fn({ type: "blur", target: handler });
  });
};
GNodeProto.click = function () {
  var event = {
    type: "click",
    target: this,
    defaultPrevented: false,
    preventDefault: function () { this.defaultPrevented = true; },
    stopPropagation: function () {},
  };
  ((this._listeners && this._listeners.click) || []).slice().forEach(function (handler) {
    handler(event);
  });
  return event;
};
GNodeProto.removeChild = function (child) {
  var doc = this.ownerDocument;
  var active = doc && doc.activeElement;
  var hadFocus = active && (child === active || (child.contains && child.contains(active)));
  var removed = originalRemoveChild.call(this, child);
  if (hadFocus) doc.activeElement = doc.body;
  return removed;
};

function markedStub(text) {
  var value = String(text == null ? "" : text);
  if (!value.trim()) return "";
  return value.split(/\n{2,}/).filter(function (block) {
    return block.trim();
  }).map(function (block) {
    return "<p>" + escapeHtml(block) + "</p>";
  }).join("");
}

function buildView() {
  var document = new GDocument();
  Object.defineProperty(document, "activeElement", {
    get: function () { return document._activeElement || document.body; },
    set: function (value) { document._activeElement = value; },
    configurable: true,
  });
  document.querySelectorAll = function (selector) {
    return document.documentElement.querySelectorAll(selector);
  };
  var messages = document.createElement("div");
  messages.id = "messages";
  document.body.appendChild(messages);

  var state = {
    savedText: "",
    announcements: [],
    timers: [],
    timerSeq: 0,
  };
  function stub() {}
  var gbturn = {
    start: stub,
    visible: stub,
    thinking: stub,
    touch: stub,
    complete: stub,
    forceHide: stub,
    stale: function () { return false; },
  };
  var sandbox = {
    console: console,
    Date: Date,
    Math: Math,
    JSON: JSON,
    Promise: Promise,
    setTimeout: function (fn) {
      state.timers.push(fn);
      return ++state.timerSeq;
    },
    clearTimeout: function () {},
    document: document,
    navigator: { clipboard: { writeText: function () { return Promise.resolve(); } } },
    gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },
    gbLogError: stub,
    escapeHtml: escapeHtml,
    gbCopyText: function (text) {
      state.savedText = text;
      return Promise.resolve(true);
    },
    marked: { parse: markedStub },
    GBSanitize: { html: function (value) { return value; } },
    stripMarkdownBlocks: function (value) { return value; },
    convertNumberedLists: function (value) { return value; },
    renderInlineMarkdown: function (value) { return value; },
    renderMentionInMessage: function (value) { return value; },
    renderDeepLinks: function (value) { return value; },
    renderVmFileLinks: function (value) { return value; },
    renderThinkingSection: function () { return ""; },
    extractEmbeddedApp: function () { return null; },
    looksLikeHtmlDocument: function () { return false; },
    renderInlineArtifact: stub,
    stripToolCallJson: function (value) { return value; },
    stripClientPlan: function (value) { return value; },
    persistLocalMessage: stub,
    hideChatEmptyState: stub,
    setChatStatus: stub,
    polishOutputBlocks: stub,
    setupMentionClickHandlers: stub,
    updateScrollButton: stub,
    scrollToBottom: stub,
    stickToBottom: stub,
    attachMessageTimestamp: stub,
    scheduleScrollbarMarkers: stub,
    hydrateVmAttachments: stub,
    enforceNoVmFileLinks: stub,
    clearChatPending: stub,
    speakText: stub,
    GBTurn: gbturn,
    TTSState: { autoSpeak: false },
    ChatState: {
      currentSessionId: "session-3859",
      isUserAtBottom: false,
      isStreaming: false,
      streamingMessageId: "",
      currentStreamingContent: "",
      currentReasoning: "",
      streamingBuffer: "",
      suppressPersist: false,
      appendTarget: null,
      pendingResponseAt: 0,
      renderInterval: 200,
      lastRenderTime: 0,
      lastCompletedTurn: null,
      pendingToolExec: null,
      _gbAnnouncedTools: null,
      _gbStreamStartAnnounced: false,
    },
    CustomEvent: function (type, options) {
      this.type = type;
      this.detail = options && options.detail;
    },
    dispatchEvent: stub,
  };
  sandbox.window = sandbox;
  sandbox.window.GBToasts = {
    show: function (title, message, kind) {
      state.announcements.push({ title: title, message: message, kind: kind });
      return "toast-3859";
    },
    announce: function (text, kind) {
      state.announcements.push({ title: "", message: text, kind: kind });
      return true;
    },
  };
  var context = vm.createContext(sandbox);
  ["chat/messages/50_message_a_helpers.js",
    "chat/messages/50_message_b.js",
    "chat/messages/70a_stream_reconcile.js",
    "chat/messages/70_stream.js"].forEach(function (rel) {
    vm.runInContext(readFile(rel), context, { filename: rel });
  });

  function startStreaming(text) {
    sandbox.ChatState.isStreaming = true;
    sandbox.ChatState.streamingMessageId = "streaming-3859";
    sandbox.ChatState.currentStreamingContent = text;
    sandbox.ChatState.currentReasoning = "";
    sandbox.addMessage("bot", text, "streaming-3859", "", null, null);
    return document.getElementById("streaming-3859");
  }

  return {
    document: document,
    sandbox: sandbox,
    state: state,
    startStreaming: startStreaming,
    update: function (text) {
      sandbox.ChatState.currentStreamingContent = text;
      sandbox.updateStreaming(text);
    },
    runTimers: function () {
      var pending = state.timers.splice(0);
      pending.forEach(function (fn) { fn(); });
    },
  };
}

function actionButtons(view, message) {
  return message.querySelectorAll(".message-action-btn");
}
function copyButton(message) {
  return message.querySelector(".message-action-copy");
}
/* Keyboard users leave the message bubble before reaching its action bar, so
   focusing the bubble first is what makes the hidden bar visible. */
function focusAction(message, button) {
  message.focus();
  button.focus();
}

(async function () {
  await test("each streaming chunk keeps the same action bar and Copy button", function () {
    var view = buildView();
    var message = view.startStreaming("Resumo.");
    var content = message.querySelector(".message-content");
    var bar = content.querySelector(".message-actions");
    var copy = copyButton(message);
    assert(bar && copy, "action bar and Copy button are mounted");
    assert(actionButtons(view, message).length === 6, "six actions available");
    focusAction(message, copy);
    assert(view.document.activeElement === copy, "Copy button starts focused");

    view.update("Resumo.\n\nPrazo: 12 dias.");
    assert(content.querySelector(".message-actions") === bar, "action bar node is not replaced");
    assert(copyButton(message) === copy, "Copy button node is not replaced");
    assert(copy.isConnected, "Copy button stays in the document");
    assert(view.document.activeElement === copy, "focus stays on Copy after a new paragraph");
    assert(content.childNodes[content.childNodes.length - 1] === bar,
      "action bar stays at the end of the bubble");
    assert(actionButtons(view, message).length === 6, "actions are not duplicated");

    view.update("Resumo.\n\nPrazo: 12 dias.\n\nSegue anexo.");
    view.update("Resumo.\n\nPrazo: 12 dias.\n\nSegue anexo.\n\nFim.");
    assert(copyButton(message) === copy, "Copy button survives multiple chunks");
    assert(view.document.activeElement === copy, "focus survives multiple chunks");
    assert(actionButtons(view, message).length === 6, "actions stay unique after every chunk");
  });

  await test("Copy updates the same button in place and announces the copied state", async function () {
    var view = buildView();
    var message = view.startStreaming("Resumo.");
    var copy = copyButton(message);
    focusAction(message, copy);
    var full = "Resumo.\n\nPrazo: 12 dias.";
    view.update(full);
    assert(view.sandbox.ChatState.currentStreamingContent === full, "stream is accumulated");

    copy.click();
    await tick();
    assert(view.state.savedText === full, "Copy writes the current streamed text");
    assert(copy.getAttribute("data-copied") === "1", "the same button shows the copied state");
    assert(copy.getAttribute("aria-label") === "Copied", "the same button announces Copied");
    assert(copy.title === "Copied", "the same button's tooltip reports Copied");
    assert(view.document.activeElement === copy, "focus stays on the Copy button");
    assert(copyButton(message) === copy, "no node replacement after copying");
    assert(view.state.announcements.some(function (entry) {
      return entry.message === "Message copied";
    }), "copy state reaches the live announcer");

    view.runTimers();
    assert(!copy.hasAttribute("data-copied"), "copied state clears in place");
    assert(copy.getAttribute("aria-label") === "Copy", "label returns in place");
    assert(copy.title === "Copy", "tooltip returns in place");
    assert(copyButton(message) === copy, "the button is still the same node");
  });

  await test("completion moves focus to the same action on the settled message", function () {
    var view = buildView();
    var message = view.startStreaming("Resumo.");
    var copy = copyButton(message);
    focusAction(message, copy);
    view.update("Resumo.\n\nPrazo: 12 dias.");
    assert(view.document.activeElement === copy, "Copy is focused before completion");

    view.sandbox.processMessage({ content: "", is_complete: true });
    assert(!view.document.getElementById("streaming-3859"), "streaming bubble is finalized");
    var settled = view.document.querySelectorAll(".message-action-copy");
    assert(settled.length === 1, "exactly one Copy action remains");
    var finalCopy = settled[0];
    assert(finalCopy !== copy, "focus target belongs to the settled message");
    assert(view.document.activeElement === finalCopy, "focus follows the Copy action, not body");
    assert(view.document.activeElement.tagName === "BUTTON", "focus is still on a button");
    assert(finalCopy.isConnected, "settled Copy button is focusable");
    var settledMessage = finalCopy.parentNode;
    while (settledMessage && !(settledMessage.classList && settledMessage.classList.contains("message"))) {
      settledMessage = settledMessage.parentNode;
    }
    assert(settledMessage && settledMessage.classList.contains("message"), "Copy lives in a settled message bubble");
    finalCopy.blur();
    assert(!settledMessage.classList.contains("gb-actions-open"),
      "action bar returns to hidden-by-default after focus leaves");
  });

  await test("completion keeps a different focused action instead of resetting to Copy", function () {
    var view = buildView();
    var message = view.startStreaming("Resumo.");
    var edit = message.querySelector(".message-action-edit");
    focusAction(message, edit);
    view.update("Resumo.\n\nPrazo: 12 dias.");

    view.sandbox.processMessage({ content: "", is_complete: true });
    var settledEdit = view.document.querySelectorAll(".message-action-edit");
    assert(settledEdit.length === 1, "settled message has one Edit action");
    assert(view.document.activeElement === settledEdit[0],
      "focus follows the Edit action the user chose");
    assert(view.document.activeElement !== view.document.querySelector(".message-action-copy"),
      "focus does not fall back to Copy");
  });

  await test("completion preserves Regenerate when that was the focused action", function () {
    var view = buildView();
    var message = view.startStreaming("Resumo.");
    var regenerate = message.querySelector(".message-action-regenerate");
    assert(regenerate, "streaming message has a Regenerate action");
    focusAction(message, regenerate);
    view.update("Resumo.\n\nPrazo: 12 dias.");

    view.sandbox.processMessage({ content: "", is_complete: true });
    var settled = view.document.querySelectorAll(".message-action-regenerate");
    assert(settled.length === 1, "settled message has one Regenerate action");
    assert(view.document.activeElement === settled[0], "focus follows Regenerate");
  });

  await test("completion does not steal focus from outside the streaming message", function () {
    var view = buildView();
    var message = view.startStreaming("Resumo.");
    var input = view.document.createElement("textarea");
    input.id = "messageInput";
    view.document.body.appendChild(input);
    input.focus();
    view.update("Resumo.\n\nPrazo: 12 dias.");

    view.sandbox.processMessage({ content: "", is_complete: true });
    assert(view.document.activeElement === input, "composer keeps focus");
  });

  console.log("\n#3859 streaming copy focus: PASS=" + PASS + " FAIL=" + FAIL);
  process.exitCode = FAIL > 0 ? 1 : 0;
})();
