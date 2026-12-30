"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../ui/suite/notes/notes.js"),
  "utf8",
);

async function openWithResponse(status) {
  const storage = { "gb-sticky-notes": JSON.stringify([{ ts: 1, text: "local-only" }]) };
  const window = {};
  const context = vm.createContext({
    window,
    localStorage: {
      getItem: key => storage[key] ?? null,
      setItem: (key, value) => { storage[key] = value; },
    },
    document: {
      readyState: "loading",
      addEventListener() {},
      getElementById() { return null; },
      querySelector() { return null; },
    },
    fetch: async () => ({
      ok: false,
      status,
      json: async () => ({ code: "notes_unauthorized" }),
    }),
    setTimeout,
    clearTimeout,
    console,
  });
  vm.runInContext(source, context, { filename: "notes.js" });
  await window.GBNotes.sync();
  return window.GBNotes;
}

(async () => {
  for (const status of [401, 403]) {
    const notes = await openWithResponse(status);
    assert.equal(notes.list().length, 0, `${status} must not expose local notes`);
    assert.equal(notes.add("draft"), null, `${status} must not create locally`);
  }
  console.log("issue_4660_notes_authority: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});

{
  const cache = new Map();
  const window = {
    GBNotes: { keyOf: note => note.id },
    GBNotesCore: { cache: {
      getItem: key => cache.get(key),
      setItem: (key, value) => cache.set(key, value),
    } },
  };
  const modulePath = path.join(__dirname, "../ui/suite/notes/modules/19_pin.js");
  const storage = new Map([["gb-notes-pinned", '["prior-account"]']]);
  vm.runInNewContext(fs.readFileSync(modulePath, "utf8"), {
    window,
    localStorage: { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) },
  });
  assert.equal(window.GBNotesPin.has("prior-account"), false);
  window.GBNotesPin.applyServer([{ id: "my-note", pinned: true }]);
  assert.equal(window.GBNotesPin.has("my-note"), true);
  assert.equal(storage.get("gb-notes-pinned"), '["prior-account"]');
  cache.clear();
  assert.equal(window.GBNotesPin.has("my-note"), false);
}
