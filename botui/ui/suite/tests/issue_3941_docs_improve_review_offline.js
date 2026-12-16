#!/usr/bin/env node
"use strict";

/*
 * #3941 — a suggested Chat prompt carries the Docs selection into a
 * reviewable replacement. This offline regression runs the shipped
 * docs/modules/93b_improve_review.js and js/entity-chat.js over the shared
 * mini DOM. It proves:
 *   1. the title-bar Chat path captures the document, revision, operation and
 *      exact range of the second "batatas", never the first match;
 *   2. choosing a suggested prompt keeps that anchor with the Chat draft;
 *   3. only a complete answer exposes "Review change", and opening it shows
 *      original and proposed side by side without touching the document;
 *   4. Replace selection changes exactly the captured range once, saves once
 *      and refuses a replay;
 *   5. Insert below adds a paragraph, while stale, deleted, moved and
 *      read-only targets keep the suggestion and change nothing;
 *   6. a discussion prompt, an empty answer or a partial stream offers no
 *      replacement; Copy keeps the proposal out of the document;
 *   7. the 390px sheet and every catalog key are present.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3941_docs_improve_review_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

if (!MiniNode.prototype.append) {
  MiniNode.prototype.append = function () {
    for (let i = 0; i < arguments.length; i += 1) this.appendChild(arguments[i]);
  };
}
const rows = Object.getOwnPropertyDescriptor(MiniNode.prototype, "rows");
Object.defineProperty(MiniNode.prototype, "rows", {
  configurable: true,
  get() { return this._rows === undefined ? rows.get.call(this) : this._rows; },
  set(value) { this._rows = value; },
});

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "docs-improve-review-hint", "docs-improve-review-title",
  "docs-improve-review-original", "docs-improve-review-proposed",
  "docs-improve-review-replace", "docs-improve-review-insert-below",
  "docs-improve-review-copy", "docs-improve-review-discard",
  "docs-improve-review-stale", "docs-improve-review-readonly",
  "docs-improve-review-used", "docs-improve-review-copied",
  "docs-improve-review-missing", "docs-improve-review-failed",
  "docs-improve-review-copy-failed",
];
const html = "<p>Receita de batatas.</p><p>Colha batatas maduras.</p>";
const proposal = "tub\u00e9rculos assados";

let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    const result = fn();
    if (result && typeof result.then === "function") {
      return result.then(
        () => { passed += 1; console.log("[PASS] " + name); },
        (error) => { failed += 1; console.log("[FAIL] " + name + " :: " + error.message); }
      );
    }
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " :: " + error.message);
  }
}

function check(condition, label) {
  if (!condition) throw new Error(label);
}

function equal(actual, expected, label) {
  if (actual !== expected) {
    throw new Error(label + " (actual=" + JSON.stringify(actual) + ", expected=" + JSON.stringify(expected) + ")");
  }
}

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function readSuite(rel) { return fs.readFileSync(path.join(SUITE, rel), "utf8"); }
function flush() {
  return new Promise((resolve) => setImmediate(resolve))
    .then(() => new Promise((resolve) => setImmediate(resolve)))
    .then(() => new Promise((resolve) => setImmediate(resolve)));
}

class FakeEvent {
  constructor(type, init) { this.type = type; this.bubbles = !!(init && init.bubbles); }
}
class FakeCustomEvent {
  constructor(type, init) { this.type = type; this.detail = init && init.detail; }
}

function scenario(options) {
  const opts = options || {};
  const document = createDocument();
  const shell = document.createElement("div");
  shell.id = "docs-shell";
  document.body.appendChild(shell);
  const content = document.createElement("div");
  content.id = "docs-content";
  shell.appendChild(content);
  let active = document.createElement("article");
  active.className = "docs-doc-view";
  active.setAttribute("contenteditable", "true");
  active.dataset.docId = opts.docId || "d1";
  active.dataset.revision = opts.revision || "7";
  active.innerHTML = html;
  content.appendChild(active);

  const chatBody = document.createElement("div");
  chatBody.id = "window-body-chat";
  const input = document.createElement("textarea");
  input.id = "messageInput";
  input.setSelectionRange = function () {};
  chatBody.appendChild(input);
  document.body.appendChild(chatBody);

  let readOnly = false;
  let selected = null;
  let selection = { rangeCount: 0 };
  const saveCalls = [];
  const copies = [];
  const undoCalls = [];
  const listeners = Object.create(null);
  const sandbox = {
    console, document, Event: FakeEvent, CustomEvent: FakeCustomEvent,
    setTimeout() { return 0; }, clearTimeout() {},
    gbT(key, fallback) { return fallback || key; },
    APPS_REGISTRY: [{ id: "chat", title: "Chat" }, { id: "docs", title: "Docs" }],
    ChatState: { selectedMentions: [], currentSessionId: "s1", currentBotName: "Bot" },
    WindowManager: {
      openWindows: [{ id: "chat" }],
      focus() {}, toggleMinimize() {}, openDeepLink() {},
    },
    navigator: { clipboard: { writeText(text) { copies.push(text); return Promise.resolve(); } } },
    getActiveArticle() { return active; },
    docsIsReadOnly() { return readOnly; },
    docsNoteTextLength() {},
    scheduleSave(id, markup) { saveCalls.push({ id, markup }); },
    getSelection() { return selection; },
    getSelectionCharacterOffsets() { return selected ? { start: selected.start, end: selected.end } : { start: 0, end: 0 }; },
    addEventListener(type, listener) { (listeners[type] || (listeners[type] = [])).push(listener); },
    dispatchEvent(event) {
      (listeners[event.type] || []).slice().forEach((listener) => listener(event));
      return true;
    },
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;
  document.documentElement.lang = "en";
  if (opts.undo) {
    document.createRange = function () { return { setStart() {}, setEnd() {} }; };
    document.execCommand = function (command, ui, value) {
      undoCalls.push({ command, text: value });
      if (command !== "insertText") return false;
      const text = String(active.textContent || "");
      active.textContent = text.slice(0, selected.start) + value + text.slice(selected.end);
      return true;
    };
  }

  function selectSecond() {
    const text = String(active.textContent || "");
    const start = text.lastIndexOf("batatas");
    const paragraphs = active.querySelectorAll("p");
    const node = paragraphs[1].firstChild;
    const local = String(node.nodeValue).indexOf("batatas");
    selected = { start, end: start + "batatas".length };
    const range = {
      commonAncestorContainer: paragraphs[1],
      startContainer: node, endContainer: node,
      startOffset: local, endOffset: local + "batatas".length,
      collapsed: false,
      toString() { return "batatas"; },
    };
    selection = { rangeCount: 1, getRangeAt() { return range; }, removeAllRanges() {}, addRange() {} };
    return range;
  }

  vm.createContext(sandbox);
  vm.runInContext(readSuite("js/entity-chat.js"), sandbox, { filename: "entity-chat.js" });
  vm.runInContext(readSuite("docs/modules/93b_improve_review.js"), sandbox, { filename: "93b_improve_review.js" });

  return {
    document, sandbox, content, input, saveCalls, copies, undoCalls,
    get article() { return active; },
    get review() { return sandbox.GBDocsImproveReview; },
    get entity() { return sandbox.GBEntityChat; },
    selectSecond,
    setReadOnly(value) { readOnly = !!value; },
    remove() { active.parentNode && active.parentNode.removeChild(active); active = null; },
    moveTo(docId) {
      const other = document.createElement("article");
      other.setAttribute("contenteditable", "true");
      other.dataset.docId = docId;
      other.dataset.revision = "1";
      other.innerHTML = "<p>Outro documento</p>";
      document.body.appendChild(other);
      active = other;
      return other;
    },
    propose(text) {
      sandbox.dispatchEvent(new FakeCustomEvent("gb-chat-bot-complete", { detail: { content: text } }));
    },
    panel() { return document.getElementById("docs-improve-review"); },
    hint() { return document.getElementById("docs-improve-review-hint"); },
  };
}

async function chatFlow(run, phrase) {
  run.selectSecond();
  check(Boolean(run.entity), "entity-chat is shipped");
  const handle = run.entity.activate("docs");
  check(Boolean(handle), "the Docs title-bar Chat menu opens");
  await flush();
  const anchor = run.review.state.anchor;
  check(anchor && /^docs-improve-\d+$/.test(anchor.id), "the selection is captured at activation");
  equal(anchor.text, "batatas", "the captured text is the second occurrence");
  const buttons = run.document.querySelectorAll(".gb-contextual-suggestion");
  check(buttons.length >= 1, "contextual suggestions rendered");
  const button = buttons.find((item) => phrase.test(item.textContent)) || buttons[0];
  button.click();
  const question = run.document.querySelector(".gb-entity-question");
  equal(question.dataset.docsImproveAnchor, anchor.id, "the suggestion carries the captured anchor");
  run.document.querySelector(".gb-entity-ask").click();
  await flush();
  equal(run.input.dataset.docsImproveAnchor, anchor.id, "the Chat draft keeps the anchor");
  return anchor;
}

(async function main() {
  /* ---- static contract ------------------------------------------------- */
  await test("the Docs shell loads the review module and keeps 01a", () => {
    const shell = read("botui/ui/suite/docs/docs.html");
    check(shell.includes("/suite/docs/modules/93b_improve_review.js"), "the review module is loaded");
    check(shell.includes("/suite/docs/modules/01a_authoring_css.js"), "the 01a authoring script is kept");
    check(shell.indexOf("93_style_nav.js") < shell.indexOf("93b_improve_review.js"), "review loads after the toolbar bridge");
    check(read("botui/ui/suite/docs/modules/93_style_nav.js").includes("docsImproveAnchor"),
      "the direct Improve command carries the same anchor");
  });

  await test("every copy key exists in all ten catalogs", () => {
    for (const locale of LOCALES) {
      const catalog = read("botlib/locales/" + locale + "/docs-nav.ftl");
      for (const key of KEYS) check(catalog.includes(key + " = "), locale + " is missing " + key);
    }
  });

  await test("the 390px sheet is reversible with pinned actions", () => {
    const css = read("botui/ui/suite/docs/docs-style-nav.css");
    check(/@media \(max-width: 560px\)/.test(css), "a narrow-width sheet exists");
    check(/docs-improve-review-tabs \{ display: flex/.test(css), "the narrow sheet exposes its tabs");
    check(/docs-improve-review-actions \{ position: sticky; bottom: 0/.test(css), "actions stay pinned");
  });

  /* ---- capture and Chat handoff ---------------------------------------- */
  await test("a suggested Chat prompt carries the second occurrence, not the first", async () => {
    const run = scenario();
    const anchor = await chatFlow(run, /Expand/i);
    check(run.article.textContent.indexOf("batatas") < anchor.start, "the first match is untouched");
    equal(anchor.start, run.article.textContent.lastIndexOf("batatas"), "offsets point at the second match");
    equal(run.article.querySelectorAll("p")[1].className, "docs-improve-target", "the captured block stays highlighted");
    equal(run.hint(), null, "no review hint exists before a complete answer");
  });

  await test("an incomplete or discussion answer offers no replacement", async () => {
    const run = scenario();
    await chatFlow(run, /Expand/i);
    run.propose("");
    equal(run.hint(), null, "an empty answer is ignored");
    run.review.offer("partial", { complete: false, anchorId: run.review.state.anchor.id });
    equal(run.hint(), null, "a partial stream is ignored");
    const discuss = scenario();
    discuss.selectSecond();
    const id = discuss.review.chooseSuggestion("Explain this selected passage");
    check(id, "a discussion prompt still captures the selection");
    equal(discuss.review.state.awaiting, false, "a discussion answer is never a replacement");
    discuss.propose(proposal);
    equal(discuss.hint(), null, "a discussion answer shows no review hint");
  });

  /* ---- review sheet and exact apply ------------------------------------ */
  await test("Review change shows original and proposed side by side without a write", async () => {
    const run = scenario();
    await chatFlow(run, /Expand/i);
    run.propose(proposal);
    const hint = run.hint();
    check(Boolean(hint), "a complete answer exposes Review change");
    equal(hint.textContent, "Review change", "the hint is localized");
    hint.click();
    const panel = run.panel();
    check(Boolean(panel), "the hint opens the review sheet");
    equal(panel.querySelector('[data-improve-text="original"]').textContent, "batatas", "original text is shown");
    equal(panel.querySelector('[data-improve-text="proposed"]').textContent, proposal, "proposed text is shown");
    equal(panel.querySelector('[data-action="replace"]').textContent, "Replace selection", "replace action is present");
    equal(panel.querySelector('[data-action="insert"]').textContent, "Insert below", "insert action is present");
    equal(panel.querySelector('[data-action="copy"]').textContent, "Copy", "copy action is present");
    equal(panel.querySelector('.docs-improve-review-actions [data-action="discard"]').textContent, "Discard", "discard action is present");
    panel.querySelector('[data-action="view-proposed"]').click();
    equal(panel.getAttribute("data-view"), "proposed", "the narrow sheet reverses to the proposal");
    panel.querySelector('[data-action="view-original"]').click();
    equal(panel.getAttribute("data-view"), "original", "the narrow sheet reverses back to the original");
    equal(run.saveCalls.length, 0, "opening the sheet does not save");
    check(run.article.textContent.includes("batatas maduras"), "opening the sheet does not mutate");
  });

  await test("Replace selection changes exactly the captured range once", async () => {
    const run = scenario();
    await chatFlow(run, /Expand/i);
    run.propose(proposal);
    run.hint().click();
    run.panel().querySelector('[data-action="replace"]').click();
    equal(run.article.textContent, "Receita de batatas.Colha " + proposal + " maduras.", "only the second match is replaced");
    equal(run.saveCalls.length, 1, "an accepted change saves once");
    equal(run.saveCalls[0].id, "d1", "the captured document is saved");
    check(run.saveCalls[0].markup.includes(proposal), "the saved markup contains the replacement");
    equal(run.panel(), null, "the sheet closes after apply");
    equal(run.hint(), null, "the hint closes after apply");
    const again = run.review.apply();
    equal(again.ok, false, "a replayed apply is refused");
    equal(again.reason, "used", "the replay is reported as used");
    equal(run.saveCalls.length, 1, "the replay does not save again");
  });

  await test("one native insertText command performs the accepted replacement", async () => {
    const run = scenario({ undo: true });
    await chatFlow(run, /Expand/i);
    run.propose(proposal);
    run.hint().click();
    run.panel().querySelector('[data-action="replace"]').click();
    equal(run.undoCalls.length, 1, "apply issues one undoable command");
    equal(run.undoCalls[0].command, "insertText", "the command is a text insertion");
    equal(run.undoCalls[0].text, proposal, "the command carries the proposal");
    equal(run.article.textContent, "Receita de batatas.Colha " + proposal + " maduras.", "the native path replaces only the range");
    equal(run.saveCalls.length, 1, "the native path saves once");
  });

  await test("Insert below adds a paragraph and keeps the original", async () => {
    const run = scenario();
    await chatFlow(run, /Expand/i);
    run.propose(proposal);
    run.hint().click();
    run.panel().querySelector('[data-action="insert"]').click();
    const paragraphs = run.article.querySelectorAll("p");
    equal(paragraphs.length, 3, "a new paragraph is added");
    equal(paragraphs[2].textContent, proposal, "the proposal is inserted below");
    check(run.article.textContent.includes("Colha batatas maduras."), "the selected text is kept");
    equal(run.saveCalls.length, 1, "insert saves once");
  });

  await test("Discard closes the sheet without changing the document", async () => {
    const run = scenario();
    await chatFlow(run, /Expand/i);
    run.propose(proposal);
    run.hint().click();
    run.panel().querySelector('.docs-improve-review-actions [data-action="discard"]').click();
    equal(run.panel(), null, "the sheet is dismissed");
    equal(run.hint(), null, "the hint is dismissed");
    equal(run.saveCalls.length, 0, "discard never saves");
    check(run.article.textContent.includes("Colha batatas maduras."), "discard never mutates");
  });

  await test("Copy keeps the proposal out of the document", async () => {
    const run = scenario();
    await chatFlow(run, /Expand/i);
    run.propose(proposal);
    run.hint().click();
    equal(run.review.copy(), true, "copy is available");
    await flush();
    equal(run.copies[0], proposal, "the proposal is copied");
    check(run.article.textContent.includes("Colha batatas maduras."), "copy never mutates");
    equal(run.saveCalls.length, 0, "copy never saves");
    equal(run.panel().querySelector(".docs-improve-review-status").textContent, "Copied.", "copy reports success");
  });

  /* ---- stale, deleted, moved and read-only targets --------------------- */
  async function refused(mutate) {
    const run = scenario();
    await chatFlow(run, /Expand/i);
    const original = run.article;
    run.propose(proposal);
    run.hint().click();
    mutate(run);
    run.panel().querySelector('[data-action="replace"]').click();
    equal(run.saveCalls.length, 0, "a refused target never saves");
    check(original.textContent.includes("batatas"), "the document is unchanged");
    check(Boolean(run.panel()), "the suggestion stays open");
    check(run.panel().querySelector('[data-action="replace"]').disabled, "replace is disabled");
    return run;
  }

  await test("an edited selection refuses Apply and keeps the suggestion", async () => {
    const run = await refused((fixture) => {
      const node = fixture.article.querySelectorAll("p")[1].firstChild;
      node.nodeValue = String(node.nodeValue).replace("batatas", "bananas");
    });
    check(run.panel().querySelector(".docs-improve-review-status").textContent.includes("changed"), "the status explains the stale target");
  });

  await test("a deleted document refuses Apply", async () => {
    await refused((fixture) => fixture.remove());
  });

  await test("a different document refuses Apply", async () => {
    await refused((fixture) => fixture.moveTo("d2"));
  });

  await test("a read-only document refuses Apply", async () => {
    const run = await refused((fixture) => fixture.setReadOnly(true));
    check(run.panel().querySelector(".docs-improve-review-status").textContent.includes("read-only"), "the status explains read-only");
  });

  await test("a revision bump refuses Apply even when the text matches", async () => {
    await refused((fixture) => { fixture.article.dataset.revision = "8"; });
  });

  /* ---- report ---------------------------------------------------------- */
  console.log("\n#3941 offline: " + passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})();
