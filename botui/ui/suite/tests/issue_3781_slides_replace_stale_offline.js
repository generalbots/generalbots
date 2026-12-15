#!/usr/bin/env node
"use strict";

/*
 * #3781 — Slides Replace used the replacement value snapshotted by an earlier
 * Find, and Replace All applied a second regular expression over the full
 * field. That changed words that were not in the current preview (EU inside
 * EU-West, IVA inside IVAÇÃO) and could write the previous query.
 *
 * These cases run the shipped outline/find modules in the tiny DOM harness:
 *   - typing the replacement before or after Find has identical results;
 *   - every action re-reads both inputs and re-scans the current text;
 *   - only spans produced by the current query are edited, with Unicode
 *     letter/number/mark boundaries and the documented hyphen rule
 *     (EU-West is one word, so whole-word EU matches only the standalone EU);
 *   - preview rows match the changed spans and the Replace all status reports
 *     exactly the spans rewritten, including no-op matches already equal to
 *     the replacement; a second pass reports no matches and writes nothing;
 *   - a late click on a stale preview cannot write the old target, the old
 *     replacement, another deck or a slide removed from the rail;
 *   - notes and table cells share the same span list; Replace one and Replace
 *     all each take one undo/redo step and notes survive reopening;
 *   - fixtures use the shipped .sl-thumb-rail wrapper (#3806).
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3781_slides_replace_stale_offline.js
 */

var h = require("./webtest-slides-outline/00_harness");

var doc = h.document;
var test = h.test;
var assert = h.assert;
var equal = h.equal;

function element(type, text, id) {
  var el = doc.createElement("div");
  el.className = "sl-element";
  el.setAttribute("data-type", type);
  el.setAttribute("data-id", id);
  var node = doc.createElement("p");
  node.textContent = text;
  el.appendChild(node);
  return el;
}

function deck(texts) {
  var app = h.fixture();
  var host = doc.createElement("div");
  host.id = "sidebar-thumbs";
  app.appendChild(host);
  var canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  app.appendChild(canvas);
  var thumb = doc.createElement("div");
  thumb.className = "sl-thumb";
  thumb.setAttribute("data-index", "0");
  texts.forEach(function (spec) {
    if (spec.type === "table") {
      var table = doc.createElement("div");
      table.className = "sl-element";
      table.setAttribute("data-type", "table");
      table.setAttribute("data-id", spec.id);
      var cell = doc.createElement("td");
      cell.textContent = spec.text;
      table.appendChild(cell);
      thumb.appendChild(table);
    } else {
      thumb.appendChild(element(spec.type, spec.text, spec.id));
    }
  });
  var rail = doc.createElement("div");
  rail.className = "sl-thumb-rail";
  rail.appendChild(thumb);
  host.appendChild(rail);
  return { app: app, host: host, thumb: thumb, canvas: canvas };
}

function openFind(find, replace, cases, whole) {
  h.F.open();
  doc.getElementById("slides-fr-find").value = find;
  doc.getElementById("slides-fr-replace").value = replace || "";
  doc.getElementById("slides-fr-case").checked = !!cases;
  doc.getElementById("slides-fr-whole").checked = !!whole;
  h.byKey("slides-outline-fr-find-btn").click();
}

function setReplace(value) { doc.getElementById("slides-fr-replace").value = value; }
function matches() { return doc.querySelectorAll(".slides-fr-match"); }
function replaceOne(index) {
  matches()[index].querySelectorAll("button")[1].click();
}
function replaceAll() { h.byKey("slides-outline-fr-all").click(); }
function textOf(d) { return d.thumb.querySelector("p").textContent; }
function statusText() { return doc.getElementById("slides-tools-status").textContent; }

test("[RUNTIME] #3781 replacement typed after Find is used by Replace", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "", false, true);
  equal(matches().length, 1, "one current match");
  setReplace("NEW");
  replaceOne(0);
  equal(textOf(d), "NEW contract", "current replacement written, not the find-time value");
});

