#!/usr/bin/env node
"use strict";

/*
 * #3867 — bold, italic and underline changed only the author's markup. The
 * delta builder compared plain-text lengths, saw the selected text unchanged
 * and emitted the selection as a replacement of itself
 * ({position:2, content:"C", length:1, removeLength:1}), so the peer replayed
 * plain text and dropped the mark.
 *
 * The editor now sends one mark event (format + range + active) and the
 * receiver wraps or unwraps the inline tag over the same plain-text range. A
 * mark never rewrites text, so replaying it twice must not nest wrappers or
 * duplicate characters.
 *
 * Runs the shipped 01_state.js, 03_editor.js, 04_ui_b_format.js and
 * 05_collab.js in two independent Node vm contexts over tests/lib/mini_dom.js,
 * with a synthetic in-memory relay between the author and the peer.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3867_docs_format_collab_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;
const queue = [];

function test(name, fn) {
  queue.push({ name, fn });
}

function check(condition, label) {
  if (!condition) throw new Error(label);
}

function equal(actual, expected, label) {
  if (actual !== expected) {
    throw new Error(label + " (actual=" + JSON.stringify(actual) + ", expected=" + JSON.stringify(expected) + ")");
  }
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function tagCount(html, tag) {
  return (html.match(new RegExp("<" + tag + "\\b", "g")) || []).length;
}

class FakeEvent {
  constructor(type, init) {
    init = init || {};
    this.type = type;
    this.bubbles = !!init.bubbles;
    this.inputType = init.inputType || "";
    this.data = init.data === undefined ? null : init.data;
    this.defaultPrevented = false;
    this._stopped = false;
    this.getTargetRanges = () => [];
  }
  preventDefault() { this.defaultPrevented = true; }
  stopPropagation() { this._stopped = true; }
}

/* One editor: the real modules, a recorded collaboration adapter and a
 * simulated selection. `gbFormat` mimics the browser's execCommand output so
 * docsFormat() drives the same code path as a toolbar click. */
