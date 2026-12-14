#!/usr/bin/env node
"use strict";

/* #3843 — streaming the next paragraph must append, not re-render.
   The shipping `updateStreaming` runs against a small DOM with a real
   Range/Selection contract. Completed blocks keep their identity, the user's
   selection stays inside the block it was made in, and the unfinished tail is
   the only thing reconciled. No jsdom/npm dependency: CI runs this file as-is. */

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

var GDocument = require("./issue_3843_stream_selection_dom").GDocument;
var escapeHtml = require("./issue_3843_stream_selection_dom").escapeHtml;

function inlineMarkdown(value) {
  return escapeHtml(value)
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/`([^`]+)`/g, "<code>$1</code>");
}
function markedStub(text) {
  var blocks = String(text == null ? "" : text).split(/\n{2,}/);
  var html = "";
  for (var i = 0; i < blocks.length; i++) {
    var block = blocks[i];
    if (!block.trim()) continue;
    if (/^```/.test(block)) {
      var code = block.replace(/^```[a-z]*\n?/i, "").replace(/\n?```$/, "");
      html += "<pre><code>" + escapeHtml(code) + "</code></pre>";
    } else if (/^\s*[-*]\s+/m.test(block)) {
      html += "<ul>" + block.split(/\n/).filter(function (line) {
        return /^\s*[-*]\s+/.test(line);
      }).map(function (line) {
        return "<li>" + inlineMarkdown(line.replace(/^\s*[-*]\s+/, "")) + "</li>";
      }).join("") + "</ul>";
    } else {
      html += "<p>" + inlineMarkdown(block) + "</p>";
    }
  }
  return html;
}
function buildMarkup() {
  var document = new GDocument();
  var messages = document.createElement("div");
  messages.id = "messages";
  document.body.appendChild(messages);
  var message = document.createElement("div");
  message.className = "message bot";
  message.id = "stream-3843";
  var content = document.createElement("div");
  content.className = "message-content bot-message";
  message.appendChild(content);
  messages.appendChild(message);

  var engine = h.createEngine();
  engine.sandbox.document = document;
  engine.sandbox.window.document = document;
  engine.sandbox.window.getSelection = function () { return document.getSelection(); };
  engine.sandbox.getSelection = engine.sandbox.window.getSelection;
  engine.sandbox.marked = { parse: markedStub };
  engine.sandbox.window.marked = engine.sandbox.marked;
  engine.sandbox.scrollToBottom = function () {};
  engine.sandbox.renderThinkingSection = function (reasoning) {
    if (!reasoning || !String(reasoning).trim()) return "";
    return '<details class="thinking-section"><summary>Thinking</summary>' +
      '<div class="thinking-content">' + escapeHtml(reasoning) + "</div></details>";
  };
  vm.runInContext(h.readFile("chat/messages/70a_stream_reconcile.js"), engine.context,
    { filename: "chat/messages/70a_stream_reconcile.js" });
  vm.runInContext(h.readFile("chat/messages/70_stream.js"), engine.context,
    { filename: "chat/messages/70_stream.js" });
  engine.ChatState.isStreaming = true;
  engine.ChatState.streamingMessageId = "stream-3843";
  engine.ChatState.isUserAtBottom = false;
  engine.ChatState.renderInterval = 0;

  return {
    engine: engine,
    document: document,
    content: content,
    message: message,
    update: function (text) {
      engine.sandbox.ChatState.currentStreamingContent = text;
      engine.sandbox.updateStreaming(text);
    },
    select: function (node) {
      var range = document.createRange();
      range.selectNodeContents(node);
      var selection = document.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
    },
    selected: function () {
      return String(document.getSelection());
    },
    paragraphs: function () {
      return content.querySelectorAll("p");
    },
  };
}

test("completed paragraph keeps identity and selection across appended chunks", function () {
  var view = buildMarkup();
  view.update("Alpha beta.\n\nNext");
  var first = view.paragraphs()[0];
  assert(first, "first paragraph rendered");
  view.select(first);
  assert(view.selected() === "Alpha beta.", "selection starts on the completed paragraph");

  view.update("Alpha beta.\n\nNext sentence.");
  assert(first.isConnected, "completed paragraph stays mounted");
  assert(view.content.querySelector("p") === first, "completed paragraph is the same node");
  assert(view.selected() === "Alpha beta.", "selection still reads the completed paragraph");
  assert(view.paragraphs().length === 2, "exactly two paragraphs, no duplicate");
  assert(view.paragraphs()[1].textContent === "Next sentence.", "tail reconciled to new text");
});