test("[RUNTIME] #3781 replacement typed before Find gives the same result", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  replaceOne(0);
  equal(textOf(d), "NEW contract", "same result regardless of typing order");
});

test("[RUNTIME] #3781 Replace all keeps the hyphenated identifier EU-West", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU EU-West", id: "x0" }]);
  openFind("EU", "", false, true);
  equal(matches().length, 1, "preview only selects the standalone EU");
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW EU-West", "EU-West is not a whole-word match");
});

test("[RUNTIME] #3781 Replace all is independent of typing order", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU EU-West", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  replaceAll();
  equal(textOf(d), "NEW EU-West", "same result with NEW typed before Find");
});

test("[RUNTIME] #3781 whole-word count equals the changed span on EU EU-West", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU EU-West", id: "x0" }]);
  openFind("EU", "", false, true);
  equal(matches().length, 1, "one preview row for the standalone EU");
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW EU-West", "hyphen keeps EU-West as one word");
  assert(statusText().indexOf("Replaced 1 item(s)") >= 0,
    "status must report the one rewritten span, got: " + statusText());
  replaceAll();
  equal(textOf(d), "NEW EU-West", "a second pass writes nothing");
  assert(statusText().indexOf("No matches to replace") >= 0,
    "a second pass reports no matches, got: " + statusText());
});

test("[RUNTIME] #3781 substring rule changes both EU spans and reports 2", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU EU-West", id: "x0" }]);
  openFind("EU", "", false, false);
  equal(matches().length, 2, "without whole words both EU occurrences preview");
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW NEW-West", "both spans change under the substring rule");
  assert(statusText().indexOf("Replaced 2 item(s)") >= 0,
    "status matches the two rewritten spans, got: " + statusText());
  replaceAll();
  equal(textOf(d), "NEW NEW-West", "a second pass writes nothing");
});

test("[RUNTIME] #3781 count ignores matches already equal to the replacement", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU eu", id: "x0" }]);
  openFind("eu", "", false, true);
  equal(matches().length, 2, "case-insensitive query previews both spellings");
  setReplace("EU");
  replaceAll();
  equal(textOf(d), "EU EU", "only the lower-case match needs rewriting");
  assert(statusText().indexOf("Replaced 1 item(s)") >= 0,
    "one actual replacement must not be counted as two, got: " + statusText());
});

test("[RUNTIME] #3781 hyphen rule applies to notes and table cells", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([
    { type: "text", text: "EU body", id: "x0" },
    { type: "table", text: "EU EU-West", id: "tab0" }
  ]);
  h.O.save("notes", { "0": [{ id: "n1", text: "EU EU-West" }] });
  openFind("EU", "", false, true);
  equal(matches().length, 3, "body, table cell and note each preview one span");
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW body", "text element");
  equal(d.thumb.querySelector("td").textContent, "NEW EU-West", "table cell keeps EU-West");
  equal(h.O.load("notes", {})["0"][0].text, "NEW EU-West", "note keeps EU-West");
  assert(statusText().indexOf("Replaced 3 item(s)") >= 0,
    "one replacement per logical field, got: " + statusText());
  replaceAll();
  equal(h.O.load("notes", {})["0"][0].text, "NEW EU-West", "second pass leaves notes intact");
});

test("[RUNTIME] #3781 IVA inside IVAÇÃO remains intact", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "IVA IVAÇÃO", id: "x0" }]);
  openFind("IVA", "NEW", false, true);
  equal(matches().length, 1, "accented letters are word characters");
  replaceAll();
  equal(textOf(d), "NEW IVAÇÃO", "the suffix is not a second match");
});

test("[RUNTIME] #3781 changing the query only replaces the current query", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "old old new", id: "x0" }]);
  openFind("old", "X", false, false);
  equal(matches().length, 2, "old query previewed first");
  var query = doc.getElementById("slides-fr-find");
  query.value = "new";
  query.dispatchEvent({ type: "input" });
  equal(matches().length, 0, "changing the query invalidates the preview");
  setReplace("Y");
  replaceAll();
  equal(textOf(d), "old old Y", "stale old-query preview was not written");
});

