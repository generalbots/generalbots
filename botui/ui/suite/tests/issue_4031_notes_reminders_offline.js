#!/usr/bin/env node
"use strict";

/*
 * #4031 — Sticky Notes personal reminders.
 *
 * Offline only: the real notes store, renderer, card actions and reminder
 * module run in a VM over a stub DOM. The regression covers the acceptance
 * journey: set a reminder on one of two identical notes, reopen after the due
 * instant, recover the overdue card exactly once, snooze, and clear/dismiss
 * without touching the note text.
 *
 * Run: node botui/ui/suite/tests/issue_4031_notes_reminders_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const BASE = path.join(ROOT, "botui/ui/suite/notes");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const SCRIPTS = [
  "notes.js",
  "modules/11_render.js",
  "modules/16_placement.js",
  "modules/12_actions.js",
  "modules/14_reminders.js",
  "modules/14b_reminder_editor.js",
];
const SEED = [
  { id: "n1", ts: 1700000001000, text: "Call the shift lead", color: "#fef3c7", role: "owner", mine: true },
  { id: "n2", ts: 1700000002000, text: "Call the shift lead", color: "#bfdbfe", role: "owner", mine: true },
];

function pad(value) { return (value < 10 ? "0" : "") + value; }
function timeLabel(value) {
  const date = value instanceof Date ? value : new Date(value);
  return pad(date.getHours()) + ":" + pad(date.getMinutes());
}

function makeElement(tag) {
  const el = {
    tagName: String(tag || "div").toUpperCase(),
    children: [],
    dataset: {},
    attributes: {},
    listeners: {},
    className: "",
    textContent: "",
    hidden: false,
    style: {},
    type: "",
    value: "",
    step: "",
    parentNode: null,
    focused: false,
    scrolled: false,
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
    scrollIntoView() { this.scrolled = true; },
    closest() { return null; },
  };
  Object.defineProperty(el, "innerHTML", {
    configurable: true,
    get() { return this._html || ""; },
    set(value) {
      this._html = String(value);
      this.children = [];
    },
  });
  return el;
}

function makeEditor(key) {
  const editor = makeElement("textarea");
  editor.dataset = { key: key };
  return editor;
}

function makeActionButton(dataset, html) {
  const button = makeElement("button");
  button.dataset = dataset;
  const label = /aria-label="([^"]*)"/.exec(html);
  if (label) button.setAttribute("aria-label", label[1]);
  return button;
}

function makeCard(html, key, ts, due) {
  const editor = makeEditor(key);
  const remind = makeActionButton({ remindKey: key }, html);
  const card = makeElement("div");
  card.attributes = {
    "data-key": key,
    "data-ts": String(ts),
    "data-remind-due": due ? "1" : undefined,
  };
  Object.keys(card.attributes).forEach((name) => {
    if (card.attributes[name] === undefined) delete card.attributes[name];
  });
  card.classList = { contains(name) { return name === "note-card"; } };
  remind.parentNode = card;
  card.editor = editor;
  card.remindButton = remind;
  card.querySelector = function (selector) {
    if (selector === "textarea[data-key]") return editor;
    if (selector === "[data-remind-key]") return remind;
    return null;
  };
  card.getBoundingClientRect = function () { return { left: 16, top: 16, width: 220, height: 140 }; };
  return card;
}

function makeBoard() {
  let cards = [];
  const board = makeElement("div");
  board.style = {};
  board.clientWidth = 1200;
  board.clientHeight = 600;
  board.scrollLeft = 0;
  board.scrollTop = 0;
  board.getBoundingClientRect = function () { return { left: 0, top: 0, width: 1200, height: 600 }; };
  board.querySelectorAll = function (selector) {
    if (selector === ".note-card") return cards;
    if (selector === "textarea[data-key]") return cards.map((card) => card.editor);
    if (selector === "[data-remind-key]") return cards.map((card) => card.remindButton);
    return [];
  };
  Object.defineProperty(board, "innerHTML", {
    get() { return this._html || ""; },
    set(value) {
      this._html = String(value);
      cards = [];
      let at = value.indexOf('<div class="note-card"');
      while (at > -1) {
        const next = value.indexOf('<div class="note-card"', at + 1);
        const html = value.slice(at, next === -1 ? value.length : next);
        const head = /data-key="([^"]*)" data-ts="([^"]*)" data-z="([^"]*)"/.exec(html);
        if (head) cards.push(makeCard(html, head[1], head[2], html.indexOf('data-remind-due="1"') > -1));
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

function buildEnv(store) {
  const dom = makeBoard();
  const board = dom.board;
  const banner = makeElement("div");
  banner.hidden = true;
  const bannerTitle = makeElement("p");
  const bannerItems = makeElement("ul");
  const status = makeElement("span");
  status.hidden = true;
  const notesCount = makeElement("span");
  const notesAdd = makeElement("button");
  const nodes = {
    notesBoard: board,
    notesCount: notesCount,
    notesAdd: notesAdd,
    notesReminderBanner: banner,
    notesReminderTitle: bannerTitle,
    notesReminderItems: bannerItems,
    notesReminderStatus: status,
    notesAddStatus: makeElement("span"),
    "gb-notes": makeElement("div"),
  };
  const docListeners = {};
  const winListeners = {};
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
  const sandbox = {
    console, Math, String, Number, JSON, Date, isFinite, setTimeout, clearTimeout,
    document,
    localStorage: storage,
    sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    addEventListener(type, fn) { (winListeners[type] = winListeners[type] || []).push(fn); },
    gbStoreGet(key, fallback) {
      const raw = store[key];
      if (raw == null) return fallback;
      try { return JSON.parse(raw); } catch (err) { return fallback; }
    },
    gbFormatDateTime(value) { return timeLabel(value); },
    gbT(key, fallback) { return fallback === undefined ? key : fallback; },
    fetch() {
      return Promise.resolve({
        ok: true,
        json() { return Promise.resolve({ notes: SEED }); },
      });
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  SCRIPTS.forEach((file) => {
    const full = path.join(BASE, file);
    vm.runInContext(fs.readFileSync(full, "utf8"), sandbox, { filename: full });
  });
  (docListeners.DOMContentLoaded || []).slice().forEach((fn) => fn());
  return {
    sandbox: sandbox,
    notes: sandbox.GBNotes,
    reminders: sandbox.GBNotesReminders,
    storage: storage,
    board: board,
    banner: banner,
    bannerTitle: bannerTitle,
    bannerItems: bannerItems,
    status: status,
    cards() { return dom.cards(); },
    winListeners: winListeners,
  };
}

let checks = 0;
async function check(name, fn) {
  try {
    await fn();
    checks += 1;
    console.log("[PASS] " + name);
  } catch (err) {
    console.log("[FAIL] " + name + " :: " + err.message);
    process.exitCode = 1;
  }
}

const mapOf = (store) => JSON.parse(store["gb-sticky-notes-reminders"] || "{}");

(async () => {
  const NOW = Date.now();
  const DUE = NOW + 60 * 60 * 1000;
  const BEFORE = DUE - 60 * 1000;
  const AFTER = DUE + 10 * 60 * 1000;
  const store = {};
  const env = buildEnv(store);
  await env.notes.sync();

  await check("two identical notes render and only the chosen one has a reminder", function () {
    assert.strictEqual(env.cards().length, 2, "both fixture notes render");
    assert.strictEqual(env.reminders.entry("n1"), null, "the first note starts without a reminder");
    assert.strictEqual(env.reminders.set("n2", DUE), true, "a reminder is accepted for the second note");
    const saved = env.reminders.entry("n2");
    assert.ok(saved, "the reminder is persisted");
    assert.strictEqual(saved.dueAtMs, DUE, "the due instant is stored as an absolute instant");
    assert.strictEqual(saved.status, "scheduled", "the reminder is scheduled");
    assert.strictEqual(saved.tzOffsetMin, -new Date(DUE).getTimezoneOffset(),
      "the time zone it was set in is stored");
    assert.strictEqual(typeof saved.tzName, "string", "the zone name is stored");
    assert.strictEqual(env.reminders.entry("n1"), null, "the first note stays without a reminder");
    assert.deepStrictEqual(Object.keys(mapOf(store)), ["n2"], "exactly one personal reminder exists");
  });

  await check("before the due instant nothing is overdue and the banner stays hidden", function () {
    assert.strictEqual(env.reminders.overdue(BEFORE).length, 0, "no early occurrence");
    env.reminders.reconcile(BEFORE);
    assert.strictEqual(env.banner.hidden, true, "the overdue banner is hidden");
    assert.strictEqual(env.bannerItems.children.length, 0, "the overdue list is empty");
  });

  // Reopen: a fresh page over the same browser storage, after the due instant.
  const reopened = buildEnv(store);
  await reopened.notes.sync();

  await check("reopening after the due instant lists the correct card exactly once", function () {
    const list = reopened.reminders.reconcile(AFTER);
    assert.strictEqual(list.length, 1, "one overdue occurrence");
    assert.strictEqual(list[0].key, "n2", "the overdue list points at the second note");
    assert.strictEqual(list[0].note.text, "Call the shift lead", "the occurrence carries the real note");
    assert.strictEqual(reopened.reminders.reconcile(AFTER).length, 1, "a repeated reconcile does not duplicate");
    assert.strictEqual(reopened.reminders.refreshBanner(AFTER).length, 1, "a redraw does not duplicate");
    assert.strictEqual(reopened.banner.hidden, false, "the overdue banner is shown");
    assert.strictEqual(reopened.bannerItems.children.length, 1, "the banner renders one row");
    assert.strictEqual(reopened.bannerItems.children[0].getAttribute("data-reminder-key"), "n2",
      "the banner row points at the second note");
    const cards = reopened.cards();
    const second = cards.filter((card) => card.getAttribute("data-key") === "n2")[0];
    const first = cards.filter((card) => card.getAttribute("data-key") === "n1")[0];
    assert.strictEqual(second.getAttribute("data-remind-due"), "1", "the due card is marked on the board");
    assert.strictEqual(first.getAttribute("data-remind-due"), null, "the other card is not marked");
    assert.strictEqual(cards.length, 2, "reopening never creates a duplicate note");
  });

  await check("a ten-minute snooze reschedules the same occurrence", function () {
    assert.strictEqual(reopened.reminders.snooze("n2", reopened.reminders.snoozeMs, AFTER), true);
    assert.strictEqual(reopened.reminders.overdue(AFTER + 60 * 1000).length, 0, "still snoozed one minute later");
    const list = reopened.reminders.overdue(AFTER + 10 * 60 * 1000);
    assert.strictEqual(list.length, 1, "the reminder resurfaces at 15:20");
    assert.strictEqual(list[0].key, "n2", "the same card resurfaces");
    assert.strictEqual(reopened.reminders.entry("n2").dueAtMs, AFTER + 10 * 60 * 1000,
      "the snooze keeps one entry, not a second one");
  });

  await check("Clear removes the reminder and leaves the note untouched", function () {
    reopened.reminders.reconcile(AFTER + 10 * 60 * 1000);
    const row = reopened.bannerItems.children[0];
    const clearButton = row.children.filter(
      (child) => child.getAttribute("data-reminder-action") === "clear")[0];
    assert.ok(clearButton, "the overdue row offers Clear");
    clearButton.fire("click");
    assert.deepStrictEqual(Object.keys(mapOf(store)), [], "the personal reminder is gone");
    assert.strictEqual(reopened.reminders.overdue(AFTER + 10 * 60 * 1000).length, 0, "nothing remains overdue");
    assert.strictEqual(reopened.banner.hidden, true, "the banner hides again");
    const note = reopened.notes.list().filter((item) => item.id === "n2")[0];
    assert.ok(note, "the note itself still exists");
    assert.strictEqual(note.text, "Call the shift lead", "the note text is preserved");
  });

  await check("the card editor saves a localized date and time through the personal store", function () {
    const cards = reopened.cards();
    const card = cards.filter((item) => item.getAttribute("data-key") === "n2")[0];
    const editor = reopened.sandbox.GBNotesReminderEditor;
    assert.ok(editor && typeof editor.open === "function", "the reminder editor module is loaded");
    const panel = editor.open(card.remindButton);
    assert.ok(panel, "the Remind me action opens a panel on the card");
    assert.strictEqual(card.children.indexOf(panel) > -1, true, "the panel is attached to the chosen card");
    const input = panel.children[0].children[0];
    const save = panel.children[1].children[0];
    const minute = Math.floor(DUE / 60000) * 60000;
    input.value = editor.inputValue(minute);
    save.fire("click");
    const saved = reopened.reminders.entry("n2");
    assert.ok(saved, "Save stores the reminder");
    assert.strictEqual(saved.dueAtMs, minute, "the input date/time is parsed in local time");
    assert.strictEqual(reopened.reminders.entry("n1"), null, "the other note is untouched");
    assert.strictEqual(panel.parentNode, null, "the panel closes after saving");
    assert.strictEqual(reopened.reminders.clear("n2"), true, "cleanup");
  });

  await check("Recover brings the right card forward and clears the occurrence", function () {
    assert.strictEqual(reopened.reminders.set("n2", DUE), true);
    reopened.reminders.reconcile(AFTER);
    const row = reopened.bannerItems.children[0];
    const recoverButton = row.children.filter(
      (child) => child.getAttribute("data-reminder-action") === "recover")[0];
    assert.ok(recoverButton, "the overdue row offers Recover");
    recoverButton.fire("click");
    assert.strictEqual(reopened.reminders.entry("n2"), null, "the occurrence is cleared");
    assert.strictEqual(reopened.reminders.overdue(AFTER).length, 0, "it is not listed again");
    const card = reopened.cards().filter((item) => item.getAttribute("data-key") === "n2")[0];
    assert.strictEqual(card.editor.focused, true, "recover focuses the correct card");
  });

  await check("Dismiss clears the occurrence and keeps the note intact", function () {
    assert.strictEqual(reopened.reminders.set("n2", DUE), true);
    reopened.reminders.reconcile(AFTER);
    assert.strictEqual(reopened.reminders.dismiss("n2"), true);
    assert.strictEqual(reopened.reminders.entry("n2"), null, "the reminder is dismissed");
    assert.deepStrictEqual(Object.keys(mapOf(store)), [], "no stale reminder is stored");
    assert.ok(reopened.notes.list().some((item) => item.id === "n2" && item.text === "Call the shift lead"),
      "dismissing never deletes the note");
    assert.strictEqual(reopened.reminders.overdue(AFTER).length, 0, "dismissing never resurfaces");
  });

  await check("a failed preference write is reported and leaves no phantom reminder", function () {
    const failedStore = {};
    const failed = buildEnv(failedStore);
    return failed.notes.sync().then(function () {
      failed.storage.fail(true);
      assert.strictEqual(failed.reminders.set("n2", DUE), false, "the write reports failure");
      assert.strictEqual(failed.reminders.entry("n2"), null, "nothing is stored");
      assert.strictEqual(mapOf(failedStore)["n2"], undefined, "no phantom entry exists");
      assert.ok(String(failed.status.textContent).indexOf("Could not save") === 0,
        "the failure is announced: " + failed.status.textContent);
      failed.storage.fail(false);
    });
  });

  await check("a removed note never leaves a phantom reminder on the next visit", function () {
    const prunedStore = {};
    const pruned = buildEnv(prunedStore);
    return pruned.notes.sync().then(function () {
      assert.strictEqual(pruned.reminders.set("n2", DUE), true);
      prunedStore["gb-sticky-notes-reminders"] = JSON.stringify(
        Object.assign(mapOf(prunedStore), { gone: { dueAtMs: DUE, status: "scheduled" } }));
      pruned.reminders.reconcile(BEFORE);
      assert.deepStrictEqual(Object.keys(mapOf(prunedStore)), ["n2"], "unknown note keys are pruned");
      assert.strictEqual(pruned.reminders.entry("gone"), null, "the stale entry is not readable");
    });
  });

  await check("every reminder key exists in all ten locale catalogs", function () {
    const keys = [
      "notes-remind-me", "notes-reminder-edit", "notes-reminder-set", "notes-reminder-due",
      "notes-reminder-save", "notes-reminder-snooze", "notes-reminder-dismiss", "notes-reminder-clear",
      "notes-reminder-invalid", "notes-reminder-failed", "notes-reminder-limits",
      "notes-reminder-banner", "notes-reminder-item", "notes-reminder-untitled",
      "notes-reminder-recover", "notes-reminder-recovered", "notes-reminder-dismissed",
      "notes-reminder-cleared", "notes-reminder-snoozed",
    ];
    const withTime = ["notes-reminder-set", "notes-reminder-due", "notes-reminder-snoozed"];
    LOCALES.forEach((locale) => {
      const lines = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, "apps.ftl"), "utf8").split("\n");
      keys.forEach((key) => {
        const line = lines.filter((entry) => entry.indexOf(key + " = ") === 0)[0] || "";
        assert.ok(line, locale + " is missing " + key);
        if (withTime.indexOf(key) > -1) {
          assert.ok(line.indexOf("{time}") > 0, locale + " " + key + " must accept the time placeholder");
        }
      });
      const item = lines.filter((entry) => entry.indexOf("notes-reminder-item = ") === 0)[0] || "";
      assert.ok(item.indexOf("{title}") > 0, locale + " notes-reminder-item must accept the note title");
    });
  });

  await new Promise((resolve) => setTimeout(resolve, 20));
  console.log((process.exitCode ? "FAILED " : "OK ") + checks + " checks");
  process.exit(process.exitCode || 0);
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
