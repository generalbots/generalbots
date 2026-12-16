#!/usr/bin/env node
"use strict";

/* #3852 — a streamed answer keeps the paragraph before inline emphasis.
   `stripMarkdownBlocks` used to treat the first HTML tag as the end of private
   reasoning and drop everything before it. Adding `<strong>` (or `**`) then
   erased the preceding warning paragraph in both the streaming and the
   completed renderer.

   This runs the shipped chat modules in a Node vm with a small DOM and a
   marked stub. No browser, server, model or external write.

   Run: node botui/ui/suite/tests/issue_3852_chat_emphasis_offline.js */

var vm = require("vm");
var h = require("./webtest-ui-chat-mobile/00_harness");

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
    (message || "value") + ": expected " + expected + ", got " + actual);
}

var GDocument = require("./issue_3843_stream_selection_dom").GDocument;
var escapeHtml = require("./issue_3843_stream_selection_dom").escapeHtml;

/* marked passes inline HTML through and turns `**x**` into <strong>x</strong>.
   The stub mirrors that for the two blocks the fixture uses. */
function inlineMarkdown(value) {
  return String(value)
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/`([^`]+)`/g, "<code>$1</code>");
}
function markedStub(text) {
  var html = "";
  String(text == null ? "" : text).split(/\n{2,}/).forEach(function (block) {
    var trimmed = block.trim();
    if (!trimmed) return;
    html += "<p>" + inlineMarkdown(trimmed) + "</p>";
  });
  return html;
}

var noop = function () {};

function buildEngine() {
  var document = new GDocument();
  document.title = "";
  var messages = document.createElement("div");
  messages.id = "messages";
  document.body.appendChild(messages);

  var engine = h.createEngine();
  var sandbox = engine.sandbox;
  sandbox.document = document;
  sandbox.window.document = document;
  sandbox.URLSearchParams = URLSearchParams;
  sandbox.window.location = { search: "", pathname: "/", hash: "" };
  sandbox.window.history = { replaceState: noop };
  sandbox.window.sessionStorage = { getItem: function () { return null; }, removeItem: noop };
  sandbox.window.getSelection = function () { return document.getSelection(); };
  sandbox.getSelection = sandbox.window.getSelection;
  sandbox.marked = { parse: markedStub };
  sandbox.window.marked = sandbox.marked;
  sandbox.GBSanitize = { html: function (value) { return value; } };
  sandbox.scrollToBottom = noop;
  sandbox.renderThinkingSection = function () { return ""; };

  /* The completed renderer calls these collaborators; they are outside the
     markdown path under test. */
  sandbox.hideChatEmptyState = noop;
  sandbox.setChatStatus = noop;
  sandbox.persistLocalMessage = noop;
  sandbox.attachMessageTimestamp = noop;
  sandbox.renderToolExecHeader = function () { return ""; };
  sandbox.extractEmbeddedApp = function () { return null; };
  sandbox.stripToolCallJson = function (value) { return value; };
  sandbox.stripClientPlan = function (value) { return value; };
  sandbox.looksLikeHtmlDocument = function () { return false; };
  sandbox.mergeWorkspaceOutput = function () { return false; };
  sandbox.polishOutputBlocks = noop;
  sandbox.attachMessageActions = noop;
  sandbox.stickToBottom = noop;
  sandbox.updateScrollButton = noop;
  sandbox.setupMentionClickHandlers = noop;
  sandbox.scheduleScrollbarMarkers = noop;
  sandbox.escapeHtml = escapeHtml;

  [
    "chat/chat-render.js",
    "chat/messages/70a_stream_reconcile.js",
    "chat/messages/70_stream.js",
    "chat/messages/50_message_b.js",
  ].forEach(function (file) {
    vm.runInContext(h.readFile(file), engine.context, { filename: file });
  });

  engine.ChatState.isUserAtBottom = false;
  engine.ChatState.suppressPersist = true;
  engine.ChatState.renderInterval = 0;
  return { engine: engine, document: document, messages: messages };
}

function streamView() {
  var built = buildEngine();
  var document = built.document;
  var message = document.createElement("div");
  message.className = "message bot";
  message.id = "stream-3852";
  var content = document.createElement("div");
  content.className = "message-content bot-message";
  message.appendChild(content);
  built.messages.appendChild(message);
  built.engine.ChatState.isStreaming = true;
  built.engine.ChatState.streamingMessageId = "stream-3852";
  return {
    engine: built.engine,
    content: content,
    update: function (text) {
      built.engine.ChatState.currentStreamingContent = text;
      built.engine.sandbox.updateStreaming(text);
    },
    paragraphs: function () { return content.querySelectorAll("p"); },
  };
}

function completedView(contentText) {
  var built = buildEngine();
  built.engine.sandbox.addMessage("bot", contentText, "msg-3852", "", null, null);
  var message = built.document.getElementById("msg-3852");
  assert(message, "completed message rendered");
  return message.querySelector(".message-content");
}

var WARNING = "Não aprove o pagamento.";
var MOTIVO_HTML = "Motivo: <strong>falta o recibo</strong>.";
var MOTIVO_MD = "Motivo: **falta o recibo**.";
var FULL_HTML = WARNING + "\n\n" + MOTIVO_HTML;
var FULL_MD = WARNING + "\n\n" + MOTIVO_MD;

test("stripMarkdownBlocks keeps prose before inline HTML emphasis", function () {
  var engine = buildEngine().engine;
  equal(engine.sandbox.stripMarkdownBlocks(FULL_HTML), FULL_HTML);
});

test("stripMarkdownBlocks keeps prose before Markdown emphasis", function () {
  var engine = buildEngine().engine;
  equal(engine.sandbox.stripMarkdownBlocks(FULL_MD), FULL_MD);
});

test("stripMarkdownBlocks still removes explicit <think> reasoning", function () {
  var engine = buildEngine().engine;
  var cleaned = engine.sandbox.stripMarkdownBlocks(
    "<think>private chain of thought</think>" + FULL_HTML);
  equal(cleaned, FULL_HTML, "only the explicit reasoning boundary is removed");
  assert(cleaned.indexOf("private chain of thought") < 0, "reasoning is not rendered");
});

test("streaming emphasis keeps the preceding warning paragraph mounted", function () {
  var view = streamView();
  view.update(WARNING + "\n\n");
  var first = view.paragraphs()[0];
  assert(first, "warning paragraph rendered initially");

  view.update(FULL_HTML);
  var paragraphs = view.paragraphs();
  equal(paragraphs.length, 2, "both paragraphs are present");
  assert(paragraphs[0] === first, "warning paragraph keeps its DOM node");
  equal(paragraphs[0].textContent, WARNING, "warning text survives");
  equal(paragraphs[1].textContent, "Motivo: falta o recibo.", "second paragraph is complete");
  var strong = paragraphs[1].querySelector("strong");
  equal(strong && strong.textContent, "falta o recibo", "emphasis is rendered");
  assert(paragraphs[1].innerHTML.indexOf("Motivo: ") >= 0, "the prose before the tag is kept");
});

test("adding Markdown emphasis to the unfinished tail keeps the warning", function () {
  var view = streamView();
  view.update(WARNING + "\n\nMotivo: falta o recibo.");
  var first = view.paragraphs()[0];
  assert(first, "warning paragraph rendered before emphasis");

  view.update(FULL_MD);
  var paragraphs = view.paragraphs();
  equal(paragraphs.length, 2, "no block duplicated or dropped");
  assert(paragraphs[0] === first, "completed warning block is not re-rendered");
  equal(paragraphs[0].textContent, WARNING, "warning remains readable");
  equal(paragraphs[1].textContent, "Motivo: falta o recibo.", "emphasis tail is complete");
  assert(paragraphs[1].querySelector("strong"), "Markdown emphasis became strong text");
});

test("completed renderer keeps warning and emphasis in one answer", function () {
  var content = completedView(FULL_HTML);
  equal(content.textContent, "Não aprove o pagamento.Motivo: falta o recibo.",
    "both paragraphs are visible");
  var paragraphs = content.querySelectorAll("p");
  equal(paragraphs.length, 2, "two paragraphs");
  equal(paragraphs[0].textContent, WARNING, "warning text");
  equal(paragraphs[1].querySelector("strong").textContent, "falta o recibo", "emphasis text");
});

test("completed renderer keeps the same answer with Markdown emphasis", function () {
  var content = completedView(FULL_MD);
  var paragraphs = content.querySelectorAll("p");
  equal(paragraphs.length, 2, "two paragraphs");
  equal(paragraphs[0].textContent, WARNING, "warning text");
  equal(paragraphs[1].textContent, "Motivo: falta o recibo.", "motive text");
});

console.log("\n#3852 warning + inline emphasis: PASS=" + PASS + " FAIL=" + FAIL);
process.exitCode = FAIL > 0 ? 1 : 0;