test("[RUNTIME] #3781 a late Replace click cannot use the old query", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU IVA", id: "x0" }]);
  openFind("EU", "OLD", false, true);
  var late = matches()[0].querySelectorAll("button")[1];
  doc.getElementById("slides-fr-find").value = "IVA";
  setReplace("NEW");
  late.click();
  equal(textOf(d), "EU IVA", "the stale EU target was not written");
  equal(matches().length, 1, "preview refreshed for the current query");
  replaceOne(0);
  equal(textOf(d), "EU NEW", "current IVA target can now be replaced");
});

test("[RUNTIME] #3781 a late Replace click uses the current replacement value", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "OLD", false, true);
  var late = matches()[0].querySelectorAll("button")[1];
  setReplace("NEW");
  late.click();
  equal(textOf(d), "NEW contract", "current input value is read at commit time");
});

test("[RUNTIME] #3781 a changed source invalidates the previewed target", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  var late = matches()[0].querySelectorAll("button")[1];
  d.thumb.querySelector("p").textContent = "EU revised";
  late.click();
  equal(textOf(d), "EU revised", "no write against a changed source");
});

test("[RUNTIME] #3781 deliberate empty replacement removes only the match", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "OLD", false, true);
  setReplace("");
  replaceOne(0);
  equal(textOf(d), " contract", "empty replacement is preserved");
});

test("[RUNTIME] #3781 literal $1 is not a regular-expression substitution", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU cost", id: "x0" }]);
  openFind("EU", "", false, true);
  setReplace("$1");
  replaceAll();
  equal(textOf(d), "$1 cost", "replacement is literal text");
});

test("[RUNTIME] #3781 repeated hits are all replaced in one pass", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU EU EU", id: "x0" }]);
  openFind("EU", "", false, true);
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW NEW NEW", "every current span edited once");
  assert(doc.getElementById("slides-tools-status").textContent.indexOf("3") >= 0,
    "status reports the three actual matches changed");
});

test("[RUNTIME] #3781 notes and table cells use the same current spans", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([
    { type: "text", text: "EU body", id: "x0" },
    { type: "table", text: "EU", id: "tab0" }
  ]);
  h.O.save("notes", { "0": [{ id: "n1", text: "EU note" }] });
  openFind("EU", "", false, true);
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW body", "text element");
  equal(d.thumb.querySelector("td").textContent, "NEW", "table cell");
  equal(h.O.load("notes", {})["0"][0].text, "NEW note", "note");
});

test("[RUNTIME] #3781 thumbnail and canvas copies of one field are grouped", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  d.canvas.appendChild(element("text", "EU contract", "x0"));
  openFind("EU", "", false, true);
  equal(matches().length, 1, "one row for the logical field");
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW contract", "thumbnail updated");
  equal(d.canvas.querySelector("p").textContent, "NEW contract", "canvas updated");
});

test("[RUNTIME] #3781 Replace all is one undo and redo step", function () {
  h.resetUndo();
  h.clearStorage();
  var d = deck([{ type: "text", text: "EU EU", id: "x0" }]);
  openFind("EU", "", false, true);
  setReplace("NEW");
  replaceAll();
  equal(textOf(d), "NEW NEW", "replaced");
  h.O.undo();
  equal(textOf(d), "EU EU", "undo restored the exact text");
  h.O.redo();
  equal(textOf(d), "NEW NEW", "redo restored the replacement");
});

test("[RUNTIME] #3781 Replace one undo and redo are one step each", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "EU EU", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  replaceOne(0);
  equal(textOf(d), "NEW EU", "one span replaced");
  h.O.undo();
  equal(textOf(d), "EU EU", "undo restored the exact text");
  h.O.redo();
  equal(textOf(d), "NEW EU", "redo restored exactly one replacement");
});

