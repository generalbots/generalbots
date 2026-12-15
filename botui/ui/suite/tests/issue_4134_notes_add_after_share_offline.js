#!/usr/bin/env node
"use strict";

/*
 * #4134 — Add in Sticky Notes must give feedback after a Docs share.
 *
 * The desktop injects every app fragment again when a window is reopened, and
 * Docs and Notes both load the shared collab-share module. The Notes store
 * survived the second injection, but its new toolbar never got the Add
 * listener: the button looked alive and did nothing. This regression runs the
 * real Docs share module (open, close), injects the Notes app twice over a stub
 * desktop and asserts that one Add:
 *   - creates exactly one note (no lost or duplicated request),
 *   - renders it as the first, focused card and updates the board count,
 *   - announces the result in the visible Notes live region,
 * and that all ten catalogs carry the new messages.
 *
 * Run: node botui/ui/suite/tests/issue_4134_notes_add_after_share_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const SHARE = path.join(SUITE, "js/collab-share.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const FILES = [
  "notes/notes.js",
  "notes/modules/11_render.js",
  "notes/modules/16_placement.js",
  "notes/modules/10_view.js",
  "notes/modules/12_actions.js",
  "notes/modules/15_status.js",
  "notes/modules/17_pending.js",
  "notes/modules/20_arrange.js",
  "notes/modules/30_recover.js",
  "notes/modules/13_delta.js",
].map((file) => path.join(SUITE, file));

const PT_BR = {
  "notes-adding": "Adicionando nota…",
  "notes-added-count": "Nota adicionada. Notas no quadro: {count}.",
  "notes-add-failed": "Não foi possível adicionar a nota. Verifique a conexão e tente novamente.",
};

const CARD_W = 220;

function element(extra) {
  const listeners = {};
  const node = {
    style: {},
    dataset: {},
    hidden: false,
    textContent: "",
    innerHTML: "",
    attributes: {},
    listeners,
    classList: {
      _set: new Set(),
      add(name) { this._set.add(name); },
      remove(name) { this._set.delete(name); },
      contains(name) { return this._set.has(name); },
      toggle(name, on) { if (on) this._set.add(name); else this._set.delete(name); },
    },
    setAttribute(name, value) { this.attributes[name] = String(value); },
    getAttribute(name) { return this.attributes[name] === undefined ? null : this.attributes[name]; },
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    removeEventListener() {},
    appendChild() {},
    insertBefore() {},
    querySelector() { return element(); },
    querySelectorAll() { return []; },
    getBoundingClientRect() { return { left: 0, top: 0, width: 900, height: 600 }; },
    focus() { this.focused = true; },
    scrollIntoView() { this.scrolled = true; },
    fire(type, event) { (listeners[type] || []).slice().forEach((fn) => fn(event)); },
  };
  return Object.assign(node, extra || {});
}

function makeEditor(key) {
  return {
    dataset: { key: String(key) },
    value: "",
    focused: false,
    scrolled: false,
    addEventListener() {},
    focus() { this.focused = true; },
    scrollIntoView() { this.scrolled = true; },
  };
}

function styleValue(style, name) {
  const match = new RegExp("(?:^|;)" + name + ":([^;]*)").exec(style);
  return match ? match[1] : "";
}

function makeCard(style, key, ts, z) {
  const editor = makeEditor(key);
  return {
    key: String(key),
    ts: String(ts),
    z: Number(z),
    style: {
      position: styleValue(style, "position"),
      left: styleValue(style, "left"),
      top: styleValue(style, "top"),
      zIndex: styleValue(style, "z-index"),
    },
    editor,
    getAttribute(name) {
      if (name === "data-key") return String(key);
      if (name === "data-ts") return String(ts);
      if (name === "data-z") return String(z);
      return null;
    },
    querySelector(selector) {
      return selector === "textarea[data-key]" ? editor : null;
    },
    addEventListener() {},
    getBoundingClientRect() {
      return {
        left: parseFloat(styleValue(style, "left")) || 0,
        top: parseFloat(styleValue(style, "top")) || 0,
        width: CARD_W,
        height: 140,
      };
    },
  };
}

function makeBoard() {
  let cards = [];
  const board = element({
    clientWidth: 900,
    clientHeight: 600,
    scrollLeft: 0,
    scrollTop: 0,
    parentNode: { insertBefore() {} },
    querySelectorAll(selector) {
      if (selector === ".note-card") return cards;
      if (selector === "textarea[data-key]") return cards.map((card) => card.editor);
      return [];
    },
  });
  Object.defineProperty(board, "innerHTML", {
    get() { return this._html || ""; },
    set(value) {
      this._html = String(value);
      cards = [];
      const re = /class="note-card" style="([^"]*)" data-key="([^"]*)" data-ts="([^"]*)" data-z="([^"]*)"/g;
      let match = re.exec(this._html);
      while (match) {
        cards.push(makeCard(match[1], match[2], match[3], match[4]));
        match = re.exec(this._html);
      }
    },
  });
  board.cards = () => cards;
  return board;
}

function buildDesktop(options) {
  const holdNotes = !!(options && options.holdNotes);
  const seed = (options && options.seed) || [
    { id: "n2", ts: 1700000002000, text: "second", color: "#bfdbfe", role: "owner", mine: true, x: 16, y: 168 },
    { id: "n1", ts: 1700000001000, text: "first", color: "#fef3c7", role: "owner", mine: true, x: 16, y: 16 },
  ];
  let releaseNotes = null;
  const notesGate = holdNotes
    ? new Promise((resolve) => { releaseNotes = resolve; })
    : null;
  const store = { "gb-sticky-notes": "[]" };
  const nodes = new Map();
  const docListeners = {};
  let notesBoard = null;
  let addButton = null;
  let addStatus = null;
  let countNode = null;
  let posts = 0;
  const requests = [];

  function node(id) {
    if (!nodes.has(id)) nodes.set(id, element({ id }));
    return nodes.get(id);
  }

  const document = {
    readyState: "complete",
    hidden: false,
    head: { appendChild() {} },
    body: { appendChild() {} },
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    createElement(tag) { return element({ tagName: String(tag).toUpperCase() }); },
    createTextNode(text) { return { textContent: text }; },
    getElementById(id) { return nodes.has(id) ? nodes.get(id) : null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
  };

  // The share dialog (#4123) reads these controls before it opens.
  [
    ["gbs-email", ""], ["gbs-email-link-to", ""], ["gbs-new-owner", ""],
    ["gbs-role", "editor"], ["gbs-link-role", "viewer"],
  ].forEach((pair) => nodes.set(pair[0], element({ id: pair[0], value: pair[1] })));
  ["gbs-list", "gbs-links", "gbs-error", "gbs-config-warning", "gbs-add"]
    .forEach((id) => nodes.set(id, element({ id })));

  function response(body) {
    return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
  }

  const sandbox = {
    console,
    Date,
    JSON,
    Math,
    String,
    Number,
    isFinite,
    setTimeout,
    clearTimeout,
    location: { hostname: "localhost", origin: "http://localhost:3000" },
    document,
    localStorage: {
      getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
      setItem(key, value) { store[key] = String(value); },
      removeItem(key) { delete store[key]; },
    },
    sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    gbStoreGet(key, fallback) {
      if (!Object.prototype.hasOwnProperty.call(store, key)) return fallback;
      try { return JSON.parse(store[key]); } catch (err) { return fallback; }
    },
    gbFormatDateTime() { return "now"; },
    gbT(key, fallback, params) {
      let text = String(PT_BR[key] || fallback || key);
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    fetch(url, options) {
      const opts = options || {};
      requests.push({ url: String(url), method: opts.method || "GET" });
      if (String(url) === "/api/notes" && opts.method === "POST") {
        posts += 1;
        const body = JSON.parse(opts.body || "{}");
        return response({ id: "new-" + posts, ts: 1700000010000 + posts, text: body.text, x: null, y: null });
      }
      if (String(url) === "/api/notes") {
        const fixture = { notes: seed };
        return notesGate ? notesGate.then(() => response(fixture)) : response(fixture);
      }
      return response([]);
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);

  function run(file) {
    vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
  }

  function injectNotes() {
    notesBoard = makeBoard();
    addButton = element({ id: "notesAdd" });
    addStatus = element({ id: "notesAddStatus" });
    countNode = element({ id: "notesCount", textContent: "0 notes" });
    nodes.set("gb-notes", element({ id: "gb-notes" }));
    nodes.set("notesBoard", notesBoard);
    nodes.set("notesAdd", addButton);
    nodes.set("notesAddStatus", addStatus);
    nodes.set("notesCount", countNode);
    ["notesArrange", "notesListView", "notesHideBoard", "notesUndo"].forEach((id) => nodes.set(id, element({ id })));
    nodes.set("notesUndoStatus", element({ id: "notesUndoStatus", hidden: true }));
    nodes.set("notesHiddenNote", element({ id: "notesHiddenNote", hidden: true }));
    run(SHARE);
    FILES.forEach(run);
    return { board: notesBoard, addButton, addStatus, countNode };
  }

  return {
    sandbox,
    document,
    run,
    injectNotes,
    counts: () => ({ posts, requests }),
    nodes,
    store,
    releaseNotes() { if (releaseNotes) releaseNotes(); },
  };
}

function tick() {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

async function addBeforeSyncArrives() {
  // An Add issued while the first GET is still in flight used to be written to
  // local storage and then silently replaced by the older server list. It must
  // stay on the board and be posted exactly once when the list arrives.
  const env = buildDesktop({ holdNotes: true });
  env.injectNotes();
  await tick();
  assert.strictEqual(env.nodes.get("notesCount").textContent, "0 notes", "the board waits for the first sync");

  env.nodes.get("notesAdd").fire("click");
  assert.strictEqual(env.nodes.get("notesCount").textContent, "1 note", "the note is immediate before the sync");
  assert.strictEqual(env.nodes.get("notesBoard").cards().length, 1, "the local note renders");

  env.releaseNotes();
  for (let i = 0; i < 6; i += 1) await tick();

  assert.strictEqual(env.counts().posts, 1, "the pending note is posted once");
  assert.strictEqual(env.nodes.get("notesBoard").cards().length, 3, "the note survives the older server list");
  assert.strictEqual(env.nodes.get("notesCount").textContent, "3 notes", "the merged board count is right");
  const stored = JSON.parse(env.store["gb-sticky-notes"] || "[]");
  assert.deepStrictEqual(stored, [], "the synced note is cleared from the pending queue");
  console.log("OK 2 add before the first sync");
}

async function main() {
  const env = buildDesktop();

  // 1. Docs uses Share first, then closes its dialog. The share module stays
  //    loaded in the desktop exactly as the user report describes.
  env.run(SHARE);
  env.sandbox.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-1", title: "Plan" });
  env.sandbox.GBCollabShare.close();
  await tick();

  // 2. Sticky Notes opens; the desktop injects the fragment again when the
  //    window is reopened after the share. The second injection is the path
  //    that used to lose the Add binding.
  env.injectNotes();
  await tick();
  env.injectNotes();
  await tick();

  const beforeCount = env.nodes.get("notesCount").textContent;
  assert.strictEqual(beforeCount, "2 notes", "the board starts with the two shared notes");

  const add = env.nodes.get("notesAdd");
  assert.strictEqual(typeof add.listeners.click, "object", "the reopened window binds Add");
  assert.strictEqual(add.listeners.click.length, 1, "Add is bound exactly once");

  add.fire("click");
  add.fire("click");
  assert.strictEqual(env.nodes.get("notesAddStatus").textContent, PT_BR["notes-adding"],
    "Add announces progress immediately, before the response");
  await tick();

  const { posts } = env.counts();
  assert.strictEqual(posts, 1, "one Add issues exactly one create");

  const board = env.nodes.get("notesBoard");
  const cards = board.cards();
  assert.strictEqual(cards.length, 3, "the new note appears on the board");
  assert.strictEqual(cards[0].key, "new-1", "the new note is the first card");
  assert.strictEqual(cards[0].editor.focused, true, "the new card's editor is focused");
  assert.strictEqual(cards[0].editor.scrolled, true, "the new card is scrolled into view");

  assert.strictEqual(env.nodes.get("notesCount").textContent, "3 notes", "the board count changes");
  assert.strictEqual(env.nodes.get("notesAddStatus").textContent,
    PT_BR["notes-added-count"].replace("{count}", "3"),
    "the live region announces the result and the new count");

  const stored = JSON.parse(env.store["gb-sticky-notes"] || "[]");
  assert.deepStrictEqual(stored, [], "a server note is not also left as a pending local copy");
  const create = env.counts().requests.filter((request) => request.method === "POST" && request.url === "/api/notes");
  assert.strictEqual(create.length, 1, "no duplicate create request");

  LOCALES.forEach((locale) => {
    const catalog = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, "apps.ftl"), "utf8");
    ["notes-adding", "notes-added-count", "notes-add-failed"].forEach((key) => {
      assert.ok(catalog.indexOf("\n" + key + " = ") > -1 || catalog.indexOf(key + " = ") === 0,
        locale + " carries " + key);
    });
  });

  console.log("OK 1 add after a Docs share");
  await addBeforeSyncArrives();
}

main().catch((err) => {
  console.error("FAILED: " + (err && err.stack ? err.stack : err));
  process.exitCode = 1;
});
