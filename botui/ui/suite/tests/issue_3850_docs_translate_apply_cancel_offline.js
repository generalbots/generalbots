#!/usr/bin/env node
"use strict";

/*
 * #3850 — cancelling an AI translation must cancel every later effect of that
 * request. The shipped docs translation module used to keep the article
 * reference across awaits and replace it unconditionally, so a response that
 * arrived after Cancel overwrote a newer edit and autosaved the stale text.
 *
 * This Node/VM regression runs the real docs/modules/17_translate.js over the
 * shared mini DOM with controllable HTTP. It proves:
 *   1. Cancel during generation discards the late result and keeps the edit;
 *   2. Cancel during the initial save prevents the translation request;
 *   3. a successful result is only a reviewable proposal, never a write;
 *   4. Apply writes once, snapshots once and restores the captured selection;
 *   5. an edit after the proposal makes Apply refuse and keeps the edit;
 *   6. a revision bump with identical HTML also makes Apply refuse;
 *   7. switching documents discards the result instead of touching the new one;
 *   8. a stale response cannot close or apply into a newer translation dialog;
 *   9. an unavailable result never renders an apply action.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3850_docs_translate_apply_cancel_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULE = "docs/modules/17_translate.js";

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

function flush() {
  return new Promise((resolve) => setImmediate(resolve))
    .then(() => new Promise((resolve) => setImmediate(resolve)))
    .then(() => new Promise((resolve) => setImmediate(resolve)));
}

class FakeEvent {
  constructor(type, init) {
    this.type = type;
    this.bubbles = !!(init && init.bubbles);
  }
}

function makeEnvironment(options) {
  options = options || {};
  const document = createDocument();
  const shell = document.createElement("div");
  document.body.appendChild(shell);
  const content = document.createElement("div");
  content.id = "docs-content";
  shell.appendChild(content);

  const article = document.createElement("article");
  article.className = "docs-doc-view";
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = options.docId || "d1";
  article.innerHTML = options.html == null ? "<p>Preço 42</p>" : options.html;
  content.appendChild(article);
  if (typeof options.revision === "number") article.__gbEditorRevision = options.revision;

  const status = document.createElement("span");
  status.id = "saveStatus";
  document.body.appendChild(status);
  const modalHost = document.createElement("div");
  modalHost.id = "docs-modal-container";
  document.body.appendChild(modalHost);

  const calls = [];
  const statusCalls = [];
  const snapshots = [];
  const inputEvents = [];
  const caretCalls = [];
  const deferredTranslations = [];
  const deferredSaves = [];
  let pageCountCalls = 0;
  let activeArticle = article;

  function respondSave(result) {
    return Promise.resolve({
      ok: true,
      status: 200,
      json: () => Promise.resolve(result || { success: true, id: activeArticle.dataset.docId })
    });
  }

  function fetch(url, init) {
    let body = null;
    try { body = JSON.parse(init.body); } catch (error) { body = null; }
    calls.push({ url, body, init });
    if (url === "/api/docs/autosave") {
      if (options.holdSaves) {
        return new Promise((resolve) => deferredSaves.push({ resolve, body }));
      }
      return respondSave();
    }
    if (url === "/api/docs/ai/translate") {
      return new Promise((resolve, reject) => deferredTranslations.push({ resolve, reject, body }));
    }
    return Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve({}) });
  }

  const sandbox = {
    console,
    document,
    Event: FakeEvent,
    fetch,
    docsSanitizeDocHtml(value) { return String(value == null ? "" : value); },
    docsEscapeHtml(value) {
      return String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
    },
    getActiveArticle() { return activeArticle; },
    getSelectionCharacterOffsets() { return { start: 0, end: options.selectionEnd || 0 }; },
    setCaretPosition(node, offset) { caretCalls.push({ node, offset }); },
    setSaveStatus(message, isError) { statusCalls.push({ message, isError: !!isError }); },
    updatePageCount() { pageCountCalls += 1; },
    gbLogError() {},
    GBCollabVersions: {
      snapshot(payload) { snapshots.push(payload); }
    }
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;

  const originalDispatch = article.dispatchEvent.bind(article);
  article.dispatchEvent = function (event) {
    if (event && event.type === "input") inputEvents.push(event);
    return originalDispatch(event);
  };

  vm.createContext(sandbox);
  vm.runInContext(readSuite(MODULE), sandbox, { filename: MODULE });

  function translateCalls() {
    return calls.filter((call) => call.url === "/api/docs/ai/translate");
  }

  function translatedSaves() {
    return calls.filter((call) => call.url === "/api/docs/autosave" &&
      call.body && String(call.body.content || "").indexOf("Price 42") >= 0);
  }

  function resolveTranslation(payload, index) {
    const item = deferredTranslations[index || 0];
    if (!item) throw new Error("no pending translation request");
    item.resolve({
      ok: true,
      status: 200,
      json: () => Promise.resolve(payload)
    });
    return flush();
  }

  function releaseSave(index) {
    const item = deferredSaves[index || 0];
    if (!item) throw new Error("no held save");
    item.resolve({ ok: true, status: 200, json: () => Promise.resolve({ success: true, id: item.body.id }) });
    return flush();
  }

  function switchArticle(html, docId) {
    if (activeArticle.parentNode) activeArticle.parentNode.removeChild(activeArticle);
    const next = document.createElement("article");
    next.setAttribute("contenteditable", "true");
    next.dataset.docId = docId || "d2";
    next.innerHTML = html == null ? "<p>Outro documento</p>" : html;
    content.appendChild(next);
    activeArticle = next;
    return next;
  }

  return {
    sandbox,
    document,
    article,
    modalHost,
    status,
    statusCalls,
    snapshots,
    inputEvents,
    caretCalls,
    calls,
    translateCalls,
    translatedSaves,
    pageCountCalls: () => pageCountCalls,
    resolveTranslation,
    releaseSave,
    switchArticle,
    get activeArticle() { return activeArticle; }
  };
}

function lastStatus(env) {
  return env.statusCalls.length ? env.statusCalls[env.statusCalls.length - 1].message : "";
}

test("cancel during generation discards the late result and keeps the newer edit", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>" });
  const running = env.sandbox.translateStart("English");
  await flush();
  equal(env.translateCalls().length, 1, "the translation request starts");

  env.sandbox.closeTranslateModal();
  env.article.innerHTML = "<p>Preço 99</p>";
  await env.resolveTranslation({ result: "success", content: "<p>Price 42</p>" });
  await running;

  equal(env.article.innerHTML, "<p>Preço 99</p>", "the corrected article must survive the late response");
  equal(env.translatedSaves().length, 0, "the stale translation must never be autosaved");
  equal(env.inputEvents.length, 0, "no synthetic input may follow Cancel");
  equal(env.snapshots.length, 0, "no collaboration snapshot may be taken");
  equal(lastStatus(env), "Translation cancelled. Your text was kept.", "cancel must be announced");
});

test("cancel during the initial save prevents the translation request entirely", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>", holdSaves: true });
  const running = env.sandbox.translateStart("English");
  await flush();
  equal(env.translateCalls().length, 0, "translation waits for the history seed");

  env.sandbox.translateCancel();
  env.article.innerHTML = "<p>Preço 99</p>";
  await env.releaseSave();
  await running;

  equal(env.translateCalls().length, 0, "a cancelled operation must not issue the translation request");
  equal(env.article.innerHTML, "<p>Preço 99</p>", "the edit made during the save must be kept");
  equal(env.translatedSaves().length, 0, "no translated content may be saved");
  equal(env.snapshots.length, 0, "no snapshot may be taken");
});

test("a successful result is a proposal until Apply, then applies once", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>", selectionEnd: 5 });
  const running = env.sandbox.translateStart("English");
  await flush();
  await env.resolveTranslation({ result: "success", content: "<p>Price 42</p>" });
  await running;

  equal(env.article.innerHTML, "<p>Preço 42</p>", "receiving a proposal must not replace the article");
  equal(env.translatedSaves().length, 0, "receiving a proposal must not autosave translated content");
  equal(env.snapshots.length, 0, "receiving a proposal must not snapshot");
  check(env.modalHost.innerHTML.indexOf("translate-review") >= 0, "the proposal review must be visible");
  check(env.modalHost.innerHTML.indexOf("translate-apply") >= 0, "the review must offer Apply");
  check(env.modalHost.innerHTML.indexOf("translate-discard") >= 0, "the review must offer Discard");
  equal(lastStatus(env), "Translation ready for review.", "the review must be announced politely");

  const applied = await env.sandbox.translateApply();
  equal(applied, true, "Apply must succeed");
  equal(env.article.innerHTML, "<p>Price 42</p>", "Apply must write the proposal");
  equal(env.translatedSaves().length, 1, "Apply must autosave the translated content exactly once");
  equal(env.snapshots.length, 1, "Apply must take one collaboration snapshot");
  equal(env.snapshots[0].content, "<p>Price 42</p>", "the snapshot must carry the applied content");
  equal(env.inputEvents.length, 1, "Apply must emit one input event");
  equal(env.caretCalls.length, 1, "Apply must restore the captured selection");
  equal(env.caretCalls[0].offset, 5, "the restored caret must keep the captured offset");
  equal(lastStatus(env), "Translated to English", "Apply must report success");
  equal(env.modalHost.innerHTML, "", "the dialog must close after applying");

  const writes = env.calls.length;
  const second = await env.sandbox.translateApply();
  equal(second, false, "a second Apply must be a no-op");
  equal(env.calls.length, writes, "a second Apply must not write again");
});

test("an edit made after the proposal makes Apply refuse and keeps the edit", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>" });
  const running = env.sandbox.translateStart("English");
  await flush();
  await env.resolveTranslation({ result: "success", content: "<p>Price 42</p>" });
  await running;

  env.article.innerHTML = "<p>Preço 99</p>";
  const applied = await env.sandbox.translateApply();

  equal(applied, false, "Apply must refuse a stale proposal");
  equal(env.article.innerHTML, "<p>Preço 99</p>", "the newer edit must survive");
  equal(env.translatedSaves().length, 0, "a refused Apply must not autosave");
  equal(env.snapshots.length, 0, "a refused Apply must not snapshot");
  equal(lastStatus(env), "The document changed. Generate a new translation.", "staleness must be explained");
});

test("a revision bump with identical HTML also makes Apply refuse", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>", revision: 7 });
  const running = env.sandbox.translateStart("English");
  await flush();
  await env.resolveTranslation({ result: "success", content: "<p>Price 42</p>" });
  await running;

  env.article.__gbEditorRevision = 8;
  const applied = await env.sandbox.translateApply();

  equal(applied, false, "Apply must honour the revision snapshot");
  equal(env.article.innerHTML, "<p>Preço 42</p>", "the article must not be replaced");
  equal(env.translatedSaves().length, 0, "a stale revision must not autosave");
});

test("switching documents discards the old result instead of touching the new one", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>" });
  const running = env.sandbox.translateStart("English");
  await flush();
  const next = env.switchArticle("<p>Outro documento</p>", "d2");
  await env.resolveTranslation({ result: "success", content: "<p>Price 42</p>" });
  await running;

  equal(next.innerHTML, "<p>Outro documento</p>", "the new document must stay untouched");
  equal(env.translatedSaves().length, 0, "a document swap must not autosave the old translation");
  equal(env.snapshots.length, 0, "a document swap must not snapshot");
  equal(lastStatus(env), "The document changed. Generate a new translation.", "the stale result must be explained");
});

test("a late response cannot close or apply into a newer translation dialog", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>" });
  const first = env.sandbox.translateStart("English");
  await flush();
  const second = env.sandbox.translateStart("Spanish");
  await flush();
  equal(env.translateCalls().length, 2, "the newer operation starts its own request");

  await env.resolveTranslation({ result: "success", content: "<p>Price 42</p>" }, 0);
  await first;
  check(env.modalHost.innerHTML.indexOf("translate-status") >= 0, "the newer dialog must stay open");
  equal(env.article.innerHTML, "<p>Preço 42</p>", "the stale result must not touch the article");

  await env.resolveTranslation({ result: "success", content: "<p>Precio 42</p>" }, 1);
  await second;
  check(env.modalHost.innerHTML.indexOf("translate-review") >= 0, "the newer review must render");
  await env.sandbox.translateApply();
  equal(env.article.innerHTML, "<p>Precio 42</p>", "only the newer proposal may be applied");
});

test("an unavailable result never renders an apply action", async () => {
  const env = makeEnvironment({ html: "<p>Preço 42</p>" });
  const running = env.sandbox.translateStart("English");
  await flush();
  await env.resolveTranslation({ result: "unavailable", error: "LLM 429", content: "<p>Price 42</p>" });
  await running;

  equal(env.article.innerHTML, "<p>Preço 42</p>", "an unavailable result must not replace the article");
  check(env.modalHost.innerHTML.indexOf("translate-review") < 0, "no review may be offered");
  check(env.modalHost.innerHTML.indexOf('id="translate-apply"') < 0, "no apply control may be offered");
  equal(env.translatedSaves().length, 0, "an unavailable result must not autosave");
  equal(env.snapshots.length, 0, "an unavailable result must not snapshot");
  equal(lastStatus(env), "Translation unavailable", "the failure must be explicit");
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
  console.log("issue #3850 docs translate apply/cancel: " + passed + " passed, " + failed + " failed");
  if (failed > 0) process.exit(1);
})();
