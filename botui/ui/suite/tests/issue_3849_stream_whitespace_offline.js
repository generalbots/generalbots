#!/usr/bin/env node
"use strict";

/* #3849 — a standalone space or newline delta must survive the live bubble.
   The reconciler only ever sees the accumulated buffer, so its job is to be
   lossless: text that grows by one character must grow the same text node,
   and every leading/trailing space, blank line, CRLF and code indentation
   must reach the DOM verbatim. The one-chunk render is the control for every
   partition of the same answer. No jsdom/npm dependency: CI runs this as-is. */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var D = require("./issue_3843_stream_selection_dom");

var SOURCE = path.join(__dirname, "..", "chat", "messages", "70a_stream_reconcile.js");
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

/* Minimal block renderer standing in for marked: one paragraph per run of
   non-empty lines. Whitespace inside a paragraph is kept verbatim. */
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
  var host = document.createElement("div");
  document.body.appendChild(host);
  var sandbox = {
    document: document,
    window: { document: document },
    console: console,
  };
  sandbox.window.getSelection = function () { return document.getSelection(); };
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, {
    filename: "chat/messages/70a_stream_reconcile.js",
  });
  return {
    document: document,
    host: host,
    render: function (prefix, body) {
      sandbox.reconcileStreamingContent(host, prefix || "", body || "");
      return host;
    },
  };
}
function once(prefix, body) {
  var view = createView();
  view.render(prefix, body);
  return view.host;
}

test("a standalone space grows the same text node instead of replacing it", function () {
  var view = createView();
  view.render("", "a");
  var node = view.host.childNodes[0];
  assert(node && node.nodeType === 3, "first delta is a text node");
  equal(node.nodeValue, "a", "initial text");

  view.render("", "a ");
  equal(view.host.childNodes.length, 1, "space delta adds no extra node");
  assert(view.host.childNodes[0] === node, "space delta keeps the text node");
  equal(node.nodeValue, "a ", "trailing space preserved on the node");

  view.render("", "a b");
  assert(view.host.childNodes[0] === node, "later delta keeps the same node");
  equal(view.host.textContent, "a b", "word boundary survives the chunks");
});

test("newline chunks keep every blank line", function () {
  var view = createView();
  var seen = [];
  ["a", "a\n", "a\n\n", "a\n\nb"].forEach(function (buffer) {
    view.render("", buffer);
    seen.push(view.host.textContent);
  });
  equal(seen[0], "a", "first chunk");
  equal(seen[1], "a\n", "one newline kept");
  equal(seen[2], "a\n\n", "blank line kept");
  equal(seen[3], "a\n\nb", "text after the blank line kept");
  equal(view.host.childNodes.length, 1, "one text run, not dropped fragments");
});

test("the issue example renders as two paragraphs under chunks", function () {
  var view = createView();
  var text = "Saldo final.\n\nPrazo: 12 dias.";
  view.render("", paragraphs("Saldo"));
  view.render("", paragraphs("Saldo "));
  var first = view.host.querySelector("p");
  assert(first, "first paragraph rendered");
  equal(first.textContent, "Saldo ", "standalone space kept inside the paragraph");

  view.render("", paragraphs("Saldo final."));
  equal(view.host.querySelectorAll("p").length, 1, "still one paragraph");
  equal(view.host.querySelector("p").textContent, "Saldo final.", "sentence completes");

  view.render("", paragraphs("Saldo final.\n\n"));
  equal(view.host.querySelectorAll("p").length, 1, "empty tail adds no paragraph");

  view.render("", paragraphs(text));
  var rendered = view.host.querySelectorAll("p");
  equal(rendered.length, 2, "two paragraphs after the blank line");
  equal(rendered[0].textContent, "Saldo final.", "first paragraph exact");
  equal(rendered[1].textContent, "Prazo: 12 dias.", "second paragraph exact");
  equal(view.host.innerHTML, once("", paragraphs(text)).innerHTML,
    "chunked render equals the one-chunk control");
});

test("one character per delta matches the one-shot render at every split", function () {
  var text = "Saldo final.\n\nPrazo: 12 dias.";
  var control = once("", paragraphs(text));
  var view = createView();
  var buffer = "";
  text.split("").forEach(function (character) {
    buffer += character;
    view.render("", paragraphs(buffer));
  });
  equal(view.host.innerHTML, control.innerHTML, "single-character deltas");

  for (var k = 0; k <= text.length; k++) {
    var split = createView();
    split.render("", paragraphs(text.slice(0, k)));
    split.render("", paragraphs(text));
    equal(split.host.innerHTML, control.innerHTML, "split at " + k);
  }
});

test("leading and trailing whitespace stay verbatim", function () {
  var view = createView();
  view.render("", "  a  ");
  equal(view.host.textContent, "  a  ", "leading/trailing spaces kept");
  view.render("", "  a  \r\n\r\nb");
  equal(view.host.textContent, "  a  \r\n\r\nb", "CRLF and spaces kept");
});

test("indented code keeps its padding when a paragraph is appended", function () {
  var view = createView();
  var code = "<pre><code>  keep\n  me </code></pre>";
  view.render("", code);
  var pre = view.host.querySelector("pre");
  assert(pre, "code block rendered");
  equal(pre.textContent, "  keep\n  me ", "indentation kept");
  view.render("", code + "<p>after</p>");
  assert(view.host.querySelector("pre") === pre, "code block node preserved");
  equal(pre.textContent, "  keep\n  me ", "indentation kept after the append");
});

test("a whitespace-only body flush leaves the rendered text untouched", function () {
  var view = createView();
  view.render("", "<p>a</p>\n<p>b</p>");
  var before = view.host.innerHTML;
  view.render("", "<p>a</p>\n<p>b</p>");
  equal(view.host.innerHTML, before, "identical flush is a no-op");
  view.render("", "<p>a</p>\n<p>b</p>\n");
  equal(view.host.childNodes.length, 4, "trailing newline text node is kept once");
  equal(view.host.innerHTML, once("", "<p>a</p>\n<p>b</p>\n").innerHTML,
    "trailing separator matches the one-shot render");
});

test("the thinking prefix and a whitespace body coexist", function () {
  var prefix = '<details class="thinking-section"><summary>T</summary></details>';
  var view = createView();
  view.render(prefix, "a\n");
  var details = view.host.querySelector("details");
  assert(details, "thinking prefix rendered");
  view.render(prefix, "<p>a</p>\n<p>b</p>");
  assert(view.host.querySelector("details") === details, "prefix node kept");
  equal(view.host.querySelectorAll("p").length, 2, "body paragraphs rendered");
  equal(view.host.innerHTML, once(prefix, "<p>a</p>\n<p>b</p>").innerHTML,
    "prefix + body matches the one-shot render");
});

console.log("\n#3849 streaming whitespace: PASS=" + PASS + " FAIL=" + FAIL);
process.exitCode = FAIL > 0 ? 1 : 0;
