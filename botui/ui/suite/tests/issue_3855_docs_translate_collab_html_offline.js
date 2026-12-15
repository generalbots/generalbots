#!/usr/bin/env node
"use strict";

/*
 * #3855 — two editors, one multi-block translation.
 *
 * The first fix emitted the translated plain text as a replace delta. A peer
 * replayed it with docs/modules/01_state.js applyDeltaEdit, which rebuilds the
 * body as text nodes: block boundaries (h1/p/blockquote) and inline marks
 * (strong/em/…) disappear, so the peer body can never equal the autosave.
 *
 * This regression boots two independent mini-DOM editors over the shipped
 * modules:
 *   author: 01_state.js + 03_editor.js + 17_translate.js — translates a
 *           multi-block document and records the collaboration frames and the
 *           final autosave body;
 *   peer:   01_state.js + 03_editor.js + 05_collab.js — replays every recorded
 *           frame through the real receive path docsApplyCollabEdit().
 *
 * It proves one complete formatted-body replacement is emitted (position 0,
 * pre-image length, format "html"), no second synthetic delta follows, and the
 * replayed peer HTML equals the autosaved HTML block for block.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3855_docs_translate_collab_html_offline.js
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

/* Block-shaped view of a body: tag plus plain text, one entry per top-level
 * block. Used to prove a change was covered per block, not just at the tail. */
function blocks(html) {
  const doc = createDocument();
  const article = doc.createElement("article");
  article.innerHTML = html == null ? "" : html;
  return article.children
    .filter((child) => child.nodeType === 1)
    .map((child) => child.tagName.toLowerCase() + ":" + child.textContent);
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

function createEditorDocument(html, docId) {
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
  article.dataset.docId = docId || "d1";
  article.innerHTML = html == null ? "" : html;
  content.appendChild(article);

  const status = document.createElement("div");
  status.id = "saveStatus";
  document.body.appendChild(status);

  const modalHost = document.createElement("div");
  modalHost.id = "docs-modal-container";
  document.body.appendChild(modalHost);

  return { document, host, article, status, modalHost };
}

function baseSandbox(document) {
  const sandbox = {
    console,
    document,
    Event: FakeEvent,
    getSelection() { return { rangeCount: 0 }; },
    gbLogError() {}
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;
  return sandbox;
}

function bootAuthor(html, translated) {
  const dom = createEditorDocument(html, "d1");
  const sandbox = baseSandbox(dom.document);
  const edits = [];
  const typing = [];
  const calls = [];

  sandbox.GBCollab = {
    isConnected() { return true; },
    sendEdit(edit) { edits.push(edit); },
    debouncedTypingStart(position) { typing.push(position); },
    sendCursor() {},
    sendTypingStop() {},
    sendSelection() {}
  };
  sandbox.fetch = function (url, init) {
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
        json: () => Promise.resolve({ result: "success", content: translated })
      });
    }
    return Promise.resolve({ ok: false, status: 404 });
  };
  sandbox.docsSanitizeDocHtml = function (value) { return value; };
  sandbox.getActiveArticle = function () { return dom.article; };
  sandbox.bindDocsClose = function () {};
  sandbox.scheduleSave = function () {};
  sandbox.flushDocSave = function () {};
  sandbox.updatePageCount = function () {};
  sandbox.setSaveStatus = function () {};

  vm.createContext(sandbox);
  ["docs/modules/01_state.js", "docs/modules/03_editor.js", "docs/modules/17_translate.js"]
    .forEach((rel) => vm.runInContext(readSuite(rel), sandbox, { filename: rel }));
  sandbox.attachEditorHandlers(dom.host);

  return {
    article: dom.article,
    edits,
    typing,
    calls,
    savedBody() {
      for (let i = calls.length - 1; i >= 0; i -= 1) {
        if (calls[i].url === "/api/docs/autosave") return calls[i].body.content;
      }
      return null;
    },
    translate: (lang) => sandbox.GBDocsTranslate(lang)
  };
}

function bootPeer(html) {
  const dom = createEditorDocument(html, "d1");
  const sandbox = baseSandbox(dom.document);
  sandbox.docsSanitizeHtml = function (value) { return value; };

  vm.createContext(sandbox);
  ["docs/modules/01_state.js", "docs/modules/03_editor.js", "docs/modules/05_collab.js"]
    .forEach((rel) => vm.runInContext(readSuite(rel), sandbox, { filename: rel }));

  return {
    article: dom.article,
    apply(msg) { return sandbox.docsApplyCollabEdit(dom.article, msg); }
  };
}

function assertOneCompleteBodyReplace(author, originalHtml, label) {
  equal(author.edits.length, 1, label + ": no second synthetic delta may follow the translation");
  const edit = author.edits[0];
  equal(edit.position, 0, label + ": the replacement starts at position 0");
  equal(edit.removeLength, plainText(originalHtml).length, label + ": removeLength must cover the complete pre-image");
  equal(edit.format, "html", label + ": the frame must be a formatted-body replacement");
  equal(edit.content, author.article.innerHTML, label + ": content must be the complete translated body");
  equal(edit.length, edit.content.length, label + ": length must be the complete content length");
  check(author.article.__docsPendingReplace == null, label + ": the pending replacement must be consumed");
}

