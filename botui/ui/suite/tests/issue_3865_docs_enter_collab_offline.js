#!/usr/bin/env node
"use strict";

/*
 * #3865 — Enter and Shift+Enter changed only the author's layout. The delta
 * builder compared plain-text lengths and selection width: a paragraph split
 * and a soft break both leave "ABCD" unchanged with a collapsed caret, so it
 * returned null and the input listener skipped sendEdit. The peer kept one
 * continuous paragraph.
 *
 * The editor now emits a distinct paragraph/line-break operation carrying the
 * block(s) the key produced. This regression drives the shipped editor in two
 * independent Node vm contexts over tests/lib/mini_dom.js, relays the real
 * recorded events into the real receive path (05_collab.js), and asserts the
 * peer ends byte-identical to the author for both keys. Replaying every event
 * twice must not split, duplicate or re-wrap anything.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3865_docs_enter_collab_offline.js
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
    updatePageCount() {},
    docsSanitizeHtml(value) { return value; },
    gbLogError() {}
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;

  vm.createContext(sandbox);
  [
    "docs/modules/01_state.js",
    "docs/modules/03_editor.js",
    "docs/modules/05_collab.js",
    "docs/modules/05a_collab_structure.js"
  ].forEach((rel) => {
    vm.runInContext(readSuite(rel), sandbox, { filename: rel });
  });

  /* The editor reads the browser selection; the harness supplies one. */
  sandbox.getSelectionCharacterOffsets = function () {
    return { start: selection.start, end: selection.end };
  };
  sandbox.getCaretCharacterOffsetWithin = function () { return selection.start; };

  sandbox.attachEditorHandlers(host);
  if (options.initCollab) sandbox.initCollab();

  return {
    sandbox,
    document,
    article,
    collab,
    edits,
    setSelection(start, end) { selection.start = start; selection.end = end; },
    beforeinput(inputType) {
      article.dispatchEvent(new FakeEvent("beforeinput", { inputType: inputType }));
    },
    input() {
      article.dispatchEvent(new FakeEvent("input", { bubbles: true }));
    },
    press(key, htmlAfter, position) {
      this.setSelection(position, position);
      this.beforeinput(key === "Enter" ? "insertParagraph" : "insertLineBreak");
      article.innerHTML = htmlAfter;
      this.input();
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

function replay(html, msg) {
  const peer = peerRun({ html: html });
  peer.peer.onEdit(msg);
  return peer.article.innerHTML;
}

test("Enter emits one paragraph operation and the peer matches the author", () => {
  const author = boot();
  const peer = peerRun();
  author.press("Enter", "<p>AB</p><p>CD</p>", 2);
  equal(author.edits.length, 1, "Enter must emit exactly one collaboration event");
  const edit = author.edits[0];
  equal(edit.format, "paragraph", "the event must be a paragraph operation");
  equal(edit.position, 2, "the split point is the pre-edit caret");
  equal(edit.content.indexOf("\"first\"") > 0, true, "the event carries the first block snapshot");
  equal(edit.content.indexOf("\"second\"") > 0, true, "the event carries the second block snapshot");
  equal(edit.length, 0, "a split inserts no plain text");
  equal(edit.removeLength, 0, "a split removes no plain text");
  deliver(author, peer);
  equal(peer.article.innerHTML, author.article.innerHTML, "the peer must end byte-identical to the author");
  equal(peer.article.innerHTML, "<p>AB</p><p>CD</p>", "the peer sees two paragraphs");
  equal(peer.article.textContent, "ABCD", "the peer text is unchanged");
  equal(tagCount(peer.article.innerHTML, "p"), 2, "exactly two paragraphs");
});

test("Shift+Enter emits one line-break operation and the peer matches the author", () => {
  const author = boot();
  const peer = peerRun();
  author.press("Shift+Enter", "<p>AB<br>CD</p>", 2);
  equal(author.edits.length, 1, "Shift+Enter must emit exactly one collaboration event");
  const edit = author.edits[0];
  equal(edit.format, "lineBreak", "the event must be a soft line-break operation");
  equal(edit.position, 2, "the break sits at the pre-edit caret");
  equal(edit.length, 0, "a soft break inserts no plain text");
  equal(edit.removeLength, 0, "a soft break removes no plain text");
  deliver(author, peer);
  equal(peer.article.innerHTML, author.article.innerHTML, "the peer must end byte-identical to the author");
  equal(peer.article.innerHTML, "<p>AB<br>CD</p>", "the peer sees the soft break");
  equal(peer.article.textContent, "ABCD", "the peer text is unchanged");
  equal(tagCount(peer.article.innerHTML, "br"), 1, "exactly one line break");
  equal(tagCount(peer.article.innerHTML, "p"), 1, "the soft break stays inside one paragraph");
});

test("replaying the paragraph operation twice is idempotent", () => {
  const author = boot();
  const peer = peerRun();
  author.press("Enter", "<p>AB</p><p>CD</p>", 2);
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, "<p>AB</p><p>CD</p>", "a repeated paragraph event must not split again");
  equal(peer.article.textContent, "ABCD", "no duplicated or lost text");
  equal(tagCount(peer.article.innerHTML, "p"), 2, "still exactly two paragraphs");
});

test("replaying the line-break operation twice is idempotent", () => {
  const author = boot();
  const peer = peerRun();
  author.press("Shift+Enter", "<p>AB<br>CD</p>", 2);
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, "<p>AB<br>CD</p>", "a repeated soft break must not insert a second br");
  equal(peer.article.textContent, "ABCD", "no duplicated or lost text");
  equal(tagCount(peer.article.innerHTML, "br"), 1, "still exactly one br");
});

