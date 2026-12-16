#!/usr/bin/env node
"use strict";

/*
 * #3724 — Docs collaboration: pasted text emitted the following characters at
 * the post-edit caret instead of the pasted text at the pre-edit selection.
 *
 * Reproduced against the baseline handler: pasting "XY" after "abc" in
 * "abcdef" emitted position 5, content "de", length 2, removeLength 0 — the
 * following characters at the post-edit caret instead of the pasted text.
 *
 * Runs the shipped docs/modules/01_state.js and docs/modules/03_editor.js in a
 * Node vm over botui/tests/lib/mini_dom.js. For each case it:
 *   - dispatches beforeinput with the real pre-edit selection,
 *   - performs the browser mutation (text + caret move) itself,
 *   - dispatches input,
 *   - asserts the recorded sendEdit payload applied to the OLD text (the same
 *     splice applyDeltaEdit performs) equals the NEW text.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3724_docs_paste_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

/* A Range-shaped view over the article's plain text. The shipped editor only
 * needs cloneRange/selectNodeContents/setEnd/toString to turn a DOM selection
 * into UTF-16 character offsets (docs/modules/01_state.js:11–49). */
function makeRange(article, state) {
  return {
    startContainer: article,
    startOffset: state.start,
    endContainer: article,
    endOffset: state.end,
    _start: 0,
    _end: article.textContent.length,
    cloneRange() { return makeRange(article, state); },
    selectNodeContents() {
      this._start = 0;
      this._end = article.textContent.length;
    },
    setEnd(node, offset) { this._end = offset; },
    toString() { return article.textContent.substring(this._start, this._end); }
  };
}

function bootEditor() {
  const document = createDocument();
  const host = document.createElement("div");
  host.id = "docs-content";
  document.body.appendChild(host);

  const article = document.createElement("article");
  article.className = "docs-doc-view";
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3724";
  article.textContent = "abcdef";
  host.appendChild(article);

  document.createRange = () => makeRange(article, { start: 0, end: 0 });
  const selectionState = { start: 0, end: 0 };
  const selection = {
    rangeCount: 1,
    getRangeAt() { return makeRange(article, selectionState); }
  };
  const sent = [];
  const typingStarts = [];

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
    setTimeout(fn) { fn(); return 0; },
    clearTimeout() {},
    bindDocsClose() {},
    scheduleSave() {},
    flushDocSave() {},
    getSelection() { return selection; }
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;
  sandbox.GBCollab = {
    isConnected() { return true; },
    debouncedTypingStart(position) { typingStarts.push(position); },
    sendEdit(payload) { sent.push(payload); },
    sendTypingStop() {},
    sendSelection() {},
    sendCursor() {}
  };

  vm.createContext(sandbox);
  vm.runInContext(readSuite("docs/modules/01_state.js"), sandbox, { filename: "01_state.js" });
  vm.runInContext(readSuite("docs/modules/03_editor.js"), sandbox, { filename: "03_editor.js" });
  sandbox.attachEditorHandlers(host);

  return { article, selectionState, sent, typingStarts };
}

function applyPayload(text, payload) {
  return text.slice(0, payload.position) + payload.content +
    text.slice(payload.position + payload.removeLength);
}