function assertPeerEqualsAutosave(author, peer, label) {
  const saved = author.savedBody();
  check(saved != null, label + ": the translation must autosave");
  equal(peer.article.innerHTML, saved, label + ": the peer replay must equal the autosaved body");
  equal(author.article.innerHTML, saved, label + ": the author body must equal the autosaved body");
  equal(blocks(peer.article.innerHTML).join(" | "), blocks(saved).join(" | "),
    label + ": every replayed block must match the saved block");
  return saved;
}

test("multi-block translation: peer replay equals the autosaved HTML", () => {
  const original = "<h1>Preço</h1><p>Olá <strong>mundo</strong> 😀</p>" +
    "<p>Prazo 42</p><blockquote>Nota do revisor</blockquote>";
  const translated = "<h1>Price</h1><p>Hello <strong>world</strong> 😀</p>" +
    "<p>Deadline 42</p><blockquote>Reviewer note</blockquote>";
  const author = bootAuthor(original, translated);
  const peer = bootPeer(original);

  return author.translate("English").then((ok) => {
    equal(ok, true, "the translation must succeed");
    assertOneCompleteBodyReplace(author, original, "multi-block");
    author.edits.forEach((edit) => peer.apply(edit));
    const saved = assertPeerEqualsAutosave(author, peer, "multi-block");

    check(saved.indexOf("<strong>world</strong>") !== -1, "the inline mark must survive the replay");
    check(saved.indexOf("😀") !== -1, "the emoji must survive the replay");
    equal(blocks(saved).length, 4, "all four translated blocks must be present");
    check(saved.indexOf("Deadline 42") !== -1, "the third block must carry its translation");
    check(saved.indexOf("Reviewer note") !== -1, "the fourth block must carry its translation");
  });
});

test("mixed changed and unchanged blocks keep every block exact", () => {
  const original = "<h2>Preço</h2><p>42</p><p>Prazo</p>";
  const translated = "<h2>Price</h2><p>42</p><p>Deadline</p>";
  const author = bootAuthor(original, translated);
  const peer = bootPeer(original);

  return author.translate("English").then((ok) => {
    equal(ok, true, "the translation must succeed");
    assertOneCompleteBodyReplace(author, original, "mixed blocks");
    author.edits.forEach((edit) => peer.apply(edit));
    const saved = assertPeerEqualsAutosave(author, peer, "mixed blocks");
    equal(blocks(saved).join(" | "), "h2:Price | p:42 | p:Deadline",
      "the unchanged middle block must stay untouched and both changed blocks must update");
  });
});

test("a translation that merges blocks replays exactly", () => {
  const original = "<p>Um</p><p>Dois</p>";
  const translated = "<p>One and two</p>";
  const author = bootAuthor(original, translated);
  const peer = bootPeer(original);

  return author.translate("English").then((ok) => {
    equal(ok, true, "the translation must succeed");
    assertOneCompleteBodyReplace(author, original, "merged blocks");
    author.edits.forEach((edit) => peer.apply(edit));
    const saved = assertPeerEqualsAutosave(author, peer, "merged blocks");
    equal(blocks(saved).join(" | "), "p:One and two",
      "the replayed body must have the translated block count, not the old boundaries");
  });
});

test("equal-length blocks still emit the formatted body, not nothing", () => {
  const original = "<h1>Preço</h1><p>Prazo 42</p>";
  const translated = "<h1>Price</h1><p>Terms 42</p>";
  equal(plainText(original).length, plainText(translated).length, "the fixture must have equal plain-text length");
  const author = bootAuthor(original, translated);
  const peer = bootPeer(original);

  return author.translate("English").then((ok) => {
    equal(ok, true, "the translation must succeed");
    assertOneCompleteBodyReplace(author, original, "equal length");
    author.edits.forEach((edit) => peer.apply(edit));
    const saved = assertPeerEqualsAutosave(author, peer, "equal length");
    equal(blocks(saved).join(" | "), "h1:Price | p:Terms 42", "an equal-length translation must still reach the peer");
  });
});

test("the receipt is one transaction even for a shorter translation", () => {
  const original = "<p>Preço do produto quarenta e dois</p><p>Fim</p>";
  const translated = "<p>Price 42</p><p>End</p>";
  const author = bootAuthor(original, translated);
  const peer = bootPeer(original);

  return author.translate("English").then((ok) => {
    equal(ok, true, "the translation must succeed");
    assertOneCompleteBodyReplace(author, original, "shorter");
    equal(author.typing.length, 1, "the sender announces typing once for the single transaction");
    author.edits.forEach((edit) => peer.apply(edit));
    assertPeerEqualsAutosave(author, peer, "shorter");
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
  console.log("issue #3855 docs translation two-editor HTML replay: " + passed + " passed, " + failed + " failed");
  if (failed > 0) process.exit(1);
})();
