#!/usr/bin/env node
"use strict";

/*
 * #3855 — a successful translation replaced the article HTML and then
 * dispatched a synthetic "input" with no beforeinput snapshot. The editor
 * fallback only knew the length delta, so peers received a partial insertion
 * (longer text) or nothing at all (equal length). Replay therefore differed
 * from the local article and the autosave.
 *
 * The fix queues the exact whole-document replacement on the article and lets
 * the real input handler in docs/modules/03_editor.js consume it, emitting one
 * complete replace event for the translated range: position 0, the complete
 * plain-text result and the pre-image length. No second synthetic delta may
 * follow.
 *
 * Runs the shipped 01_state.js, 03_editor.js and 17_translate.js in a Node vm
 * over tests/lib/mini_dom.js, with a recorded collaboration adapter and
 * synthetic HTTP.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3855_docs_translate_collab_offline.js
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

function plainText(html) {
  return String(html == null ? "" : html).replace(/<[^>]+>/g, "");
}

/* The replay contract used by a peer: docs/modules/01_state.js applyDeltaEdit
 * removes [position, position + removeLength) on the plain text, then inserts
 * the event content there. */
function replay(text, edit) {
  const position = Math.max(0, edit.position | 0);
  const removeLength = Math.max(0, edit.removeLength || 0);
  return text.slice(0, position) + String(edit.content || "") + text.slice(position + removeLength);
}

class FakeEvent {
  constructor(type, init) {
    this.type = type;
    this.bubbles = !!(init && init.bubbles);
    this.defaultPrevented = false;
    this._stopped = false;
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
  article.innerHTML = options.html == null ? "<p>Preço 42</p>" : options.html;
  content.appendChild(article);

  const status = document.createElement("div");
  status.id = "saveStatus";
  document.body.appendChild(status);

  const modalHost = document.createElement("div");
  modalHost.id = "docs-modal-container";
  document.body.appendChild(modalHost);

  const edits = [];
  const typing = [];
  const calls = [];
  const statusCalls = [];
  let pageCountCalls = 0;

  const collab = {
    connected: options.connected !== false,
    isConnected() { return this.connected; },
    sendEdit(edit) { edits.push(edit); },
    debouncedTypingStart(position) { typing.push(position); },
    sendCursor() {},
    sendTypingStop() {},
    sendSelection() {}
  };

  const translateHtml = options.translated || "<p>Price 42</p>";

  const sandbox = {
    console,
    document,
    Event: FakeEvent,
    GBCollab: collab,
    getSelection() { return { rangeCount: 0 }; },
    fetch(url, init) {
      let body = null;
      try { body = JSON.parse(init.body); } catch (error) { body = null; }
      calls.push({ url, body });
      if (url === "/api/docs/autosave") {
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({}) });
      }
      if (url === "/api/docs/ai/translate") {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve({ result: "success", content: translateHtml })
        });
      }
      return Promise.resolve({ ok: false, status: 404 });
    },
    docsSanitizeDocHtml(value) { return value; },
    getActiveArticle() { return article; },
    bindDocsClose() {},
    scheduleSave() {},
    flushDocSave() {},
    updatePageCount() { pageCountCalls += 1; },
    setSaveStatus(message, isError) { statusCalls.push({ message, isError: !!isError }); },
    gbLogError() {}
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;

  vm.createContext(sandbox);
  ["docs/modules/01_state.js", "docs/modules/03_editor.js", "docs/modules/17_translate.js"].forEach((rel) => {
    vm.runInContext(readSuite(rel), sandbox, { filename: rel });
  });
  sandbox.attachEditorHandlers = sandbox.attachEditorHandlers || function () {};
  if (options.bindEditor !== false) sandbox.attachEditorHandlers(host);

  return {
    sandbox,
    document,
    article,
    edits,
    typing,
    calls,
    statusCalls,
    pageCountCalls: () => pageCountCalls,
    translate: (lang) => sandbox.GBDocsTranslate(lang)
  };
}