const CASES = [
  {
    name: "paste when beforeinput is unavailable",
    old: "abcdef",
    selection: { start: 3, end: 3 },
    omitBeforeInput: true,
    newText: "abcXYdef",
    caret: 5,
    expected: { position: 3, content: "XY", removeLength: 0 }
  },
  {
    name: "IME replaces its target even when the selection is collapsed",
    old: "abcdef",
    selection: { start: 4, end: 4 },
    target: { start: 2, end: 4 },
    inputType: "insertCompositionText",
    data: "日本",
    newText: "ab日本ef",
    caret: 4,
    expected: { position: 2, content: "日本", removeLength: 2 }
  },
  {
    name: "#3724 exact case: paste XY after abc",
    old: "abcdef",
    selection: { start: 3, end: 3 },
    inputType: "insertFromPaste",
    data: "XY",
    newText: "abcXYdef",
    caret: 5,
    expected: { position: 3, content: "XY", removeLength: 0 }
  },
  {
    name: "paste at the start",
    old: "abcdef",
    selection: { start: 0, end: 0 },
    inputType: "insertFromPaste",
    data: "XY",
    newText: "XYabcdef",
    caret: 2,
    expected: { position: 0, content: "XY", removeLength: 0 }
  },
  {
    name: "paste at the end",
    old: "abcdef",
    selection: { start: 6, end: 6 },
    inputType: "insertFromPaste",
    data: "XY",
    newText: "abcdefXY",
    caret: 8,
    expected: { position: 6, content: "XY", removeLength: 0 }
  },
  {
    name: "paste across a paragraph boundary",
    old: "one\n\ntwo",
    selection: { start: 5, end: 5 },
    inputType: "insertFromPaste",
    data: "X\n",
    newText: "one\n\nX\ntwo",
    caret: 7,
    expected: { position: 5, content: "X\n", removeLength: 0 }
  },
  {
    name: "replace a selected range with the same-length text",
    old: "abcdef",
    selection: { start: 2, end: 4 },
    inputType: "insertFromPaste",
    data: "XY",
    newText: "abXYef",
    caret: 4,
    expected: { position: 2, content: "XY", removeLength: 2 }
  },
  {
    name: "replace a selected range with longer text",
    old: "abcdef",
    selection: { start: 2, end: 4 },
    inputType: "insertFromPaste",
    data: "XYZ",
    newText: "abXYZef",
    caret: 5,
    expected: { position: 2, content: "XYZ", removeLength: 2 }
  },
  {
    name: "replace a selected range at the end with shorter text",
    old: "abcdef",
    selection: { start: 4, end: 6 },
    inputType: "insertFromPaste",
    data: "X",
    newText: "abcdX",
    caret: 5,
    expected: { position: 4, content: "X", removeLength: 2 }
  },
  {
    name: "delete a selected range forward",
    old: "abcdef",
    selection: { start: 2, end: 4 },
    inputType: "deleteContentForward",
    data: null,
    newText: "abef",
    caret: 2,
    expected: { position: 2, content: "", removeLength: 2 }
  },
  {
    name: "cut a selected range",
    old: "abcdef",
    selection: { start: 1, end: 4 },
    inputType: "deleteByCut",
    data: null,
    newText: "aef",
    caret: 1,
    expected: { position: 1, content: "", removeLength: 3 }
  },
  {
    name: "collapsed Backspace keeps the length-delta branch",
    old: "abcdef",
    selection: { start: 3, end: 3 },
    inputType: "deleteContentBackward",
    data: null,
    newText: "abdef",
    caret: 2,
    expected: { position: 2, content: "", removeLength: 1 }
  },
  {
    name: "collapsed Delete keeps the length-delta branch",
    old: "abcdef",
    selection: { start: 3, end: 3 },
    inputType: "deleteContentForward",
    data: null,
    newText: "abcef",
    caret: 3,
    expected: { position: 3, content: "", removeLength: 1 }
  },
  {
    name: "normal typing",
    old: "abcdef",
    selection: { start: 3, end: 3 },
    inputType: "insertText",
    data: "x",
    newText: "abcxdef",
    caret: 4,
    expected: { position: 3, content: "x", removeLength: 0 }
  },
  {
    name: "emoji paste (UTF-16 surrogate pair)",
    old: "abcdef",
    selection: { start: 3, end: 3 },
    inputType: "insertFromPaste",
    data: "\u{1F600}",
    newText: "abc\u{1F600}def",
    caret: 5,
    expected: { position: 3, content: "\u{1F600}", removeLength: 0 }
  },
  {
    name: "emoji selected and replaced by one code unit",
    old: "ab\u{1F600}cd",
    selection: { start: 2, end: 4 },
    inputType: "insertFromPaste",
    data: "X",
    newText: "abXcd",
    caret: 3,
    expected: { position: 2, content: "X", removeLength: 2 }
  },
  {
    name: "combining character insertion",
    old: "abc",
    selection: { start: 3, end: 3 },
    inputType: "insertText",
    data: "\u0301",
    newText: "abc\u0301",
    caret: 4,
    expected: { position: 3, content: "\u0301", removeLength: 0 }
  }
];

function runCase(editor, testCase) {
  const { article, selectionState, sent, typingStarts } = editor;
  article.textContent = testCase.old;
  selectionState.start = testCase.selection.start;
  selectionState.end = testCase.selection.end;
  sent.length = 0;
  typingStarts.length = 0;

  if (!testCase.omitBeforeInput) {
    article.dispatchEvent({
      type: "beforeinput",
      inputType: testCase.inputType,
      data: testCase.data,
      getTargetRanges() {
        return testCase.target ? [{
          startContainer: article, startOffset: testCase.target.start,
          endContainer: article, endOffset: testCase.target.end
        }] : [];
      }
    });
  }

  /* The browser mutation: text changes and the caret lands where the browser
   * puts it AFTER the edit (the old bug read this post-edit caret). */
  article.textContent = testCase.newText;
  selectionState.start = testCase.caret;
  selectionState.end = testCase.caret;

  article.dispatchEvent({ type: "input" });

  check(sent.length === 1, testCase.name + ": exactly one sendEdit payload");
  const payload = sent[0];
  check(payload.position === testCase.expected.position,
    testCase.name + ": position " + payload.position + " != " + testCase.expected.position);
  check(payload.content === testCase.expected.content,
    testCase.name + ": content <" + payload.content + "> != <" + testCase.expected.content + ">");
  check(payload.removeLength === testCase.expected.removeLength,
    testCase.name + ": removeLength " + payload.removeLength + " != " + testCase.expected.removeLength);
  check(payload.length === testCase.expected.content.length,
    testCase.name + ": length " + payload.length + " != " + testCase.expected.content.length);
  check(applyPayload(testCase.old, payload) === testCase.newText,
    testCase.name + ": payload applied to old text must equal the new text");
  check(typingStarts[0] === payload.position,
    testCase.name + ": typing start must match the edit position");
}

function main() {
  const editor = bootEditor();
  CASES.forEach((testCase) => runCase(editor, testCase));
  console.log("issue #3724 docs paste regression: " + passed + " checks passed, 0 failed (" +
    CASES.length + " cases)");
}

main();