test("selection in an earlier completed paragraph survives later paragraphs and lists", function () {
  var view = buildMarkup();
  view.update("Alpha beta.\n\nNext sentence.");
  var first = view.paragraphs()[0];
  var second = view.paragraphs()[1];
  view.select(first);

  view.update("Alpha beta.\n\nNext sentence.\n\n- one\n- two");
  assert(first.isConnected && second.isConnected, "both completed paragraphs stay mounted");
  assert(view.paragraphs()[0] === first && view.paragraphs()[1] === second,
    "paragraph identities are preserved");
  assert(view.selected() === "Alpha beta.", "selection survives the appended list");
  assert(view.content.querySelector("ul").querySelectorAll("li").length === 2, "list appended once");

  view.select(second);
  view.update("Alpha beta.\n\nNext sentence.\n\n- one\n- two\n\nDone.");
  assert(second.isConnected && view.paragraphs()[1] === second,
    "second paragraph stays mounted while a third is appended");
  assert(view.selected() === "Next sentence.", "selection follows the completed second paragraph");
});

test("a completed list item keeps identity and selection while the list grows", function () {
  var view = buildMarkup();
  view.update("Alpha beta.\n\n- one");
  var firstItem = view.content.querySelector("li");
  var list = view.content.querySelector("ul");
  assert(firstItem, "first list item rendered");
  view.select(firstItem);

  view.update("Alpha beta.\n\n- one\n- two");
  assert(view.content.querySelector("ul") === list, "list element stays mounted");
  assert(view.content.querySelector("li") === firstItem, "completed item keeps its node");
  assert(firstItem.textContent === "one", "completed item text unchanged");
  assert(list.querySelectorAll("li").length === 2, "second item appended once");
  assert(view.selected() === "one", "selection stays on the completed item");
});

test("completed code block is not re-rendered when a paragraph is appended", function () {
  var view = buildMarkup();
  view.update("Alpha beta.\n\n```js\nconst x = 1;\n```");
  var first = view.paragraphs()[0];
  var pre = view.content.querySelector("pre");
  assert(pre, "code block rendered");
  view.select(first);

  view.update("Alpha beta.\n\n```js\nconst x = 1;\n```\n\nAfter code.");
  assert(view.content.querySelector("pre") === pre, "code block identity preserved");
  assert(pre.isConnected, "code block stays mounted");
  assert(view.selected() === "Alpha beta.", "selection survives the append");
});

test("growing reasoning replaces only the thinking prefix", function () {
  var view = buildMarkup();
  view.update("Alpha beta.\n\nNext sentence.");
  var first = view.paragraphs()[0];
  view.select(first);

  view.engine.ChatState.currentReasoning = "step";
  view.update("Alpha beta.\n\nNext sentence.");
  assert(view.content.querySelector(".thinking-section"), "thinking prefix rendered");
  assert(first.isConnected && view.paragraphs()[0] === first,
    "completed paragraph survives reasoning growth");
  assert(view.selected() === "Alpha beta.", "selection survives reasoning growth");

  view.engine.ChatState.currentReasoning = "step further";
  view.update("Alpha beta.\n\nNext sentence.");
  assert(first.isConnected && view.selected() === "Alpha beta.",
    "selection survives the next reasoning chunk");

  view.engine.ChatState.currentReasoning = "";
  view.update("Alpha beta.\n\nNext sentence.");
  assert(!view.content.querySelector(".thinking-section"), "thinking prefix removed");
  assert(first.isConnected && view.paragraphs()[0] === first,
    "completed paragraph survives removing the prefix");
  assert(view.selected() === "Alpha beta.", "selection survives removing the prefix");
});

test("an identical flush does not touch the bubble", function () {
  var view = buildMarkup();
  view.update("Alpha beta.\n\nNext sentence.");
  var first = view.paragraphs()[0];
  var second = view.paragraphs()[1];
  view.select(first);
  view.update("Alpha beta.\n\nNext sentence.");
  assert(view.paragraphs()[0] === first && view.paragraphs()[1] === second,
    "same nodes after an identical chunk");
  assert(view.selected() === "Alpha beta.", "selection untouched by an identical chunk");
  assert(view.paragraphs().length === 2, "no duplicated blocks");
});

console.log("\n#3843 streaming selection: PASS=" + PASS + " FAIL=" + FAIL);
process.exitCode = FAIL > 0 ? 1 : 0;
