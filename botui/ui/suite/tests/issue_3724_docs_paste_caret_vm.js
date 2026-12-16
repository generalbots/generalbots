#!/usr/bin/env node
"use strict";

/*
 * Independent Node/VM re-verification for #3724.
 *
 * The shipped regression (issue_3724_docs_paste_offline.js) uses a hand-made
 * selection range whose setEnd() ignores the node argument. This harness uses
 * the text-node DOM in tests/lib/mini_text_dom.js, so 03_editor.js reads the
 * pre-edit selection with real range arithmetic and the captured sendEdit
 * payload is delivered to the other client's real 05_collab.js onEdit handler,
 * which runs the real applyDeltaEdit from 01_state.js.
 *
 * Covers the exact repro (paste "XY" after "abc" in "abcdef": the old code
 * emitted position 5, content "de" from the post-edit caret), paste at both
 * ends, replacement, cut/Delete/Backspace, a multi-block article, an
 * intervening remote edit and a second keystroke.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3724_docs_paste_caret_vm.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { SHOW_TEXT, createDocument, locate } = require("../../../tests/lib/mini_text_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function boot(options) {
  const document = createDocument();
  const host = document.createElement("div");
  host.setAttribute("id", "docs-content");
  document.body.appendChild(host);

  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3724";
  host.appendChild(article);

  if (typeof options.html === "string") {
    article.textContent = options.html;
  } else {
    for (const child of options.html) article.appendChild(child);
  }

  const selection = { range: null };
  const sandbox = {
    window: null,
    document,
    console,
    Date,
    JSON,
    Object,
    Array,
    String,
    RegExp,
    Math,
    Number,
    Promise,
    Map,
    NodeFilter: { SHOW_TEXT },
    setTimeout(fn) { fn(); return 0; },
    clearTimeout() {},
    bindDocsClose() {},
    scheduleSave() {},
    flushDocSave() {},
    location: { protocol: "http:", host: "localhost:3000" }
  };
  sandbox.getSelection = function () {
    return {
      rangeCount: selection.range ? 1 : 0,
      getRangeAt() { return selection.range; },
      removeAllRanges() { selection.range = null; },
      addRange(range) { selection.range = range; }
    };
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;

  const sent = [];
  const typing = [];
  let opts = null;
  sandbox.GBCollab = {
    connect(value) { opts = value; },
    isConnected() { return options.connected; },
    debouncedTypingStart(position) { typing.push(position); },
    sendEdit(payload) {
      sent.push(payload);
      if (options.deliverTo && typeof options.deliverTo.onEdit === "function") {
        options.deliverTo.onEdit(payload);
      }
    },
    sendTypingStop() {},
    sendSelection() {},
    sendCursor() {}
  };

  vm.createContext(sandbox);
  const run = (file) => vm.runInContext(
    fs.readFileSync(path.join(SUITE, file), "utf8"), sandbox, { filename: file }
  );
  run("docs/modules/01_state.js");
  run("docs/modules/03_editor.js");
  if (options.collab) run("docs/modules/05_collab.js");

  return {
    sandbox,
    document,
    article,
    sent,
    typing,
    selection,
    attach() { sandbox.attachEditorHandlers(host); },
    initCollab() { sandbox.initCollab(); },
    get opts() { return opts; }
  };
}

/* Browser mutation between beforeinput and input. */
function select(client, start, end) {
  const range = client.document.createRange();
  const from = locate(client.article, start);
  if (from.node) {
    range.setStart(from.node, from.local);
    if (typeof end === "number") {
      const to = locate(client.article, end);
      range.setEnd(to.node, to.local);
    } else {
      range.collapse(true);
    }
  } else {
    range.setStart(client.article, 0);
    range.collapse(true);
  }
  client.selection.range = range;
}

