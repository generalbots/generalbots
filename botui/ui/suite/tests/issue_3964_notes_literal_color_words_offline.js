#!/usr/bin/env node
"use strict";

/*
 * #3964 — Sticky Notes keep literal color words created by a command.
 *
 * Bug: notes.add() scanned the note body for an English color word, stripped
 * it and used it as the card color; the command delta handler dropped the
 * explicit color field and sent only the text. "Order blue folders for Friday"
 * became "Order folders for Friday" and got a blue card.
 *
 * This regression drives the real notes.js store and the real delta handler
 * in a VM over a fake DOM and local store. The body must survive byte for byte
 * and color must arrive only through the separate field.
 *
 * Run: node botui/ui/suite/tests/issue_3964_notes_literal_color_words_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const NOTES = path.join(__dirname, "..", "notes", "notes.js");
const DELTA = path.join(__dirname, "..", "notes", "modules", "13_delta.js");

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function makeStorage() {
  const values = {};
  return {
    getItem(key) {
      return Object.prototype.hasOwnProperty.call(values, key) ? values[key] : null;
    },
    setItem(key, value) { values[key] = String(value); },
    removeItem(key) { delete values[key]; },
    dump() { return values; },
  };
}

function makeEnv() {
  const storage = makeStorage();
  let deltaHandler = null;
  const sandbox = {
    console,
    JSON,
    Math,
    Date,
    Number,
    String,
    isFinite,
    setTimeout,
    clearTimeout,
    document: {
      readyState: "complete",
      hidden: false,
      addEventListener() {},
      getElementById() { return null; },
      querySelector() { return null; },
      querySelectorAll() { return []; },
      createElement() {
        return { style: {}, className: "", textContent: "", setAttribute() {}, appendChild() {} };
      },
    },
    localStorage: storage,
    sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    gbStoreGet(key, fallback) {
      const raw = storage.getItem(key);
      if (raw == null) return fallback;
      try { return JSON.parse(raw); } catch (error) { return fallback; }
    },
    gbFormatDateTime() { return "now"; },
    fetch() { return new Promise(function () {}); },
    GBDocDelta: {
      register(app, handler) {
        if (app === "notes") deltaHandler = handler;
      },
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(NOTES), sandbox, { filename: NOTES });
  vm.runInContext(read(DELTA), sandbox, { filename: DELTA });
  assert.strictEqual(typeof deltaHandler, "function", "the notes delta handler registers");
  return {
    notes: sandbox.GBNotes,
    colors: sandbox.GBNotesCore.colors,
    apply(payload) { deltaHandler(payload); },
    record() { return JSON.parse(storage.getItem("gb-sticky-notes") || "[]"); },
  };
}

let checks = 0;
function check(name, fn) {
  try {
    fn();
    checks += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    console.log("[FAIL] " + name + " :: " + error.message);
    process.exitCode = 1;
  }
}

const env = makeEnv();

check("a sentence with a color word keeps every word and respects explicit color", function () {
  env.notes.add("Order blue folders for Friday", "#fde68a");
  const note = env.record()[0];
  assert.strictEqual(note.text, "Order blue folders for Friday");
  assert.strictEqual(note.color, "#fde68a");
});

check("a one-word color note stays literal without an explicit color", function () {
  env.notes.add("blue");
  const note = env.record()[0];
  assert.strictEqual(note.text, "blue");
  assert.ok(env.colors.indexOf(note.color) !== -1, "the card gets a palette color");
});

check("a capitalized one-word color plus explicit named color", function () {
  env.notes.add("Green", "green");
  const note = env.record()[0];
  assert.strictEqual(note.text, "Green");
  assert.strictEqual(note.color, "#d9f99d");
});

check("multiline punctuation and spacing survive unchanged", function () {
  const body = "Red alert:\n  call Ana, then pay the blue invoice!";
  env.notes.add(body, "#fbcfe8");
  const note = env.record()[0];
  assert.strictEqual(note.text, body);
  assert.strictEqual(note.color, "#fbcfe8");
});

check("a command delta keeps the literal text and applies its color field", function () {
  env.apply({
    v: 1,
    app: "notes",
    ops: [{ op: "add_note", id: "cmd-1", text: "Order blue folders for Friday", color: "amber" }],
  });
  const note = env.record()[0];
  assert.strictEqual(note.text, "Order blue folders for Friday");
  assert.strictEqual(note.color, "#fde68a");
});

check("a command delta without a color does not turn a color word into color", function () {
  env.apply({
    v: 1,
    app: "notes",
    ops: [{ op: "add_note", id: "cmd-2", text: "Pay red invoice" }],
  });
  const note = env.record()[0];
  assert.strictEqual(note.text, "Pay red invoice");
  assert.ok(env.colors.indexOf(note.color) !== -1, "the card gets a palette color");
});

if (process.exitCode) {
  console.log("FAILED " + checks + " checks passed");
} else {
  console.log("OK " + checks + " checks passed");
}
