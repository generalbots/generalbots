#!/usr/bin/env node
"use strict";

/*
 * #4135 — a new sticky note must be created on top and in view.
 *
 * Bug: saved notes are absolutely positioned while a freshly created note had
 * no coordinates and stayed in the normal grid flow, underneath the stack. Its
 * editor and Share action were covered by the existing cards.
 *
 * This regression drives the real notes.js store with the real render and
 * placement modules over a stub DOM. It asserts the new card is
 *   - topmost (highest z-index),
 *   - inside the board bounds and clear of the existing cards,
 *   - focused in its editor,
 * while an existing overlapping pair keeps its coordinates and text.
 *
 * Run: node botui/ui/suite/tests/issue_4135_notes_new_note_on_top_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const NOTES = path.join(__dirname, "..", "notes", "notes.js");
const RENDER = path.join(__dirname, "..", "notes", "modules", "11_render.js");
const PLACEMENT = path.join(__dirname, "..", "notes", "modules", "16_placement.js");

const BOARD_W = 900;
const CARD_W = 220;

function makeEditor() {
  return {
    dataset: {},
    focused: false,
    scrolled: false,
    addEventListener() {},
    focus() { this.focused = true; },
    scrollIntoView() { this.scrolled = true; },
  };
}

function parseStyle(style) {
  const out = {};
  String(style || "").split(";").forEach((part) => {
    const at = part.indexOf(":");
    if (at === -1) return;
    out[part.slice(0, at).trim()] = part.slice(at + 1).trim();
  });
  return out;
}

function makeCard(style, key, ts, z) {
  const parsed = parseStyle(style);
  const editor = makeEditor();
  return {
    key: key,
    ts: ts,
    z: Number(z),
    style: {
      left: parsed.left || "",
      top: parsed.top || "",
      position: parsed.position || "",
      zIndex: parsed["z-index"] || "",
    },
    editor: editor,
    getAttribute(name) {
      if (name === "data-key") return key;
      if (name === "data-ts") return ts;
      if (name === "data-z") return z;
      return null;
    },
    querySelector(selector) {
      return selector === "textarea[data-key]" ? editor : null;
    },
    addEventListener() {},
    getBoundingClientRect() {
      return {
        left: parseFloat(parsed.left) || 0,
        top: parseFloat(parsed.top) || 0,
        width: parseFloat(parsed.width) || CARD_W,
        height: parseFloat(parsed.height) || 140,
      };
    },
  };
}

function buildEnv(seed) {
  const store = { "gb-sticky-notes": JSON.stringify(seed) };
  let cards = [];

  const board = {
    style: {},
    scrollLeft: 0,
    scrollTop: 0,
    clientWidth: BOARD_W,
    clientHeight: 600,
    hidden: false,
    getBoundingClientRect() {
      return { left: 0, top: 0, width: BOARD_W, height: 600 };
    },
    addEventListener() {},
    querySelectorAll(selector) {
      if (selector === ".note-card") return cards;
      return [];
    },
  };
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

  const sandbox = {
    console: console,
    Date: Date,
    JSON: JSON,
    Math: Math,
    document: {
      readyState: "complete",
      addEventListener() {},
      createElement() { return { style: {}, setAttribute() {}, appendChild() {} }; },
      getElementById(id) {
        if (id === "notesBoard") return board;
        return { textContent: "", hidden: true, addEventListener() {} };
      },
      querySelector() { return null; },
      querySelectorAll() { return []; },
    },
    localStorage: {
      getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
      setItem(key, value) { store[key] = String(value); },
      removeItem(key) { delete store[key]; },
    },
    sessionStorage: {
      getItem() { return null; },
      setItem() {},
      removeItem() {},
    },
    gbStoreGet(key, fallback) {
      if (!Object.prototype.hasOwnProperty.call(store, key)) return fallback;
      try { return JSON.parse(store[key]); } catch (err) { return fallback; }
    },
    gbFormatDateTime() { return "now"; },
    // Server sync stays pending so the test exercises local mode only.
    fetch() { return new Promise(function () {}); },
  };
  sandbox.window = sandbox;
  sandbox.gbT = function (key, fallback) { return fallback; };
  vm.createContext(sandbox);
  [NOTES, RENDER, PLACEMENT].forEach(function (file) {
    vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
  });
  return {
    notes: sandbox.GBNotes,
    window: sandbox,
    board: board,
    cards() { return cards; },
    record() { return JSON.parse(store["gb-sticky-notes"] || "[]"); },
  };
}

function rect(card) {
  return {
    x: parseFloat(card.style.left) || 0,
    y: parseFloat(card.style.top) || 0,
    w: CARD_W,
    h: 140,
  };
}

function overlaps(a, b) {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

let checks = 0;
function check(name, fn) {
  try {
    fn();
    checks += 1;
    console.log("[PASS] " + name);
  } catch (err) {
    console.log("[FAIL] " + name + " :: " + err.message);
    process.exitCode = 1;
  }
}

function byKey(cards, key) {
  return cards.find(function (card) { return card.key === String(key); });
}

const seed = [
  { text: "gamma", color: "#d9f99d", ts: 1700000003000 },
  { text: "beta", color: "#bfdbfe", ts: 1700000002000, x: 16, y: 16 },
  { text: "alpha", color: "#fef3c7", ts: 1700000001000, x: 16, y: 16 },
];
const firstSnapshot = JSON.parse(JSON.stringify(seed));
const env = buildEnv(seed);

check("the board renders the saved pair stacked at the same coordinates", function () {
  const beta = byKey(env.cards(), 1700000002000);
  const alpha = byKey(env.cards(), 1700000001000);
  assert.ok(beta && alpha, "both saved cards render");
  assert.strictEqual(beta.style.left, "16px");
  assert.strictEqual(alpha.style.left, "16px");
  assert.strictEqual(beta.style.position, "absolute");
});

check("a coordinate-less card is placed absolutely instead of flowing behind", function () {
  const gamma = byKey(env.cards(), 1700000003000);
  assert.strictEqual(gamma.style.position, "absolute", "gamma is absolutely positioned");
  assert.ok(!overlaps(rect(gamma), rect(byKey(env.cards(), 1700000002000))),
    "gamma does not sit under the saved stack");
  assert.ok(parseFloat(gamma.style.left) + CARD_W <= BOARD_W, "gamma stays inside the board width");
});

let newTs = null;
check("New note renders a topmost card inside the board", function () {
  newTs = env.notes.add("delta");
  const cards = env.cards();
  assert.strictEqual(cards.length, 4, "the new note renders as a fourth card");
  const fresh = cards[0];
  assert.strictEqual(fresh.key, String(newTs), "the new note is the first card");
  const others = cards.slice(1);
  others.forEach(function (card) {
    assert.ok(fresh.z > card.z, "the new card z-index beats " + card.key + " (" + fresh.z + " > " + card.z + ")");
  });
  const box = rect(fresh);
  assert.ok(box.x >= 0 && box.y >= 0, "the new card starts inside the board");
  assert.ok(box.x + CARD_W <= BOARD_W, "the new card fits the board width");
  assert.ok(!others.some(function (card) { return overlaps(box, rect(card)); }),
    "the new card clears every existing card");
  const minHeight = parseInt(env.board.style.minHeight, 10) || 0;
  assert.ok(minHeight >= box.y + 140, "the board is tall enough for the new card");
});

check("focus lands in the new note editor and the card scrolls into view", function () {
  const fresh = env.cards()[0];
  assert.strictEqual(fresh.editor.focused, true, "the editor is focused");
  assert.strictEqual(fresh.editor.scrolled, true, "the card is scrolled into view");
});

check("the existing cards keep their coordinates, text and missing position", function () {
  const after = env.record();
  assert.strictEqual(after.length, 4);
  assert.strictEqual(after[0].text, "delta", "the new note is stored first");
  assert.strictEqual(after[0].x, parseFloat(env.cards()[0].style.left), "the slot is persisted");
  seed.forEach(function (before) {
    const stored = after.find(function (note) { return note.ts === before.ts; });
    assert.ok(stored, "note " + before.ts + " still exists");
    assert.deepStrictEqual(stored, before, "note " + before.ts + " is untouched");
  });
  const gamma = after.find(function (note) { return note.ts === 1700000003000; });
  assert.ok(!Object.prototype.hasOwnProperty.call(gamma, "x"), "gamma is not silently moved in storage");
  const betaCard = byKey(env.cards(), 1700000002000);
  assert.strictEqual(betaCard.style.left, "16px", "beta did not move");
  assert.strictEqual(betaCard.style.top, "16px");
});

check("repeated creation keeps every new card on top and clear of the others", function () {
  const second = env.notes.add("epsilon");
  const cards = env.cards();
  assert.strictEqual(cards.length, 5);
  assert.strictEqual(cards[0].key, String(second), "the newest card is first");
  assert.ok(cards[0].z > cards[1].z, "the newest card is the topmost");
  assert.ok(cards[1].z > cards[2].z, "the previous new card stays above the saved cards");
  const boxes = cards.map(rect);
  boxes.forEach(function (box, i) {
    assert.ok(box.x + CARD_W <= BOARD_W, "card " + i + " fits the board");
    boxes.forEach(function (other, j) {
      if (i >= j) return;
      // The seeded pair intentionally shares coordinates; new cards must clear everything.
      if (i > 1 && j > 1) return;
      assert.ok(!overlaps(box, other), "cards " + i + " and " + j + " do not overlap");
    });
  });
  const stored = env.record();
  seed.forEach(function (before) {
    assert.deepStrictEqual(stored.find(function (note) { return note.ts === before.ts; }), before,
      "note " + before.ts + " survives repeated creation untouched");
  });
});

check("list view drops the absolute placement without losing notes", function () {
  env.window.GBNotesView = { isList: function () { return true; } };
  env.notes.render();
  assert.strictEqual(env.board.style.position, "", "the board stops being a positioning context");
  assert.ok(env.board.innerHTML.indexOf("position:absolute") === -1, "no card is absolutely placed");
  assert.strictEqual(env.cards().length, 5, "every note still renders");
  env.window.GBNotesView = { isList: function () { return false; } };
  env.notes.render();
  assert.ok(env.board.innerHTML.indexOf("position:absolute") > -1, "board view restores placement");
});

check("the saved pair snapshot is still the fixture that was seeded", function () {
  assert.deepStrictEqual(seed, firstSnapshot, "the fixture itself was not mutated");
});

console.log((process.exitCode ? "FAILED " : "OK ") + checks + " checks");