function boot(options) {
  options = options || {};
  const document = createDocument();
  const host = document.createElement("div");
  host.id = "docs-shell";
  document.body.appendChild(host);

  const content = document.createElement("div");
  content.id = "docs-content";
  host.appendChild(content);

  const article = document.createElement("article");
  article.className = "docs-doc-view";
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = options.docId || "d1";
  article.innerHTML = options.html === undefined ? "<p>ABCD</p>" : options.html;
  content.appendChild(article);

  const selection = { start: 0, end: 0 };
  const edits = [];
  const collab = {
    connected: options.connected !== false,
    opts: null,
    isConnected() { return this.connected; },
    connect(opts) { this.opts = opts; return true; },
    sendEdit(edit) { edits.push(edit); },
    debouncedTypingStart() {},
    sendCursor() {},
    sendTypingStop() {},
    sendSelection() {},
    helpers: { renderTypingIndicator() {} }
  };

  const sandbox = {
    console,
    document,
    Event: FakeEvent,
    GBCollab: collab,
    bindDocsClose() {},
    scheduleSave() {},
    flushDocSave() {},
    setCaretPosition() {},
    gbLogError() {}
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;

  vm.createContext(sandbox);
  [
    "docs/modules/01_state.js",
    "docs/modules/03_editor.js",
    "docs/modules/04_ui_b_format.js",
    "docs/modules/05_collab.js"
  ].forEach((rel) => {
    vm.runInContext(readSuite(rel), sandbox, { filename: rel });
  });

  /* The real modules read the browser selection; the harness supplies one. */
  sandbox.getSelectionCharacterOffsets = function () {
    return { start: selection.start, end: selection.end };
  };
  sandbox.getCaretCharacterOffsetWithin = function () { return selection.start; };
  sandbox.gbFormat = function (command) {
    if (command === "styleWithCSS") return true;
    if (!sandbox.docsInlineMarkState) return false;
    const active = !sandbox.docsInlineMarkState(article, selection.start, selection.end, command);
    sandbox.docsApplyInlineMark(article, selection.start, selection.end - selection.start, command, active);
    return true;
  };

  sandbox.attachEditorHandlers(host);
  if (options.initCollab) sandbox.initCollab();

  return {
    sandbox,
    document,
    article,
    collab,
    edits,
    setSelection(start, end) { selection.start = start; selection.end = end; },
    command(name) { sandbox.docsFormat(name); },
    beforeinput(inputType) {
      article.dispatchEvent(new FakeEvent("beforeinput", { inputType: inputType }));
    },
    input() {
      article.dispatchEvent(new FakeEvent("input", { bubbles: true }));
    },
    peer: collab.opts
  };
}

function peerRun(options) {
  return boot(Object.assign({ initCollab: true }, options || {}));
}

function deliver(author, peer, repeat) {
  const sent = author.edits.splice(0);
  for (let round = 0; round < (repeat || 1); round += 1) {
    sent.forEach((msg) => peer.peer.onEdit(msg));
  }
  return sent;
}

test("bold emits a mark event, not a self-replacement", () => {
  const author = boot();
  author.setSelection(2, 3);
  author.command("bold");
  equal(author.edits.length, 1, "exactly one collaboration event must travel");
  const edit = author.edits[0];
  equal(edit.format, "bold", "the event must name the mark");
  equal(edit.active, true, "the author turned bold on");
  equal(edit.position, 2, "the mark starts at the pre-command selection");
  equal(edit.length, 1, "the mark covers the selected character");
  equal(edit.content, "", "a mark event carries no text replacement");
  equal(edit.removeLength, 0, "a mark event removes no text");
  equal(author.article.innerHTML, "<p>AB<strong>C</strong>D</p>", "the author sees inline bold markup");
  equal(author.article.textContent, "ABCD", "the author text is unchanged");
});

test("bold applies on the peer without duplicating text", () => {
  const author = boot();
  const peer = peerRun();
  author.setSelection(2, 3);
  author.command("bold");
  deliver(author, peer);
  equal(peer.article.innerHTML, "<p>AB<strong>C</strong>D</p>", "the peer receives the inline tag");
  equal(peer.article.textContent, "ABCD", "the peer text is neither duplicated nor lost");
  equal(tagCount(peer.article.innerHTML, "strong"), 1, "exactly one wrapper");
});

test("italic and underline apply on the peer", () => {
  const cases = [["italic", "em"], ["underline", "u"]];
  cases.forEach(([command, tag]) => {
    const author = boot();
    const peer = peerRun();
    author.setSelection(2, 3);
    author.command(command);
    equal(author.edits[0].format, command, command + " names its mark");
    deliver(author, peer);
    equal(peer.article.innerHTML, "<p>AB<" + tag + ">C</" + tag + ">D</p>", command + " reaches the peer as the inline tag");
    equal(peer.article.textContent, "ABCD", command + " keeps the peer text intact");
  });
});

test("replaying the same mark event twice is idempotent", () => {
  const author = boot();
  const peer = peerRun();
  author.setSelection(2, 3);
  author.command("bold");
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, "<p>AB<strong>C</strong>D</p>", "a repeated mark must not nest or wrap again");
  equal(tagCount(peer.article.innerHTML, "strong"), 1, "still exactly one wrapper");
  equal(peer.article.textContent, "ABCD", "no duplicated character");
  equal(author.article.innerHTML, "<p>AB<strong>C</strong>D</p>", "the author is unchanged by the replay");
});

test("toggling bold off reaches the peer and is idempotent", () => {
  const author = boot();
  const peer = peerRun();
  author.setSelection(2, 3);
  author.command("bold");
  deliver(author, peer);
  equal(peer.article.innerHTML, "<p>AB<strong>C</strong>D</p>", "bold is on");
  author.command("bold");
  equal(author.edits.length, 1, "the toggle-off still emits one event");
  equal(author.edits[0].active, false, "the event reports the mark as removed");
  equal(author.article.innerHTML, "<p>ABCD</p>", "the author removed the wrapper");
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, "<p>ABCD</p>", "the peer removed the wrapper");
  equal(peer.article.textContent, "ABCD", "the peer text is intact");
});

