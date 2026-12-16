#!/usr/bin/env node
"use strict";

/* #3854 — a Markdown hard break collapsed two names into one word.
   `marked` turns two trailing spaces (or a trailing backslash) into `<br>`;
   both renderers then removed every `<br>` after parsing. "Ana  \nBruno"
   rendered as "AnaBruno" while the raw buffer and the persisted source still
   held the line break.

   This runs the shipped chat modules in a Node vm with the shared tiny DOM and
   the real vendored marked build. It pins the streaming and completed paths,
   one chunk and split frames, the three hard-break forms, adjacent soft lines,
   lists, code and redundant breaks between blocks. No browser, server, model
   or external write.

   Run: node botui/ui/suite/tests/issue_3854_chat_hard_break_offline.js */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var h = require("./webtest-ui-chat-mobile/00_harness");
var dom = require("./issue_3843_stream_selection_dom");

var GDocument = dom.GDocument;
var escapeHtml = dom.escapeHtml;
var marked = require(path.join(__dirname, "..", "js", "vendor", "marked.min.js"));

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
  sandbox.marked = marked;
  sandbox.window.marked = marked;
  sandbox.GBSanitize = { html: function (value) { return value; } };
  sandbox.scrollToBottom = noop;
  sandbox.renderThinkingSection = function () { return ""; };

  /* Collaborators outside the Markdown path under test. */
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
  sandbox.hydrateVmAttachments = noop;
  sandbox.enforceNoVmFileLinks = noop;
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
  var message = built.document.createElement("div");
  message.className = "message bot";
  message.id = "stream-3854";
  var content = built.document.createElement("div");
  content.className = "message-content bot-message";
  message.appendChild(content);
  built.messages.appendChild(message);
  built.engine.ChatState.isStreaming = true;
  built.engine.ChatState.streamingMessageId = "stream-3854";
  return {
    engine: built.engine,
    message: message,
    content: content,
    update: function (text) {
      built.engine.ChatState.currentStreamingContent = text;
      built.engine.sandbox.updateStreaming(text);
    },
  };
}

var completedSeq = 0;
function completedView(contentText) {
  var built = buildEngine();
  var id = "msg-3854-" + (++completedSeq);
  built.engine.sandbox.addMessage("bot", contentText, id, "", null, null);
  var message = built.document.getElementById(id);
  assert(message, "completed message rendered");
  return {
    message: message,
    content: message.querySelector(".message-content"),
  };
}

function lastParagraph(content) {
  var paragraphs = content.querySelectorAll("p");
  return paragraphs.length ? paragraphs[paragraphs.length - 1] : null;
}

/* The visible line break must be a BR node between the two text runs; a merged
   text run ("AnaBruno") is exactly the regression from #3854. */
function assertLineBreakBetween(parent, first, second, label) {
  assert(parent, label + ": container missing");
  var br = parent.querySelector("br");
  assert(br, label + ": no <br> line break");
  var children = Array.prototype.slice.call(parent.childNodes);
  var at = -1;
  for (var i = 0; i < children.length; i++) {
    if (children[i].nodeName === "BR") { at = i; break; }
  }
  assert(at > 0 && at < children.length - 1, label + ": <br> is not between text runs");
  equal(children[at - 1].textContent, first, label + ": text before the break");
  equal(children[at + 1].textContent, second, label + ": text after the break");
  assert(parent.innerHTML.indexOf(first + second) < 0,
    label + ": the two lines were merged into one word");
}

var HARD_BREAKS = [
  { name: "two trailing spaces", source: "Ana  \nBruno" },
  { name: "trailing backslash", source: "Ana\\\nBruno" },
  { name: "CRLF trailing spaces", source: "Ana  \r\nBruno" }
];

