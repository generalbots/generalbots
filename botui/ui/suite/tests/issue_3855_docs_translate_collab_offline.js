#!/usr/bin/env node
"use strict";

/*
 * #3855 — a successful translation replaced the article HTML and then
 * dispatched a synthetic "input" with no beforeinput snapshot. The editor
 * fallback only knew the length delta, so peers received a partial insertion
 * (longer text) or nothing at all (equal length). Replay therefore differed
 * from the local article and the autosave.
 *
 * A plain-text replace is still lossy: it flattens block boundaries and inline
 * marks. The fix queues the exact whole-document replacement on the article and
 * lets the real input handler in docs/modules/03_editor.js consume it, emitting
 * one complete `format: "html"` event for the translated body. No second
 * synthetic delta may follow.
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

/* The replay contract used by a peer: docs/modules/05_collab.js applies a
 * `format: "html"` event by swapping the complete body in, and falls back to
 * docs/modules/01_state.js applyDeltaEdit for ordinary text deltas. */
function replayHtml(html, edit) {
  const doc = createDocument();
  const article = doc.createElement("article");
  article.innerHTML = html == null ? "" : html;
  if (edit && edit.format === "html") {
    article.innerHTML = String(edit.content || "");
    return article.innerHTML;
  }
  const text = article.textContent;
  const position = Math.max(0, edit.position | 0);
  const removeLength = Math.max(0, edit.removeLength || 0);
  article.textContent = text.slice(0, position) +
    String(edit.content || "") + text.slice(position + removeLength);
  return article.innerHTML;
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
  let caretOffset = 0;

  /* #3724 changed the no-beforeinput fallback to read the text *before* the
   * caret: a real insertion leaves the caret after the typed run. mini_dom has
   * no selection, so model that caret explicitly instead of reporting an empty
   * selection (which would look like an insertion at position 0). */
  function caretRange() {
    return {
      startContainer: article,
      startOffset: caretOffset,
      endContainer: article,
      endOffset: caretOffset,
      cloneRange() { return caretRange(); },
      selectNodeContents() { return this; },
      setEnd() { return this; },
      toString() { return (article.textContent || "").slice(0, caretOffset); }
    };
  }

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
    getSelection() { return { rangeCount: 1, getRangeAt() { return caretRange(); } }; },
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
    setCaret: (offset) => { caretOffset = Math.max(0, offset | 0); },
    translate: (lang) => sandbox.GBDocsTranslate(lang)
  };
}

function assertCompleteReplace(run, originalHtml, label) {
  equal(run.edits.length, 1, label + ": exactly one collaboration edit must be emitted");
  const edit = run.edits[0];
  equal(edit.position, 0, label + ": the translated range starts at position 0");
  equal(edit.removeLength, plainText(originalHtml).length, label + ": removeLength must cover the complete pre-image");
  equal(edit.format, "html", label + ": the event must be one complete formatted-body replacement");
  equal(edit.content, run.article.innerHTML, label + ": content must be the complete translated body");
  equal(edit.length, edit.content.length, label + ": length must be the complete content length");
  equal(replayHtml(originalHtml, edit), run.article.innerHTML, label + ": peer replay must match the local article");
  check(run.article.__docsPendingReplace == null, label + ": the pending replacement must be consumed");
}

test("equal-length translation emits one complete replace event", () => {
  const original = "<p>Preço 42</p>";
  const run = boot({ html: original, translated: "<p>Price 42</p>" });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    equal(run.article.textContent, "Price 42", "the local article must carry the translation");
    assertCompleteReplace(run, original, "equal length");
    const saved = run.calls[run.calls.length - 1].body.content;
    equal(saved, replayHtml(original, run.edits[0]), "the autosave, the local article and peer replay must carry the same body");
  });
});

test("longer translation emits one complete replace instead of a partial insertion", () => {
  const original = "<p>Preço 42</p>";
  const run = boot({ html: original, translated: "<p>Price is 42</p>" });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    equal(run.article.textContent, "Price is 42", "the local article must carry the longer translation");
    assertCompleteReplace(run, original, "longer");
  });
});

test("shorter translation emits one complete replace instead of a partial deletion", () => {
  const original = "<p>Preço do produto 42</p>";
  const run = boot({ html: original, translated: "<p>Preço 42</p>" });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    equal(run.article.textContent, "Preço 42", "the local article must carry the shorter translation");
    assertCompleteReplace(run, original, "shorter");
  });
});

test("accented, emoji, multi-paragraph and inline-mark translation replays exactly", () => {
  const html = "<h1>Preço</h1><p>Olá <strong>mundo</strong> 😀</p>";
  const translated = "<h1>Price</h1><p>Hello <strong>world</strong> 😀</p>";
  const run = boot({ html, translated });
  return run.translate("English").then((ok) => {
    equal(ok, true, "translation must succeed");
    assertCompleteReplace(run, html, "formatted");
    check(run.edits[0].content.indexOf("😀") !== -1, "emoji must survive in the emitted content");
    check(run.edits[0].content.indexOf("<strong>world</strong>") !== -1, "inline marks must survive the emitted body");
    equal(replayHtml(html, run.edits[0]), run.article.innerHTML, "the formatted replay must keep both blocks and the mark");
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
  const original = "<p>Preço 42</p>";
  const run = boot({ html: original, translated: "<p>Price is 42</p>", bindEditor: false });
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
    // A real insertion leaves the caret after the typed run; #3724 derives the
    // inserted text backward from that caret and the length delta.
    run.setCaret(run.article.textContent.length);
    run.article.dispatchEvent(new FakeEvent("input", { bubbles: true }));
    equal(run.edits.length, 2, "ordinary input must still emit its own edit");
    equal(run.edits[1].removeLength, 0, "ordinary input must not reuse the translation replacement");
    equal(run.edits[1].position, "Price 42".length, "the fallback must anchor the insertion after the translated body");
    equal(run.edits[1].content, " extra", "the fallback must carry the typed run");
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

