#!/usr/bin/env node
"use strict";

/* #3849 — the streaming accumulator keeps every raw delta.
   Live UAT on the deployed build: chunks "Saldo", " ", "final.", "\n\n",
   "Prazo: 12 dias." rendered as "Saldofinal.Prazo: 12 dias." because the
   whitespace-only deltas were dropped by the visibility gate before they
   reached ChatState.currentStreamingContent. 70_stream.js now accumulates
   every content/reasoning delta first and gates only the bubble paint, so
   "a" + " " + "b" is "a b", a standalone newline survives, and the final
   persisted message uses the accumulated value.
   No jsdom/npm dependency: CI runs this file as-is. */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var D = require("./issue_3843_stream_selection_dom");

var SUITE_DIR = path.resolve(__dirname, "..");
var PASS = 0;
var FAIL = 0;

function test(name, fn) {
  try {
    fn();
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
function equal(actual, expected, message) {
  assert(actual === expected,
    (message || "value") + ": expected " + JSON.stringify(expected) +
    ", got " + JSON.stringify(actual));
}

/* Same block renderer as the #3849 reconcile test: one paragraph per run of
   non-empty lines, whitespace inside a paragraph kept verbatim. */
function paragraphs(text) {
  var parts = String(text == null ? "" : text).split(/\n{2,}/);
  var html = "";
  for (var i = 0; i < parts.length; i++) {
    if (parts[i] === "") continue;
    html += "<p>" + parts[i] + "</p>";
  }
  return html;
}

function createView() {
  var document = new D.GDocument();
  var messages = document.createElement("div");
  messages.id = "messages";
  document.body.appendChild(messages);

  var persisted = [];
  var sandbox = {
    console: console,
    Date: Date,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    document: document,
    escapeHtml: D.escapeHtml,
    marked: { parse: paragraphs },
    GBSanitize: { html: function (value) { return value; } },
    stripMarkdownBlocks: function (value) { return value; },
    convertNumberedLists: function (value) { return value; },
    renderInlineMarkdown: function (value) { return value; },
    renderMentionInMessage: function (value) { return value; },
    renderDeepLinks: function (value) { return value; },
    renderVmFileLinks: function (value) { return value; },
    renderThinkingSection: function (reasoning) {
      if (!reasoning || !String(reasoning).trim()) return "";
      return '<details class="thinking-section"><summary>Thinking</summary>' +
        '<div class="thinking-content">' + D.escapeHtml(reasoning) + "</div></details>";
    },
    gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },
    gbLogError: function () {},
    TTSState: { autoSpeak: false },
    ChatState: {
      isUserAtBottom: false,
      isStreaming: false,
      streamingMessageId: "",
      currentStreamingContent: "",
      currentReasoning: "",
      streamingBuffer: "",
      renderInterval: 0,
      lastRenderTime: 0,
      lastCompletedTurn: null,
      pendingToolExec: null,
      _gbAnnouncedTools: null,
      _gbStreamStartAnnounced: false,
    },
    addMessage: function (role, content, id, reasoning) {
      persisted.push({ role: role, content: content, id: id, reasoning: reasoning });
      var message = document.createElement("div");
      message.className = "message " + role;
      if (id) message.id = id;
      var body = document.createElement("div");
      body.className = "message-content bot-message";
      body.innerHTML = paragraphs(content || "");
      message.appendChild(body);
      messages.appendChild(message);
      return message;
    },
    CustomEvent: function (type, options) {
      this.type = type;
      this.detail = options && options.detail;
    },
  };
  sandbox.window = sandbox;
  sandbox.window.document = document;
  sandbox.window.getSelection = function () { return document.getSelection(); };
  sandbox.window.GBTurn = {
    visible: function () {},
    thinking: function () {},
    touch: function () {},
    complete: function () {},
    stale: function () { return false; },
  };
  sandbox.window.clearChatPending = function () {};
  sandbox.window.dispatchEvent = function () {};
  sandbox.getSelection = sandbox.window.getSelection;

  var context = vm.createContext(sandbox);
  ["chat/messages/70a_stream_reconcile.js",
    "chat/messages/70_stream.js"].forEach(function (rel) {
    vm.runInContext(fs.readFileSync(path.join(SUITE_DIR, rel), "utf8"), context, {
      filename: rel,
    });
  });

  return {
    document: document,
    state: sandbox.ChatState,
    persisted: persisted,
    chunk: function (content, reasoning) {
      sandbox.processMessage({
        content: content === undefined ? "" : content,
        reasoning: reasoning === undefined ? "" : reasoning,
        is_complete: false,
      });
    },
    complete: function (content) {
      sandbox.processMessage({ content: content || "", is_complete: true });
    },
    bubble: function () {
      var id = sandbox.ChatState.streamingMessageId;
      return id ? document.getElementById(id) : null;
    },
    bubbleBody: function () {
      var bubble = this.bubble();
      return bubble ? bubble.querySelector(".message-content") : null;
    },
    finals: function () {
      return persisted.filter(function (entry) { return !entry.id; });
    },
  };
}

test("the live UAT chunks keep whitespace and blank lines in accumulator and bubble", function () {
  var view = createView();
  var chunks = ["Saldo", " ", "final.", "\n\n", "Prazo: 12 dias."];
  var expected = "";
  chunks.forEach(function (chunk) {
    expected += chunk;
    view.chunk(chunk);
    equal(view.state.currentStreamingContent, expected,
      "accumulator after " + JSON.stringify(chunk));
  });
  equal(view.state.streamingBuffer, expected, "streaming buffer mirrors the accumulator");

  var body = view.bubbleBody();
  assert(body, "bubble mounted after the first visible chunk");
  var rendered = body.querySelectorAll("p");
  equal(rendered.length, 2, "blank line becomes a paragraph break");
  equal(rendered[0].textContent, "Saldo final.", "first paragraph exact");
  equal(rendered[1].textContent, "Prazo: 12 dias.", "second paragraph exact");

  view.complete("");
  equal(view.finals().length, 1, "completion persists one settled message");
  equal(view.finals()[0].content, "Saldo final.\n\nPrazo: 12 dias.",
    "persisted content is the accumulated value");

  var settled = view.document.querySelectorAll(".message-content");
  equal(settled.length, 1, "the streaming bubble is replaced by one settled bubble");
  var settledParagraphs = settled[0].querySelectorAll("p");
  equal(settledParagraphs.length, 2, "settled bubble keeps the paragraph break");
  equal(settledParagraphs[0].textContent, "Saldo final.", "settled first paragraph exact");
  equal(settledParagraphs[1].textContent, "Prazo: 12 dias.", "settled second paragraph exact");
});

test("a standalone space between two words reaches the bubble", function () {
  var view = createView();
  view.chunk("a");
  equal(view.state.currentStreamingContent, "a", "first word accumulated");
  view.chunk(" ");
  equal(view.state.currentStreamingContent, "a ", "trailing space accumulated");
  view.chunk("b");
  equal(view.state.currentStreamingContent, "a b", "word boundary survives the chunks");
  equal(view.bubbleBody().textContent, "a b", "bubble renders the space");

  view.complete("");
  equal(view.finals()[0].content, "a b", "settled message keeps the space");
});

test("a standalone newline chunk is accumulated and rendered", function () {
  var view = createView();
  view.chunk("line one");
  view.chunk("\n");
  equal(view.state.currentStreamingContent, "line one\n", "newline kept in accumulator");
  view.chunk("line two");
  equal(view.state.currentStreamingContent, "line one\nline two",
    "text after the newline kept");
  equal(view.bubbleBody().textContent, "line one\nline two",
    "bubble renders the standalone newline");

  view.complete("");
  equal(view.finals()[0].content, "line one\nline two",
    "settled message keeps the newline");
});

test("leading whitespace is buffered before the bubble exists", function () {
  var view = createView();
  view.chunk(" ");
  view.chunk("\n\n");
  equal(view.bubble(), null, "no bubble while the stream is whitespace only");
  equal(view.state.currentStreamingContent, " \n\n",
    "whitespace still reaches the accumulator");
  view.chunk("Saldo");
  assert(view.bubble(), "bubble starts with the first visible chunk");
  equal(view.state.currentStreamingContent, " \n\nSaldo",
    "leading whitespace is not dropped when the bubble starts");
});

test("reasoning deltas accumulate before the visibility gate", function () {
  var view = createView();
  view.chunk("", "step");
  view.chunk("", " ");
  view.chunk("", "done");
  equal(view.state.currentReasoning, "step done",
    "reasoning accumulator keeps the standalone space");
  assert(view.bubble(), "reasoning-only stream opens the bubble");
  assert(view.bubbleBody().querySelector(".thinking-section"),
    "thinking section rendered from accumulated reasoning");

  view.chunk("answer");
  equal(view.state.currentStreamingContent, "answer", "content accumulates beside reasoning");
  equal(view.state.currentReasoning, "step done", "content delta leaves reasoning intact");

  view.complete("");
  equal(view.finals()[0].content, "answer", "final content uses the accumulator");
  equal(view.finals()[0].reasoning, "step done", "final reasoning uses the accumulator");
});

console.log("\n#3849 streaming accumulation: PASS=" + PASS + " FAIL=" + FAIL);
process.exitCode = FAIL > 0 ? 1 : 0;