function assertCompleteReplace(run, originalText, label) {
  equal(run.edits.length, 1, label + ": exactly one collaboration edit must be emitted");
  const edit = run.edits[0];
  equal(edit.position, 0, label + ": the translated range starts at position 0");
  equal(edit.removeLength, originalText.length, label + ": removeLength must cover the complete pre-image");
  equal(edit.content, run.article.textContent, label + ": content must be the complete translated text");
  equal(edit.length, edit.content.length, label + ": length must be the complete content length");
  equal(replay(originalText, edit), run.article.textContent, label + ": peer replay must match the local article");
  check(run.article.__docsPendingReplace == null, label + ": the pending replacement must be consumed");
}

test("equal-length translation emits one complete replace event", () => {
  const original = plainText("<p>Preço 42</p>");
  const run = boot({ html: "<p>Preço 42</p>", translated: "<p>Price 42</p>" });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    equal(run.article.textContent, "Price 42", "the local article must carry the translation");
    assertCompleteReplace(run, original, "equal length");
    const saved = run.calls[run.calls.length - 1].body.content;
    equal(plainText(saved), replay(original, run.edits[0]), "the autosave, the local article and peer replay must carry the same text");
  });
});

test("longer translation emits one complete replace instead of a partial insertion", () => {
  const original = plainText("<p>Preço 42</p>");
  const run = boot({ html: "<p>Preço 42</p>", translated: "<p>Price is 42</p>" });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    equal(run.article.textContent, "Price is 42", "the local article must carry the longer translation");
    assertCompleteReplace(run, original, "longer");
  });
});

test("shorter translation emits one complete replace instead of a partial deletion", () => {
  const original = plainText("<p>Preço do produto 42</p>");
  const run = boot({ html: "<p>Preço do produto 42</p>", translated: "<p>Preço 42</p>" });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    equal(run.article.textContent, "Preço 42", "the local article must carry the shorter translation");
    assertCompleteReplace(run, original, "shorter");
  });
});

test("accented, emoji, multi-paragraph and inline-mark translation replays exactly", () => {
  const html = "<h1>Preço</h1><p>Olá <strong>mundo</strong> 😀</p>";
  const translated = "<h1>Price</h1><p>Hello <strong>world</strong> 😀</p>";
  const original = plainText(html);
  const run = boot({ html, translated });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    assertCompleteReplace(run, original, "formatted");
    check(run.edits[0].content.indexOf("😀") !== -1, "emoji must survive in the emitted content");
    check(run.edits[0].content.indexOf("Hello world") !== -1, "inline marks must flatten to the same plain text a peer replays");
  });
});

test("empty pre-image translates into one complete insertion at position 0", () => {
  const run = boot({ html: "", translated: "<p>Price 42</p>" });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    assertCompleteReplace(run, "", "empty pre-image");
    equal(run.edits[0].removeLength, 0, "an empty pre-image removes nothing");
  });
});

test("a translation host without the editor handler still emits the complete replace", () => {
  const original = plainText("<p>Preço 42</p>");
  const run = boot({ html: "<p>Preço 42</p>", translated: "<p>Price is 42</p>", bindEditor: false });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    assertCompleteReplace(run, original, "no editor handler");
  });
});

test("a disconnected collaborator receives no edit and leaves no pending replacement", () => {
  const run = boot({ html: "<p>Preço 42</p>", translated: "<p>Price 42</p>", connected: false });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must still succeed offline");
    equal(run.article.textContent, "Price 42", "the local article must carry the translation");
    equal(run.edits.length, 0, "no collaboration edit may be emitted while disconnected");
    check(run.article.__docsPendingReplace == null, "the pending replacement must be cleared even when disconnected");
    const last = run.statusCalls[run.statusCalls.length - 1];
    equal(last.message, "Translated to English", "the success status must still be shown");
  });
});

test("ordinary input after translation still uses the caret-length fallback", () => {
  const run = boot({ html: "<p>Preço 42</p>", translated: "<p>Price 42</p>" });
  return run.translate("English").then(() => {
    equal(run.edits.length, 1, "translation emits one edit");
    run.article.innerHTML = "<p>Price 42 extra</p>";
    run.article.dispatchEvent(new FakeEvent("input", { bubbles: true }));
    equal(run.edits.length, 2, "ordinary input must still emit its own edit");
    equal(run.edits[1].removeLength, 0, "ordinary input must not reuse the translation replacement");
  });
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
  console.log("issue #3855 docs translate collaboration emission: " + passed + " passed, " + failed + " failed");
  if (failed > 0) process.exit(1);
})();

