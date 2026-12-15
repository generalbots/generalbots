#!/usr/bin/env node
"use strict";

/*
 * #4030 — stub DOM and VM harness for the Sticky Notes group regression.
 * Kept apart so the acceptance test file stays small and readable.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const BASE = path.join(ROOT, "botui/ui/suite/notes");
const SCRIPTS = [
  "notes.js",
  "modules/18_groups.js",
  "modules/18b_group_editor.js",
  "modules/11_render.js",
  "modules/16_placement.js",
  "modules/20_arrange.js",
  "modules/30_recover.js",
];

function makeElement(tag) {
  const el = {
    tagName: String(tag || "div").toUpperCase(),
    children: [],
    dataset: {},
    attributes: {},
    listeners: {},
    className: "",
    textContent: "",
    value: "",
    hidden: false,
    disabled: false,
    style: {},
    parentNode: null,
    setAttribute(name, value) { this.attributes[name] = String(value); },
    getAttribute(name) { return this.attributes[name] === undefined ? null : this.attributes[name]; },
    removeAttribute(name) { delete this.attributes[name]; },
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    fire(type, event) { (this.listeners[type] || []).slice().forEach((fn) => fn(event || {})); },
    appendChild(child) { this.children.push(child); child.parentNode = this; return child; },
    removeChild(child) {
      const at = this.children.indexOf(child);
      if (at > -1) this.children.splice(at, 1);
      child.parentNode = null;
      return child;
    },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    focus() { this.focused = true; },
    closest() { return null; },
    getBoundingClientRect() { return { left: 0, top: 0, width: 220, height: 140 }; },
  };
  el.classList = {
    contains(name) { return String(el.className).split(/\s+/).indexOf(name) > -1; },
    toggle(name, on) {
      const names = String(el.className).split(/\s+/).filter(Boolean).filter((item) => item !== name);
      if (on) names.push(name);
      el.className = names.join(" ");
    },
    add(name) { el.classList.toggle(name, true); },
  };
  Object.defineProperty(el, "innerHTML", {
    configurable: true,
    get() { return el._html || ""; },
    set(value) {
      el._html = String(value);
      el.children = [];
      if (el.tagName === "SELECT") el.options = parseOptions(el._html);
    },
  });
  return el;
}

function parseOptions(html) {
  const out = [];
  const re = /<option value="([^"]*)"([^>]*)>([\s\S]*?)<\/option>/g;
  let match = re.exec(html);
  while (match) {
    out.push({
      value: match[1],
      selected: / selected/.test(match[2]),
      label: stripTags(match[3]),
    });
    match = re.exec(html);
  }
  return out;
}

function stripTags(value) {
  return String(value).replace(/<[^>]*>/g, "").replace(/&amp;/g, "&").replace(/&quot;/g, "\"")
    .replace(/&lt;/g, "<").replace(/&gt;/g, ">");
}

function makeSelect(key, html) {
  const select = makeElement("select");
  select.className = "note-group";
  select.dataset = { groupKey: key };
  select.options = parseOptions(html);
  const selected = select.options.filter((option) => option.selected)[0];
  select.value = selected ? selected.value : "";
  select.setAttribute("data-group-key", key);
  return select;
}

function makeCard(html, key) {
  const style = /style="([^"]*)"/.exec(html)[1];
  const left = /left:(\d+)px/.exec(style);
  const top = /top:(\d+)px/.exec(style);
  const selectHtml = /<select class="note-group"[\s\S]*?<\/select>/.exec(html);
  const editor = makeElement("textarea");
  editor.dataset = { key: key };
  const del = makeElement("button");
  del.dataset = { delKey: key };
  const card = makeElement("div");
  card.className = "note-card";
  card.attributes = { "data-key": key, "data-z": /data-z="(\d+)"/.exec(html)[1] };
  card.style = { left: left ? left[1] + "px" : "", top: top ? top[1] + "px" : "" };
  card.editor = editor;
  card.delButton = del;
  card.groupSelect = selectHtml ? makeSelect(key, selectHtml[0]) : null;
  card.querySelector = function (selector) {
    if (selector === "textarea[data-key]") return editor;
    if (selector === "[data-del-key]") return del;
    return null;
  };
  return card;
}

function makeBoard() {
  let cards = [];
  const board = makeElement("div");
  board.clientWidth = 1200;
  board.clientHeight = 600;
  board.scrollLeft = 0;
  board.scrollTop = 0;
  board.getBoundingClientRect = function () { return { left: 0, top: 0, width: 1200, height: 600 }; };
  board.querySelectorAll = function (selector) {
    if (selector === ".note-card") return cards;
    if (selector === "textarea[data-key]") return cards.map((card) => card.editor);
    if (selector === "[data-del-key]") return cards.map((card) => card.delButton);
    if (selector === "[data-group-key]") return cards.map((card) => card.groupSelect).filter(Boolean);
    return [];
  };
  Object.defineProperty(board, "innerHTML", {
    configurable: true,
    get() { return board._html || ""; },
    set(value) {
      board._html = String(value);
      board.children = [];
      cards = [];
      let at = board._html.indexOf('<div class="note-card"');
      while (at > -1) {
        const next = board._html.indexOf('<div class="note-card"', at + 1);
        const chunk = board._html.slice(at, next === -1 ? board._html.length : next);
        const head = /data-key="([^"]*)" data-ts="([^"]*)" data-z="([^"]*)"/.exec(chunk);
        if (head) cards.push(makeCard(chunk, head[1]));
        at = next;
      }
    },
  });
  return { board: board, cards() { return cards; } };
}

function makeStorage(store) {
  let failing = false;
  return {
    getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
    setItem(key, value) {
      if (failing) throw new Error("quota exceeded");
      store[key] = String(value);
    },
    removeItem(key) { delete store[key]; },
    fail(on) { failing = !!on; },
  };
}

function buildEnv(store, options) {
  const dom = makeBoard();
  const board = dom.board;
  const nodes = {
    notesBoard: board,
    notesCount: makeElement("span"),
    notesAdd: makeElement("button"),
    notesUndo: makeElement("button"),
    notesUndoStatus: makeElement("span"),
    notesAddStatus: makeElement("span"),
    notesReminderStatus: makeElement("span"),
    notesReminderBanner: makeElement("div"),
    notesReminderTitle: makeElement("p"),
    notesReminderItems: makeElement("ul"),
    notesHiddenNote: makeElement("p"),
    "gb-notes": makeElement("div"),
    notesGroupFilter: makeElement("select"),
    notesGroupsStatus: makeElement("span"),
    notesGroupsManage: makeElement("button"),
    notesGroupsPanel: makeElement("div"),
    notesGroupName: makeElement("input"),
    notesGroupCreate: makeElement("button"),
    notesGroupCancel: makeElement("button"),
    notesGroupsList: makeElement("ul"),
    notesGroupsRetry: makeElement("button"),
  };
  nodes.notesGroupsPanel.hidden = true;
  nodes.notesGroupsRetry.hidden = true;
  nodes.notesGroupCancel.hidden = true;
  const docListeners = {};
  const storage = makeStorage(store);
  const document = {
    readyState: "loading",
    hidden: false,
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    getElementById(id) { return nodes[id] || null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    createElement(tag) { return makeElement(tag); },
    createTextNode(text) { const node = makeElement("span"); node.textContent = text; return node; },
  };
  const confirmations = [];
  const sandbox = {
    console, Math, String, Number, JSON, Date, isFinite, setTimeout, clearTimeout,
    document,
    localStorage: storage,
    sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    gbStoreGet(key, fallback) {
      const raw = store[key];
      if (raw == null) return fallback;
      try { return JSON.parse(raw); } catch (err) { return fallback; }
    },
    gbFormatDateTime() { return "now"; },
    gbT(key, fallback) { return fallback === undefined ? key : fallback; },
    GBModal: {
      confirm(question, run) { confirmations.push(question); run(); },
    },
    // Local mode: the first server sync never lands during this regression.
    fetch() { return new Promise(function () {}); },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  SCRIPTS.forEach((file) => {
    const full = path.join(BASE, file);
    vm.runInContext(fs.readFileSync(full, "utf8"), sandbox, { filename: full });
  });
  if (options && options.listView) {
    sandbox.GBNotesView = { isList() { return true; }, isHidden() { return false; } };
  }
  (docListeners.DOMContentLoaded || []).slice().forEach((fn) => fn());
  return {
    sandbox: sandbox,
    notes: sandbox.GBNotes,
    groups: sandbox.GBNotesGroups,
    editor: sandbox.GBNotesGroupEditor,
    undo: sandbox.GBNotesRecover,
    storage: storage,
    board: board,
    nodes: nodes,
    cards() { return dom.cards(); },
    confirmations: confirmations,
  };
}

function cardFor(env, key) {
  return env.cards().filter((card) => card.attributes["data-key"] === String(key))[0];
}

function coords(env) {
  const out = {};
  env.cards().forEach((card) => {
    out[card.attributes["data-key"]] = card.style.left + "," + card.style.top;
  });
  return out;
}

function keys(env) {
  return JSON.parse(JSON.stringify(env.groups.filter(env.notes.list())
    .map((note) => env.notes.keyOf(note))));
}

function plain(value) {
  return JSON.parse(JSON.stringify(value));
}

function rowButton(row, label) {
  return row.children.filter((child) => child.getAttribute && child.getAttribute("aria-label") &&
    String(child.getAttribute("aria-label")).indexOf(label) === 0)[0];
}

module.exports = {
  ROOT, BASE, SCRIPTS,
  buildEnv, cardFor, coords, keys, plain, rowButton,
};