HARD_BREAKS.forEach(function (fixture) {
  test("completed path keeps " + fixture.name, function () {
    var view = completedView(fixture.source);
    assertLineBreakBetween(lastParagraph(view.content), "Ana", "Bruno", fixture.name);
    equal(view.message.dataset.originalContent, fixture.source,
      "the copied source keeps the original separator");
  });

  test("streaming path keeps " + fixture.name, function () {
    var view = streamView();
    view.update(fixture.source);
    assertLineBreakBetween(lastParagraph(view.content), "Ana", "Bruno", fixture.name);
    equal(view.message.dataset.originalContent, fixture.source,
      "the streamed source keeps the original separator");
  });
});

test("the issue fixture keeps both names across split frames", function () {
  var source = "Prazos:\n\nAna  \nBruno";
  var control = streamView();
  control.update(source);

  var view = streamView();
  view.update("Prazos:\n\n");
  view.update("Prazos:\n\nAna  ");
  view.update(source);

  assertLineBreakBetween(lastParagraph(view.content), "Ana", "Bruno", "split frames");
  equal(view.content.querySelectorAll("p").length, 2, "the paragraph before the answer survives");
  equal(view.content.querySelectorAll("p")[0].textContent, "Prazos:", "first paragraph stays intact");
  equal(view.content.innerHTML, control.content.innerHTML,
    "chunked render matches the one-chunk control");
});

test("adjacent soft lines stay separate instead of merging", function () {
  var view = completedView("Ana\nBruno");
  var paragraph = lastParagraph(view.content);
  assert(paragraph, "paragraph rendered");
  equal(paragraph.querySelector("br"), null,
    "a soft line break is not turned into a hard break");
  equal(paragraph.textContent, "Ana\nBruno",
    "the newline between adjacent lines survives for pre-wrap layout");
});

test("paragraphs around a hard break stay separate", function () {
  var view = completedView("Prazos:\n\nAna  \nBruno");
  var paragraphs = view.content.querySelectorAll("p");
  equal(paragraphs.length, 2, "two paragraphs");
  equal(paragraphs[0].textContent, "Prazos:", "first paragraph exact");
  assertLineBreakBetween(paragraphs[1], "Ana", "Bruno", "second paragraph");
});

test("a hard break inside a list item keeps the list structure", function () {
  var view = completedView("- Ana  \n  Bruno\n- Carol");
  var lists = view.content.querySelectorAll("ul");
  equal(lists.length, 1, "one list");
  var items = lists[0].querySelectorAll("li");
  equal(items.length, 2, "two list items");
  assertLineBreakBetween(items[0], "Ana", "Bruno", "first list item");
  equal(items[1].textContent, "Carol", "second list item is unchanged");
});

test("a hard break inside fenced code stays source text", function () {
  var view = completedView("```js\nAna  \nBruno\n```");
  var pre = view.content.querySelector("pre");
  assert(pre, "code block rendered");
  equal(pre.querySelector("br"), null, "code gained an HTML line break");
  equal(pre.textContent, "Ana  \nBruno\n", "the fenced source is byte-for-byte intact");
});

test("redundant breaks between blocks are dropped", function () {
  var view = completedView("<p>Ana</p>\n<br>\n<p>Bruno</p>");
  var paragraphs = view.content.querySelectorAll("p");
  equal(paragraphs.length, 2, "two paragraphs");
  equal(paragraphs[0].textContent, "Ana", "first paragraph exact");
  equal(paragraphs[1].textContent, "Bruno", "second paragraph exact");
  equal(view.content.querySelectorAll("br").length, 0,
    "paragraph layout already separates the blocks");
});

test("redundant breaks around list items are dropped", function () {
  var view = completedView("<ul>\n<br>\n<li>Ana</li>\n<br>\n<li>Bruno</li>\n<br>\n</ul>");
  var items = view.content.querySelectorAll("li");
  equal(items.length, 2, "two list items");
  equal(items[0].textContent, "Ana", "first item exact");
  equal(items[1].textContent, "Bruno", "second item exact");
  equal(view.content.querySelectorAll("br").length, 0,
    "list layout already separates the items");
});

console.log("\n#3854 chat hard breaks: PASS=" + PASS + " FAIL=" + FAIL);
process.exitCode = FAIL > 0 ? 1 : 0;
