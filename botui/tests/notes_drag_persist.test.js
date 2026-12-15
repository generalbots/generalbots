"use strict";

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SRC = path.join(__dirname, "..", "ui", "suite", "notes", "notes.js");

let passed = 0;
let failed = 0;

function assertEqual(actual, expected, label) {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a === e) {
    passed += 1;
  } else {
    failed += 1;
    console.error("FAIL " + label + "\n  expected: " + e + "\n  actual:   " + a);
  }
}

function assertTrue(cond, label) {
  if (cond) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

function makeCard(index, ts, html, key) {
  const listeners = {};
  const left = /left:(-?\d+)px/.exec(html || "");
  const top = /top:(-?\d+)px/.exec(html || "");
  const card = {
    index: index,
    ts: ts,
    style: { left: left ? left[1] + "px" : "", top: top ? top[1] + "px" : "" },
    attributes: { "data-i": String(index), "data-ts": String(ts), "data-key": key || String(ts) },
    getAttribute: function (name) { return this.attributes[name]; },
    querySelector: function () { return null; },
    getBoundingClientRect: function () {
      const left = parseFloat(this.style.left) || 100;
      const top = parseFloat(this.style.top) || 200;
      return { left: left, top: top, width: 220, height: 120 };
    },
    setPointerCapture: function () {},
    addEventListener: function (name, fn) { (listeners[name] = listeners[name] || []).push(fn); },
    removeEventListener: function (name, fn) {
      const list = listeners[name] || [];
      const at = list.indexOf(fn);
      if (at > -1) list.splice(at, 1);
    },
    fire: function (name, ev) { (listeners[name] || []).slice().forEach(function (fn) { fn(ev); }); },
    listeners: listeners,
  };
  return card;
}

function load() {
  const store = {};
  const boardListeners = {};
  let cards = [];

  const board = {
    style: {},
    scrollLeft: 0,
    scrollTop: 0,
    clientLeft: 0,
    clientTop: 0,
    clientWidth: 1200,
    innerHTML: "",
    getBoundingClientRect: function () { return { left: 0, top: 0, width: 1200, height: 600 }; },
    addEventListener: function (name, fn) { (boardListeners[name] = boardListeners[name] || []).push(fn); },
    querySelectorAll: function (sel) {
      if (sel === ".note-card") return cards;
      return [];
    },
  };
  Object.defineProperty(board, "innerHTML", {
    get: function () { return this._html || ""; },
    set: function (value) {
      this._html = value;
      cards = [];
      const re = /data-key="([^"]*)" data-ts="(\d+)"/g;
      let m = re.exec(value);
      let index = 0;
      while (m) {
        const fragment = value.slice(m.index, value.indexOf("</div>", m.index));
        cards.push(makeCard(index, m[2], fragment, m[1]));
        index += 1;
        m = re.exec(value);
      }
    },
  });

  const sandbox = {
    window: {},
    document: {
      readyState: "complete",
      addEventListener: function () {},
      getElementById: function (id) {
        if (id === "notesBoard") return board;
        return { textContent: "", addEventListener: function () {} };
      },
      querySelector: function () { return null; },
      querySelectorAll: function () { return []; },
    },
    localStorage: {
      getItem: function (k) { return Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null; },
      setItem: function (k, v) { store[k] = String(v); },
      removeItem: function (k) { delete store[k]; },
    },
    sessionStorage: {
      getItem: function () { return null; },
      setItem: function () {},
      removeItem: function () {},
    },
    gbStoreGet: function (key, fallback) {
      const raw = store[key];
      if (raw == null) return fallback;
      try { return JSON.parse(raw); } catch (error) { return fallback; }
    },
    gbFormatDateTime: function () { return "now"; },
    fetch: function () { return Promise.reject(new Error("offline test")); },
    console: console,
    Math: Math,
    String: String,
    Number: Number,
    JSON: JSON,
    Date: Date,
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SRC, "utf8"), sandbox, { filename: SRC });
  ["11_render.js", "16_placement.js", "20_arrange.js"].forEach(function (name) {
    const file = path.join(__dirname, "..", "ui", "suite", "notes", "modules", name);
    vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
  });
  return { notes: sandbox.GBNotes, store: store, board: board, cards: function () { return cards; } };
}

function record(store) {
  return JSON.parse(store["gb-sticky-notes"] || "[]");
}

function pointerTarget() {
  return { closest: function () { return null; } };
}

function pointerEvent(x, y) {
  return { target: pointerTarget(), clientX: x, clientY: y, pointerId: 1, preventDefault: function () {} };
}

const env = load();
env.notes.add("buy milk");
assertTrue(env.cards().length === 1, "the note rendered as a card");
const fresh = record(env.store)[0];
assertEqual(typeof fresh.x, "number", "a fresh note gets a free-slot x (#4135)");
assertEqual(typeof fresh.y, "number", "a fresh note gets a free-slot y (#4135)");

const card = env.cards()[0];
const startX = fresh.x;
const startY = fresh.y;
card.fire("pointerdown", pointerEvent(400, 300));
assertTrue(env.board.style.position === "relative", "the board becomes the positioning context while dragging");
card.fire("pointermove", { clientX: 540, clientY: 360 });
card.fire("pointerup", { clientX: 540, clientY: 360 });

const saved = record(env.store)[0];
assertEqual(typeof saved.x, "number", "x is persisted in the note record");
assertEqual(typeof saved.y, "number", "y is persisted in the note record");
assertTrue(saved.x > startX, "x moves right with the drag (" + startX + " -> " + saved.x + ")");
assertTrue(saved.y > startY, "y moves down with the drag (" + startY + " -> " + saved.y + ")");
assertEqual(saved.text, "buy milk", "the note text survives the drag");

env.notes.render();
const rerendered = env.cards()[0];
assertTrue(/position:absolute/.test(env.board.innerHTML), "the restored card is absolutely positioned");
assertTrue(env.board.innerHTML.indexOf("left:" + saved.x + "px") > -1, "the saved left coordinate is used");
assertTrue(env.board.innerHTML.indexOf("top:" + saved.y + "px") > -1, "the saved top coordinate is used");
assertTrue(env.board.innerHTML.indexOf("data-ts=\"" + saved.ts + "\"") > -1, "the note keeps its ts key");
assertEqual(rerendered.ts, String(saved.ts), "the card is the persisted note");

const beforeSecondX = record(env.store)[0].x;
const beforeSecondY = record(env.store)[0].y;
env.notes.render();
const again = env.cards()[0];
again.fire("pointerdown", pointerEvent(500, 500));
again.fire("pointermove", { clientX: 520, clientY: 530 });
again.fire("pointerup", { clientX: 520, clientY: 530 });
assertTrue(record(env.store)[0].x > beforeSecondX, "a second drag moves the note right");
assertTrue(record(env.store)[0].y > beforeSecondY, "a second drag moves the note down");
assertEqual(record(env.store).length, 1, "dragging never duplicates the note");

console.log((failed ? "FAILED " : "OK ") + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
