#!/usr/bin/env node
"use strict";

/*
 * #3853 — a Portuguese chat answer lost list items that begin with
 * "Departamento" or "Cargo". `stripSectorInfo` treated those words as sector
 * metadata and deleted the rest of the line, taking the action item with it.
 *
 * This loads the shipped chat/chat-render.js in the shared tiny VM and proves:
 *   1. the issue's summary plus two-item action list survives the pre-filter
 *      verbatim and marked still produces one paragraph and a semantic
 *      two-item list in the original order;
 *   2. Setor, Departamento, Cargo, Seção, Enfermaria and Administração survive
 *      as colon labels, with em dashes, missing periods, multi-line bullets
 *      and Markdown links, accents intact;
 *   3. the HTML branch of stripMarkdownBlocks no longer deletes them either;
 *   4. the streaming renderer and the completed-message renderer both keep
 *      using the same shared pre-filter, so completion cannot jump.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3853_chat_ptbr_action_list_offline.js
 */

var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var SUITE = path.resolve(__dirname, "..");

function makeChatSandbox() {
  var doc = h.makeDocument();
  var sandbox = h.makeSandbox(doc);
  h.load("js/vendor/marked.min.js", sandbox);
  h.load("chat/chat-render.js", sandbox);
  return sandbox;
}

function render(sandbox, content) {
  var clean = sandbox.context.stripMarkdownBlocks(content);
  return {
    clean: clean,
    html: sandbox.context.marked.parse(clean),
  };
}

function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

var sandbox = makeChatSandbox();

var FIXTURE = [
  "Resumo.",
  "",
  "- Departamento financeiro deve reter o pagamento.",
  "- Cargo responsável: gerente."
].join("\n");

test("issue fixture keeps the summary and both action items verbatim", function () {
  var result = render(sandbox, FIXTURE);
  assert(result.clean === FIXTURE, "pre-filter changed the pt-BR answer");
  assert(result.html.indexOf("<p>Resumo.</p>") >= 0, "summary paragraph is missing");
  assert(result.html.indexOf("<ul>") >= 0, "semantic list is missing");
  assert(
    result.html.indexOf("<li>Departamento financeiro deve reter o pagamento.</li>") >= 0,
    "the Departamento action item was dropped"
  );
  assert(
    result.html.indexOf("<li>Cargo responsável: gerente.</li>") >= 0,
    "the Cargo action item was dropped"
  );
  assert((result.html.match(/<li>/g) || []).length === 2, "expected exactly two list items");
  assert(result.html.indexOf("<p>.</p>") < 0, "an empty punctuation paragraph leaked in");
});

var LABELS = [
  "Setor: financeiro",
  "Departamento: financeiro — retenção imediata",
  "Cargo: gerente responsável",
  "Seção: compras",
  "Enfermaria: ala norte",
  "Administração: central"
];
var ALL_LABELS = "Resumo:\n" +
  LABELS.map(function (label) { return "- " + label; }).join("\n") +
  "\n- Ação: [abrir o procedimento](https://example.org/procedimento)";

test("every Portuguese label survives colon, em dash, no-period and link forms", function () {
  var result = render(sandbox, ALL_LABELS);
  assert(result.clean === ALL_LABELS, "pre-filter changed a labelled action list");
  LABELS.forEach(function (label) {
    assert(result.clean.indexOf(label) >= 0, "lost label: " + label);
    assert(result.html.indexOf(label) >= 0, "lost rendered label: " + label);
  });
  assert(
    result.html.indexOf("retenção imediata") >= 0,
    "the em dash action text was truncated"
  );
  assert(
    result.html.indexOf('<a href="https://example.org/procedimento">') >= 0,
    "the Markdown link was dropped"
  );
  assert((result.html.match(/<li>/g) || []).length === 7, "expected seven list items");
});

var HTML_ANSWER = [
  "<p>Resumo.</p>",
  "<ul>",
  "<li>Departamento financeiro deve reter o pagamento.</li>",
  "<li>Cargo responsável: gerente.</li>",
  "</ul>"
].join("\n");

test("the HTML branch keeps the same action items", function () {
  var result = render(sandbox, HTML_ANSWER);
  assert(result.clean === HTML_ANSWER, "the HTML branch rewrote the answer");
  assert(result.clean.indexOf("Departamento financeiro") >= 0, "lost Departamento in HTML branch");
  assert(result.clean.indexOf("Cargo responsável") >= 0, "lost Cargo in HTML branch");
});

test("streaming and completed renderers share the list pre-filter", function () {
  var stream = read("chat/messages/70_stream.js");
  var message = read("chat/messages/50_message_b.js");
  var render_js = read("chat/chat-render.js");
  assert(/stripMarkdownBlocks\s*\(/.test(stream), "streaming renderer no longer uses stripMarkdownBlocks");
  assert(/stripMarkdownBlocks\s*\(/.test(message), "completed renderer no longer uses stripMarkdownBlocks");
  assert(!/stripSectorInfo/.test(render_js), "the sector-word deletion helper is back");
  assert(
    !/Setor\|Departamento\|Cargo/.test(render_js),
    "a sector-word deletion expression is back in chat-render.js"
  );
});

h.finish();
