#!/usr/bin/env node
"use strict";

/*
 * #4136 — Sticky Notes Share/Delete accessible names follow the note title.
 *
 * Offline only: the real notes modules run in a VM over a fake board. A note
 * created empty must name its actions with a readable fallback, and typing a
 * new title must refresh those names in place (the editor is never replaced).
 *
 * Run: node botui/ui/suite/tests/issue_4136_notes_action_labels_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const BASE = path.join(ROOT, "botui/ui/suite/notes");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const SCRIPTS = ["notes.js", "modules/11_render.js", "modules/16_placement.js", "modules/12_actions.js"];
const FALLBACK_TIME = "Mon 9:00";
const PT_BR = {
  "notes-share-note": "Compartilhar nota: {title}",
  "notes-delete-note": "Excluir nota: {title}",
};
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function makeButton(kind, key) {
  const attributes = {};
  const listeners = {};
  return {
    dataset: kind === "share" ? { shareKey: key } : { delKey: key },
    attributes,
    setAttribute(name, value) { attributes[name] = String(value); },
    getAttribute(name) { return attributes[name] === undefined ? null : attributes[name]; },
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    fire(type) { (listeners[type] || []).slice().forEach((fn) => fn()); },
  };
}

function makeCard(html, key, ts) {
  const listeners = {};
  const editor = {
    dataset: { key },
    listeners: {},
    value: (/<textarea[^>]*>([\s\S]*?)<\/textarea>/.exec(html) || ["", ""])[1]
      .replace(/&quot;/g, '"')
      .replace(/&amp;/g, "&")
      .replace(/&lt;/g, "<")
      .replace(/&gt;/g, ">"),
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    fire(type) { (this.listeners[type] || []).slice().forEach((fn) => fn()); },
    focus() {},
    scrollIntoView() {},
  };
  const buttons = {};
  const shareLabel = /data-share-key="[^"]*"[^>]*aria-label="([^"]*)"/.exec(html);
  const deleteLabel = /data-del-key="[^"]*"[^>]*aria-label="([^"]*)"/.exec(html);
  const decode = (text) => text.replace(/&quot;/g, '"').replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">");
  if (html.indexOf("data-share-key") > -1) {
    buttons["[data-share-key]"] = makeButton("share", key);
    if (shareLabel) buttons["[data-share-key]"].setAttribute("aria-label", decode(shareLabel[1]));
  }
  if (html.indexOf("data-del-key") > -1) {
    buttons["[data-del-key]"] = makeButton("delete", key);
    if (deleteLabel) buttons["[data-del-key]"].setAttribute("aria-label", decode(deleteLabel[1]));
  }
  return {
    listeners,
    attributes: { "data-key": key, "data-ts": String(ts) },
    getAttribute(name) { return this.attributes[name] === undefined ? null : this.attributes[name]; },
    querySelector(selector) {
      if (selector === "textarea[data-key]") return editor;
      return buttons[selector] || null;
    },
    getBoundingClientRect() { return { left: 16, top: 16, width: 220, height: 140 }; },
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    editor,
    buttons,
  };
}

function makeBoard() {
  const listeners = {};
  let cards = [];
  const board = {
    style: {},
    hidden: false,
    clientWidth: 1200,
    clientHeight: 600,
    scrollLeft: 0,
    scrollTop: 0,
    children: [],
    getBoundingClientRect() { return { left: 0, top: 0, width: 1200, height: 600 }; },
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    appendChild(child) { this.children.push(child); },
    querySelectorAll(selector) {
      if (selector === ".note-card") return cards;
      if (selector === "textarea[data-key]") return cards.map((card) => card.editor);
      if (selector === "[data-del-key]") return cards.map((card) => card.buttons["[data-del-key]"]).filter(Boolean);
      if (selector === "[data-share-key]") return cards.map((card) => card.buttons["[data-share-key]"]).filter(Boolean);
      return [];
    },
  };
  Object.defineProperty(board, "innerHTML", {
    get() { return this._html || ""; },
    set(value) {
      this._html = value;
      cards = [];
      const re = /<div class="note-card"[^>]*data-key="([^"]*)" data-ts="(\d+)"/g;
      let match = re.exec(value);
      while (match) {
        const next = value.indexOf('<div class="note-card"', match.index + 1);
        cards.push(makeCard(value.slice(match.index, next === -1 ? value.length : next), match[1], match[2]));
        match = re.exec(value);
      }
    },
  });
  return { board, cards: () => cards };
}

function load(options) {
  const offline = !!(options && options.offline);
  const store = {};
  const dom = makeBoard();
  const board = dom.board;
  const opened = [];
  const nodes = {
    notesBoard: board,
    "gb-notes": { hidden: false, addEventListener() {}, setAttribute() {} },
    notesCount: { textContent: "" },
    notesAdd: { addEventListener() {} },
  };
  const docListeners = {};
  const document = {
    readyState: "loading",
    hidden: false,
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    getElementById(id) { return nodes[id] || null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    createElement() {
      return { hidden: false, textContent: "", className: "", style: {}, setAttribute() {}, appendChild() {} };
    },
    createTextNode(text) { return { textContent: text }; },
  };
  const fixture = [
    { id: "n1", ts: 1700000000000, text: "", color: "#fef3c7", role: "owner", mine: true },
    { id: "n2", ts: 1700000001000, text: "Segundo cartão", color: "#bfdbfe", role: "owner", mine: true },
  ];
  const sandbox = {
    console, Math, String, Number, JSON, Date, isFinite, setTimeout, clearTimeout,
    document,
    localStorage: {
      getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
      setItem(key, value) { store[key] = String(value); },
      removeItem(key) { delete store[key]; },
    },
    sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    gbStoreGet(key, fallback) {
      const raw = store[key];
      if (raw == null) return fallback;
      try { return JSON.parse(raw); } catch (error) { return fallback; }
    },
    gbFormatDateTime() { return FALLBACK_TIME; },
    gbT(key, fallback, params) {
      let text = String(PT_BR[key] || (fallback === undefined ? key : fallback));
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    fetch(url, options) {
      if (offline) return Promise.reject(new Error("offline test"));
      if (options && options.method === "PATCH") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
      }
      return Promise.resolve({ ok: true, json: () => Promise.resolve({ notes: fixture }) });
    },
    GBCollabShare: { open(payload) { opened.push(payload); } },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  SCRIPTS.forEach((file) => {
    const full = path.join(BASE, file);
    vm.runInContext(fs.readFileSync(full, "utf8"), sandbox, { filename: full });
  });
  (docListeners.DOMContentLoaded || []).slice().forEach((fn) => fn());
  return { sandbox, notes: sandbox.GBNotes, board, dom, opened, fixture };
}

async function wait(ms) {
  await new Promise((resolve) => setTimeout(resolve, ms));
}

(async () => {
  const env = load();
  await env.notes.sync();
  const cards = env.dom.cards();
  assert.strictEqual(cards.length, 2, "the two fixture notes rendered as cards");

  const emptyCard = cards[0];
  const secondCard = cards[1];
  assert(emptyCard.buttons["[data-share-key]"], "the empty note owns a Share action");
  assert(emptyCard.buttons["[data-del-key]"], "the empty note owns a Delete action");

  assert.strictEqual(emptyCard.buttons["[data-share-key]"].getAttribute("aria-label"),
    "Compartilhar nota: " + FALLBACK_TIME,
    "an empty note names Share with the localized time fallback");
  assert.strictEqual(emptyCard.buttons["[data-del-key]"].getAttribute("aria-label"),
    "Excluir nota: " + FALLBACK_TIME,
    "an empty note names Delete with the localized time fallback");
  assert.strictEqual(/:\s*$/.test(emptyCard.buttons["[data-share-key]"].getAttribute("aria-label")), false,
    "Share never ends with an empty name suffix");
  assert.strictEqual(/:\s*$/.test(emptyCard.buttons["[data-del-key]"].getAttribute("aria-label")), false,
    "Delete never ends with an empty name suffix");
  assert.strictEqual(secondCard.buttons["[data-share-key]"].getAttribute("aria-label"),
    "Compartilhar nota: Segundo cartão",
    "each card names its own note");

  emptyCard.editor.value = "  Plan the launch  ";
  emptyCard.editor.fire("input");
  assert.strictEqual(emptyCard.buttons["[data-share-key]"].getAttribute("aria-label"),
    "Compartilhar nota: Plan the launch",
    "typing recomputes the Share accessible name");
  assert.strictEqual(emptyCard.buttons["[data-del-key]"].getAttribute("aria-label"),
    "Excluir nota: Plan the launch",
    "typing recomputes the Delete accessible name");
  assert.strictEqual(env.dom.cards()[0], emptyCard, "typing never replaces the card or its editor");
  assert.strictEqual(secondCard.buttons["[data-share-key]"].getAttribute("aria-label"),
    "Compartilhar nota: Segundo cartão",
    "typing in one card leaves the other card's name alone");

  const long = "1234567890123456789012345678901234567890";
  emptyCard.editor.value = long;
  emptyCard.editor.fire("input");
  assert.strictEqual(emptyCard.buttons["[data-share-key]"].getAttribute("aria-label"),
    "Compartilhar nota: " + long.slice(0, 30) + "…",
    "a long title is truncated to a readable preview");

  emptyCard.editor.value = "Plan the launch";
  emptyCard.editor.fire("input");
  await wait(700);
  emptyCard.buttons["[data-share-key]"].fire("click");
  assert.strictEqual(env.opened.length, 1, "the Share action opened the collaboration dialog");
  assert.strictEqual(env.opened[0].title, "Compartilhar nota: Plan the launch",
    "the dialog title names the note as it reads now");
  assert.strictEqual(env.opened[0].resourceId, "n1", "the dialog still targets the open note");

  // A local-storage board (no /api/notes) keeps the Delete name current too.
  const local = load({ offline: true });
  await local.notes.sync();
  local.notes.add("rascunho");
  const localCard = local.dom.cards()[0];
  assert(localCard, "the local note rendered as a card");
  assert.strictEqual(localCard.buttons["[data-share-key]"], undefined, "a local-only board has no Share action");
  assert.strictEqual(localCard.buttons["[data-del-key]"].getAttribute("aria-label"), "Excluir nota: rascunho",
    "a local note names its Delete action");
  localCard.editor.value = "Rascunho novo";
  localCard.editor.fire("input");
  assert.strictEqual(localCard.buttons["[data-del-key]"].getAttribute("aria-label"), "Excluir nota: Rascunho novo",
    "typing updates Delete in local-storage mode too");
  assert.strictEqual(local.dom.cards()[0], localCard, "the local editor survives typing");

  LOCALES.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/apps.ftl");
    const lines = catalog.split("\n");
    ["notes-share-note", "notes-delete-note"].forEach((key) => {
      const line = lines.filter((entry) => entry.indexOf(key + " =") === 0)[0] || "";
      assert(line, locale + " is missing " + key);
      assert(line.indexOf("{title}") > 0, locale + " " + key + " must accept the {title} preview");
      assert(line.indexOf(": {title}") > 0 || line.indexOf("：{title}") > 0,
        locale + " " + key + " must keep a separator before the title");
    });
  });

  console.log("issue #4136 offline: PASS");
  process.exit(0);
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