test("toggling bold off inside a larger bold run keeps the rest bold on the peer", () => {
  const author = boot({ html: "<p><strong>ABC</strong>D</p>" });
  const peer = peerRun({ html: "<p><strong>ABC</strong>D</p>" });
  author.setSelection(2, 3);
  author.beforeinput("formatBold");
  author.article.innerHTML = "<p><strong>AB</strong>CD</p>";
  author.input();
  equal(author.edits.length, 1, "one mark event removes bold from C");
  equal(author.edits[0].active, false, "the event reports bold removed");
  deliver(author, peer);
  equal(peer.article.innerHTML, "<p><strong>AB</strong>CD</p>", "only C loses bold on the peer");
  equal(peer.article.textContent, "ABCD", "the peer text is intact");
});

test("a native beforeinput format command travels even without docsFormat", () => {
  const author = boot();
  const peer = peerRun();
  author.setSelection(2, 3);
  author.beforeinput("formatItalic");
  author.sandbox.docsApplyInlineMark(author.article, 2, 1, "italic", true);
  author.input();
  equal(author.edits.length, 1, "the input listener emits exactly one event");
  equal(author.edits[0].format, "italic", "the inputType names the mark");
  equal(author.edits[0].content, "", "no plain-text replacement is emitted");
  deliver(author, peer);
  equal(peer.article.innerHTML, "<p>AB<em>C</em>D</p>", "the peer applies the native command");
  equal(peer.article.textContent, "ABCD", "the peer text is unchanged");
});

test("styleWithCSS spans from the native command are recognised", () => {
  const author = boot({ html: '<p>AB<span style="font-weight: bold;">C</span>D</p>' });
  const peer = peerRun();
  author.article.querySelector("span").style.fontWeight = "bold";
  author.setSelection(2, 3);
  author.beforeinput("formatBold");
  author.input();
  equal(author.edits.length, 1, "a style-based bold still emits one event");
  equal(author.edits[0].active, true, "the span is recognised as bold");
  equal(author.edits[0].format, "bold", "the event names bold");
  deliver(author, peer);
  equal(peer.article.innerHTML, "<p>AB<strong>C</strong>D</p>", "the peer gets a semantic inline tag");
  equal(peer.article.textContent, "ABCD", "the text is unchanged");
});

test("an unmapped format command never replays as plain text", () => {
  const author = boot();
  author.setSelection(2, 3);
  author.beforeinput("formatStrikeThrough");
  author.input();
  equal(author.edits.length, 0, "a format the receiver cannot express must not become a text replacement");
  equal(author.article.textContent, "ABCD", "the author text is unchanged");
});

test("a disconnected collaborator receives no mark event", () => {
  const author = boot({ connected: false });
  author.setSelection(2, 3);
  author.command("bold");
  equal(author.edits.length, 0, "no mark may be sent while disconnected");
  equal(author.article.textContent, "ABCD", "the local document still formats");
});

test("ordinary typing after a mark still emits a text delta", () => {
  const author = boot();
  author.setSelection(2, 3);
  author.command("bold");
  author.edits.splice(0);
  author.setSelection(3, 3);
  author.beforeinput("insertText");
  author.article.innerHTML = "<p>AB<strong>CX</strong>D</p>";
  author.input();
  equal(author.edits.length, 1, "typing emits one event");
  equal(author.edits[0].content, "X", "the text delta still carries the typed character");
  equal(author.edits[0].removeLength, 0, "typing removes nothing");
  check(!author.edits[0].format, "typing must not be tagged as formatting");
});

(async function runTests() {
  for (const job of queue) {
    try {
      await job.fn();
      passed += 1;
      console.log("[PASS] " + job.name);
    } catch (error) {
      failed += 1;
      console.log("[FAIL] " + job.name + " :: " + (error && error.message ? error.message : error));
    }
  }
  console.log("issue #3867 docs formatting collaboration: " + passed + " passed, " + failed + " failed");
  if (failed > 0) process.exit(1);
})();
