"use strict";

const { test } = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const tick = () => new Promise(resolve => setImmediate(resolve));
const pins = "gb-notes-pinned";
const groups = "gb-sticky-notes-groups";
const reminders = "gb-sticky-notes-reminders";
const list = "gb-sticky-notes-list";
const visible = [{ id: "a", mine: true }, { id: "b", role: "viewer" }];

function browser(storage = {}) {
  const status = {};
  const window = {};
  const context = vm.createContext({
    window, clearTimeout, setTimeout,
    localStorage: {
      getItem: key => storage[key] ?? null,
      setItem: (key, value) => { storage[key] = value; },
    },
    document: {
      readyState: "loading",
      addEventListener() {},
      getElementById: key => key === "notesPreferencesStatus" ? status : null,
    },
  });
  function script(name) {
    const file = path.join(__dirname, "../ui/suite/notes", name + ".js");
    vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
  }
  script("modules/09_preferences");
  return { prefs: window.GBNotesPreferences, status, window, context, script };
}

function fixture() {
  let saved = { revision: 0, scope: "sample", board: {} };
  async function api(url, options) {
    assert.equal(url, "/api/notes/preferences");
    if (!options) return structuredClone(saved);
    assert.equal(options.method, "POST");
    const incoming = JSON.parse(options.body);
    assert.equal(incoming.scope, saved.scope);
    if (incoming.revision !== saved.revision) throw new Error("HTTP 409");
    saved = { ...incoming, revision: saved.revision + 1 };
    return { revision: saved.revision };
  }
  return { api, get saved() { return saved; } };
}

test("migration imports visible memberships, reminders, pins and view only once", async () => {
  const db = fixture();
  const legacy = {
    [pins]: '["a","private"]',
    [groups]: JSON.stringify({
      groups: [{ id: "one", name: "📅" }, { id: "two", name: "🔒" }],
      members: { a: "one", private: "two" }, selected: "two",
    }),
    [reminders]: JSON.stringify({
      a: { dueAtMs: 2051222400000, status: "scheduled" }, private: { dueAtMs: 1 },
    }),
    [list]: "1",
  };
  await browser(legacy).prefs.load(db.api, visible);
  assert.deepEqual(db.saved.board, {
    pins: ["a"], list: true,
    groups: { groups: [{ id: "one", name: "📅" }], members: { a: "one" }, selected: "all" },
    reminders: { a: { dueAtMs: 2051222400000, status: "scheduled" } },
  });
  const second = browser({ [list]: "0" });
  await second.prefs.load(db.api, visible);
  assert.equal(second.prefs.getItem(list), "1");
  assert.equal(db.saved.revision, 1);
  second.prefs.forget("a");
  await tick();
  assert.deepEqual(db.saved.board.pins, []);
  assert.deepEqual(db.saved.board.groups.members, {});
  assert.deepEqual(db.saved.board.reminders, {});
});

test("rapid saves serialize and a stale tab cannot replace newer changes", async () => {
  const db = fixture();
  const first = browser();
  const stale = browser();
  await Promise.all([first.prefs.load(db.api, visible), stale.prefs.load(db.api, visible)]);
  first.prefs.setItem(list, "1");
  first.prefs.setItem(pins, '["b"]');
  await tick();
  assert.equal(db.saved.revision, 2);
  stale.prefs.setItem(pins, '["a"]');
  await tick();
  assert.match(stale.status.textContent, /changed elsewhere/);
  assert.deepEqual(db.saved.board, { list: true, pins: ["b"] });
  assert.throws(() => stale.prefs.setItem(list, "0"));
});

test("denied preferences do not silently fall back to another local profile", async () => {
  const { prefs, status } = browser({ [pins]: '["a"]' });
  await prefs.load(async () => { throw new Error("HTTP 403"); }, visible);
  assert.equal(prefs.getItem(pins), null);
  assert.throws(() => prefs.setItem(list, "1"));
  assert.match(status.textContent, /Access denied/);
});

test("editable cards cycle colors and persist text, position and undo, viewers cannot mutate", async () => {
  const db = fixture();
  const rows = visible.map(n => ({ ...n, color: "#fef3c7", text: "", x: 12, y: 12 }));
  const { context, script, window } = browser();
  const changes = [];
  window.GBNotesRecover = { record: entry => changes.push(entry) };
  context.fetch = async (url, options) => {
    if (url === "/api/notes/preferences") return { ok: true, json: () => db.api(url, options) };
    if (url === "/api/notes") return { ok: true, json: () => ({ notes: structuredClone(rows) }) };
    assert.equal(url, "/api/notes/a");
    assert.equal(options.method, "PATCH");
    Object.assign(rows[0], JSON.parse(options.body));
    return { ok: true, json: () => ({ ok: true }) };
  };
  script("notes");
  const notes = window.GBNotes;
  await notes.sync();
  assert.equal(await notes.recolor("b"), false);
  assert.equal(notes.move("b", 2, 2), false);
  assert.equal(notes.patch("b", "denied"), false);
  assert.equal(notes.remove("b"), false);
  assert.equal(notes.textChanged("a", "draft"), true);
  assert.equal(await notes.recolor("a"), true);
  assert.equal(notes.list()[0].text, "draft");
  notes.flushText("a");
  assert.equal(changes[0].before, "");
  notes.patch("a", changes[0].before);
  notes.move("a", 45, 100);
  await notes.sync();
  assert.equal(notes.list()[0].color, "#fde68a");
  assert.equal(notes.list()[0].text, "");
  assert.equal(notes.list()[0].x, 45);
  assert.equal(notes.list()[0].y, 100);
});

test("the real group, pin and reminder controls round-trip across browser profiles", async () => {
  const db = fixture();
  async function open() {
    const { window, script, prefs } = browser();
    window.GBNotes = { list: () => visible, keyOf: n => n.id, render() {} };
    await prefs.load(db.api, visible);
    script("modules/18_groups");
    script("modules/19_pin");
    script("modules/14_reminders");
    return window;
  }
  const first = await open();
  const group = first.GBNotesGroups.create("📅");
  assert.ok(first.GBNotesGroups.move("a", group.id));
  assert.ok(first.GBNotesPin.toggle("a"));
  assert.equal(first.GBNotesReminders.set("a", -1), false);
  assert.ok(first.GBNotesReminders.set("a", 2051222400000));
  await tick();
  const second = await open();
  assert.equal(second.GBNotesGroups.groupOf("a"), group.id);
  assert.equal(second.GBNotesPin.has("a"), true);
  assert.equal(second.GBNotesReminders.entry("a").dueAtMs, 2051222400000);
});

test("denied list never shows local notes or enables a create", async () => {
  const { window, script, context, status } = browser();
  context.gbStoreGet = () => [{ text: "private" }];
  context.fetch = async () => ({ ok: false, status: 403 });
  script("notes");
  await window.GBNotes.sync();
  assert.equal(window.GBNotes.list().length, 0);
  assert.equal(window.GBNotes.add("draft"), null);
  assert.match(status.textContent, /Access denied/);
});

test("deleting the last card clears its text before the shared empty state appends", () => {
    const { window, script } = browser();
    const board = { style: {}, innerHTML: "deleted card" };
    let refreshed = 0;
    window.GBNotes = { list: () => [] };
    window.GBNotesCore = { board: () => board };
    window.GBNotesGroups = { filter: items => items, refresh: () => refreshed++ };
    window.gbStates = { empty: node => { node.innerHTML += "empty"; } };
    script("modules/11_render");
    window.GBNotesRender.draw();
    assert.equal(board.innerHTML, "empty");
    assert.equal(refreshed, 1);
});