test("a paragraph split inside bold keeps the mark on both halves", () => {
  const html = "<p><strong>ABCD</strong></p>";
  const after = "<p><strong>AB</strong></p><p><strong>CD</strong></p>";
  const author = boot({ html: html });
  const peer = peerRun({ html: html });
  author.press("Enter", after, 2);
  equal(author.edits[0].format, "paragraph", "the split of a bold block is still a paragraph operation");
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, after, "both halves keep the inline mark");
  equal(peer.article.innerHTML, author.article.innerHTML, "the peer matches the author");
  equal(tagCount(peer.article.innerHTML, "strong"), 2, "one wrapper per half, not a nested replay");
  equal(peer.article.textContent, "ABCD", "the peer text is unchanged");
});

test("a soft break inside bold keeps the mark around the break", () => {
  const html = "<p><strong>ABCD</strong></p>";
  const after = "<p><strong>AB<br>CD</strong></p>";
  const author = boot({ html: html });
  const peer = peerRun({ html: html });
  author.press("Shift+Enter", after, 2);
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, after, "the peer keeps the bold run and the break");
  equal(peer.article.innerHTML, author.article.innerHTML, "the peer matches the author");
  equal(tagCount(peer.article.innerHTML, "strong"), 1, "still one bold wrapper");
  equal(tagCount(peer.article.innerHTML, "br"), 1, "still one line break");
});

test("a paragraph split inside a list item keeps the list nesting", () => {
  const html = "<ul><li>ABCD</li></ul>";
  const after = "<ul><li>AB</li><li>CD</li></ul>";
  const author = boot({ html: html });
  const peer = peerRun({ html: html });
  author.press("Enter", after, 2);
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, after, "the peer keeps the list and splits the item");
  equal(peer.article.innerHTML, author.article.innerHTML, "the peer matches the author");
  equal(tagCount(peer.article.innerHTML, "ul"), 1, "one list");
  equal(tagCount(peer.article.innerHTML, "li"), 2, "two list items");
});

test("a split keeps block attributes and any following block", () => {
  const html = '<p class="lead">ABCD</p><p>EF</p>';
  const after = '<p class="lead">AB</p><p class="lead">CD</p><p>EF</p>';
  const author = boot({ html: html });
  const peer = peerRun({ html: html });
  author.press("Enter", after, 2);
  deliver(author, peer, 2);
  equal(peer.article.innerHTML, after, "the class attribute survives on both halves and EF stays put");
  equal(peer.article.innerHTML, author.article.innerHTML, "the peer matches the author");
  equal(tagCount(peer.article.innerHTML, "p"), 3, "exactly three paragraphs");
});

test("ordinary typing still travels as a text delta, not a structural event", () => {
  const author = boot();
  author.setSelection(2, 2);
  author.beforeinput("insertText");
  author.article.innerHTML = "<p>ABxCD</p>";
  author.input();
  equal(author.edits.length, 1, "typing emits one event");
  equal(author.edits[0].content, "x", "the text delta still carries the typed character");
  equal(author.edits[0].removeLength, 0, "typing removes nothing");
  check(!author.edits[0].format, "typing must not be tagged as a structural key");
});

test("a disconnected collaborator receives no structural event", () => {
  const author = boot({ connected: false });
  author.press("Enter", "<p>AB</p><p>CD</p>", 2);
  equal(author.edits.length, 0, "no paragraph event may be sent while disconnected");
  equal(author.article.innerHTML, "<p>AB</p><p>CD</p>", "the local document still splits");
});

test("the recorded events replay independently onto a fresh peer", () => {
  const author = boot();
  author.press("Enter", "<p>AB</p><p>CD</p>", 2);
  const paragraph = author.edits.shift();
  const paragraphHtml = replay("<p>ABCD</p>", paragraph);
  equal(paragraphHtml, "<p>AB</p><p>CD</p>", "the paragraph event alone reproduces the split");
  const softAuthor = boot();
  softAuthor.press("Shift+Enter", "<p>AB<br>CD</p>", 2);
  const lineBreak = softAuthor.edits.shift();
  const lineBreakHtml = replay("<p>ABCD</p>", lineBreak);
  equal(lineBreakHtml, "<p>AB<br>CD</p>", "the line-break event alone reproduces the soft break");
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
  console.log("issue #3865 docs enter collaboration: " + passed + " passed, " + failed + " failed");
  if (failed > 0) process.exit(1);
})();