function mutate(client, start, end, insert) {
  if (end > start) {
    const range = client.document.createRange();
    const from = locate(client.article, start);
    const to = locate(client.article, end);
    if (from.node && to.node) {
      range.setStart(from.node, from.local);
      range.setEnd(to.node, to.local);
      range.deleteContents();
    }
  }
  const at = locate(client.article, start);
  if (!at.node) {
    if (insert) client.article.textContent = insert;
    select(client, insert ? insert.length : 0);
    return;
  }
  if (insert) at.node.insertData(at.local, insert);
  select(client, start + (insert ? insert.length : 0));
}

function beforeInput(client, inputType, data) {
  client.article.dispatchEvent({
    type: "beforeinput",
    inputType,
    data,
    getTargetRanges() { return []; }
  });
}

function fireInput(client) {
  client.article.dispatchEvent({ type: "input" });
}

function paste(client, start, end, data) {
  beforeInput(client, "insertFromPaste", data);
  mutate(client, start, end || start, data);
  fireInput(client);
}

function main() {
  // Peer first: its 05_collab init captures the real onEdit handler.
  const peer = boot({ html: "abcdef", collab: true, connected: false });
  peer.initCollab();
  check(!!peer.opts && typeof peer.opts.onEdit === "function", "peer captured shipped 05_collab onEdit");

  const sender = boot({ html: "abcdef", collab: false, connected: true, deliverTo: peer.opts });
  sender.attach();

  // 1. exact issue repro
  select(sender, 3);
  paste(sender, 3, 3, "XY");
  check(sender.article.textContent === "abcXYdef", "sender: abcXYdef");
  check(sender.sent.length === 1, "one sendEdit");
  const exact = sender.sent[0];
  check(exact.position === 3, "exact position 3, got " + exact.position);
  check(exact.content === "XY", "exact content XY, got <" + exact.content + ">");
  check(exact.length === 2, "exact length 2");
  check(exact.removeLength === 0, "exact removeLength 0");
  check(peer.article.textContent === "abcXYdef", "peer: abcXYdef");
  check(sender.typing[0] === 3, "typing start 3");

  // Guard: the bad payload from the issue still diverges, so the assertion above is meaningful.
  const bad = boot({ html: "abcdef", connected: false });
  bad.sandbox.applyDeltaEdit(bad.article, 5, "de", 0);
  check(bad.article.textContent === "abcdedef", "documented wrong payload (5,de) still yields abcdedef");

  // 2. paste at both ends
  const ends = boot({ html: "abcdef", connected: true });
  ends.attach();
  select(ends, 0);
  paste(ends, 0, 0, "XY");
  check(ends.article.textContent === "XYabcdef", "paste at start");
  select(ends, 8);
  paste(ends, 8, 8, "Z");
  check(ends.article.textContent === "XYabcdefZ", "paste at end");
  check(ends.sent[1].position === 8 && ends.sent[1].content === "Z", "end payload position 8 content Z");

  // 3. equal-length replacement of a noncollapsed selection
  const replace = boot({ html: "abcdef", connected: true });
  replace.attach();
  select(replace, 2, 4);
  paste(replace, 2, 4, "XY");
  check(replace.article.textContent === "abXYef", "replace text");
  check(replace.sent[0].position === 2, "replace position 2");
  check(replace.sent[0].content === "XY", "replace content XY");
  check(replace.sent[0].removeLength === 2, "replace removeLength 2");

  // 4. cut and forward Delete
  const cut = boot({ html: "abcdef", connected: true });
  cut.attach();
  select(cut, 1, 4);
  beforeInput(cut, "deleteByCut", null);
  mutate(cut, 1, 4, "");
  fireInput(cut);
  check(cut.article.textContent === "aef", "cut text");
  check(cut.sent[0].position === 1 && cut.sent[0].removeLength === 3, "cut payload");

  const del = boot({ html: "abcdef", connected: true });
  del.attach();
  select(del, 3);
  beforeInput(del, "deleteContentForward", null);
  mutate(del, 3, 4, "");
  fireInput(del);
  check(del.article.textContent === "abcef", "Delete text");
  check(del.sent[0].position === 3 && del.sent[0].removeLength === 1, "Delete payload");

  // 5. collapsed Backspace keeps the post-edit caret branch
  const back = boot({ html: "abcdef", connected: true });
  back.attach();
  select(back, 3);
  beforeInput(back, "deleteContentBackward", null);
  mutate(back, 2, 3, "");
  fireInput(back);
  check(back.article.textContent === "abdef", "Backspace text");
  check(back.sent[0].position === 2 && back.sent[0].removeLength === 1, "Backspace payload");

  // 6. multi-block article: paste at the boundary of two paragraph text nodes
  const multi = boot({ html: "one", connected: true });
  const second = multi.document.createElement("p");
  second.textContent = "two";
  multi.article.appendChild(second);
  multi.attach();
  check(multi.article.textContent === "onetwo", "multi-block initial text");
  select(multi, 3);
  paste(multi, 3, 3, "XY");
  check(multi.article.textContent === "oneXYtwo", "multi-block pasted text");
  check(multi.sent[0].position === 3 && multi.sent[0].content === "XY", "multi-block payload");

  // 7. an intervening remote edit, then a local paste after the original abc
  const remote = boot({ html: "abcdef", connected: true });
  remote.attach();
  remote.sandbox.applyDeltaEdit(remote.article, 2, "QQ", 0);
  check(remote.article.textContent === "abQQcdef", "remote edit applied");
  select(remote, 5);
  paste(remote, 5, 5, "XY");
  check(remote.article.textContent === "abQQcXYdef", "remote-then-paste text");
  check(remote.sent[0].position === 5, "remote-then-paste position 5, got " + remote.sent[0].position);
  check(remote.sent[0].content === "XY", "remote-then-paste content XY, got <" + remote.sent[0].content + ">");

  // 7b. a remote edit that empties the article leaves the same text node in
  // place, so the fingerprint alone cannot notice the length change. A local
  // paste immediately after it must not derive its offsets from the stale length.
  const emptied = boot({ html: "abcdef", connected: true });
  emptied.attach();
  select(emptied, 6);
  paste(emptied, 6, 6, "Z");
  check(emptied.article.textContent === "abcdefZ", "empty-cache baseline text");
  emptied.sandbox.applyDeltaEdit(emptied.article, 0, "", 7);
  check(emptied.article.textContent === "", "remote edit emptied the article");
  emptied.sent.length = 0;
  select(emptied, 0);
  paste(emptied, 0, 0, "XY");
  check(emptied.article.textContent === "XY", "paste after remote empty");
  check(emptied.sent.length === 1, "paste after remote empty emits one edit");
  check(emptied.sent[0].position === 0, "paste after remote empty position 0, got " + emptied.sent[0].position);
  check(emptied.sent[0].content === "XY", "paste after remote empty content XY, got <" + emptied.sent[0].content + ">");
  check(emptied.sent[0].removeLength === 0, "paste after remote empty removeLength 0");

  // 8. two local edits in a row (no structural replacement between them)
  const seq = boot({ html: "abcdef", connected: true });
  seq.attach();
  select(seq, 3);
  paste(seq, 3, 3, "XY");
  select(seq, 5);
  paste(seq, 5, 5, "Z");
  check(seq.article.textContent === "abcXYZdef", "typing after paste");
  check(seq.sent[1].position === 5 && seq.sent[1].content === "Z", "second edit anchored at 5");

  // 9. UTF-16 surrogate pair (length is code units on both ends)
  const emoji = boot({ html: "abcdef", connected: true });
  emoji.attach();
  select(emoji, 3);
  paste(emoji, 3, 3, "\u{1F600}");
  check(emoji.article.textContent === "abc\u{1F600}def", "emoji text");
  check(emoji.sent[0].position === 3, "emoji position 3");
  check(emoji.sent[0].content === "\u{1F600}", "emoji content");
  check(emoji.sent[0].length === 2, "emoji length is 2 UTF-16 units");

  console.log("issue #3724 independent paste-caret VM: " + passed + " checks passed, 0 failed");
}

try {
  main();
} catch (err) {
  console.error("FAIL after " + passed + " checks: " + err.message);
  console.error(err.stack);
  process.exitCode = 1;
}
