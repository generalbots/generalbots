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