test("[RUNTIME] #3781 changing Match case invalidates a stale row", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "EU eu", id: "x0" }]);
  openFind("eu", "NEW", false, true);
  equal(matches().length, 2, "case-insensitive preview first");
  var late = matches()[0].querySelectorAll("button")[1];
  var box = doc.getElementById("slides-fr-case");
  box.checked = true;
  box.dispatchEvent({ type: "change" });
  equal(matches().length, 0, "flag change asks for fresh results");
  late.click();
  equal(textOf(d), "EU eu", "stale lower-case target was not written");
  h.byKey("slides-outline-fr-find-btn").click();
  equal(matches().length, 1, "fresh case-sensitive scan finds only the lower-case eu");
  replaceOne(0);
  equal(textOf(d), "EU NEW", "the current target can be replaced");
});

test("[RUNTIME] #3781 an empty query cannot replace all", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  doc.getElementById("slides-fr-find").value = "";
  setReplace("X");
  replaceAll();
  equal(textOf(d), "EU contract", "no write without a query");
  assert(statusText().indexOf("Type text to find") >= 0,
    "empty query asks for text, got: " + statusText());
});

test("[RUNTIME] #3781 an all-no-op match reports Nothing changed", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "NEW NEW", id: "x0" }]);
  openFind("NEW", "NEW", false, true);
  replaceAll();
  equal(textOf(d), "NEW NEW", "same text is not rewritten");
  assert(statusText().indexOf("Nothing changed") >= 0,
    "status explains the no-op, got: " + statusText());
});

test("[RUNTIME] #3781 a slide removed from the rail cannot be written", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  var late = matches()[0].querySelectorAll("button")[1];
  d.host.removeChild(d.thumb.parentNode);
  late.click();
  equal(textOf(d), "EU contract", "detached slide keeps its text");
  assert(statusText().indexOf("No matches to replace") >= 0,
    "removed slide is no longer a target, got: " + statusText());
});

test("[RUNTIME] #3781 a combining mark keeps the word whole", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "EU\u0301 EU", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  equal(matches().length, 1, "EU followed by a combining mark is one word");
  replaceAll();
  equal(textOf(d), "EU\u0301 NEW", "only the standalone EU changed");
});

test("[RUNTIME] #3781 notes survive reopening the panel", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "body", id: "x0" }]);
  h.O.save("notes", { "0": [{ id: "n1", text: "EU one" }, { id: "n2", text: "EU two" }] });
  openFind("EU", "NEW", false, true);
  equal(matches().length, 2, "both notes preview");
  replaceAll();
  equal(h.O.load("notes", {})["0"][0].text, "NEW one", "first note saved");
  equal(h.O.load("notes", {})["0"][1].text, "NEW two", "second note saved");
  openFind("NEW", "", false, true);
  equal(matches().length, 2, "a reopened panel finds the persisted notes");
});

test("[RUNTIME] #3781 a preview from another deck cannot write", function () {
  h.resetUndo(); h.clearStorage();
  var d = deck([{ type: "text", text: "EU contract", id: "x0" }]);
  openFind("EU", "NEW", false, true);
  var late = matches()[0].querySelectorAll("button")[1];
  h.window.getSlidesPresentationId = function () { return "deck-B"; };
  setReplace("LATER");
  late.click();
  equal(textOf(d), "EU contract", "old-deck preview cannot write the new deck");
  h.byKey("slides-outline-fr-find-btn").click();
  replaceOne(0);
  equal(textOf(d), "LATER contract", "fresh results target the new deck");
  h.window.getSlidesPresentationId = function () { return "deck-A"; };
});

test("[STATIC] #3781 has one span engine and no second full-field regex", function () {
  var src = h.readFile("slides/modules/22_find_replace.js");
  assert(src.indexOf("function applyPreview") >= 0, "shared span application missing");
  assert(src.indexOf("new RegExp") < 0, "full-field regex replacement came back");
  assert(src.indexOf("readInputs()") >= 0, "action-time input read missing");
});

h.finish();
