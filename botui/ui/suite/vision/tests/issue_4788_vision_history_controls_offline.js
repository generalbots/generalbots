#!/usr/bin/env node
"use strict";

// #4788 — exercise the history controller as well as the evidence renderer.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const { setImmediate: settle } = require("node:timers/promises");

function control() {
  return {
    handlers: {},
    addEventListener(type, handler) { this.handlers[type] = handler; },
    contains() { return false; },
    querySelector() { return null; }
  };
}

async function testHistory() {
  const historyList = control();
  const search = control();
  const resultsBody = control();
  const nodes = { historyList, visionHistorySearch: search, resultsBody };
  const run = { id: "run-1", kind: "ocr", status: "completed",
    parameters: { filename: "Receipt.png" } };
  const requests = [];
  const context = vm.createContext({
    document: {
      getElementById(id) { return nodes[id] || null; },
      querySelectorAll() { return []; }
    },
    async fetch(url) {
      requests.push(url);
      const items = [null, { id: " ", filename: "ghost.png" },
        { id: ["run-1"], filename: "ghost.png" }, run];
      return { ok: true, json: async () => url === "/api/vision/history" ? { items } : run };
    }
  });
  context.window = context;
  for (const file of ["../modules/21_vision_evidence.js", "../vision.js"]) {
    vm.runInContext(fs.readFileSync(require.resolve(file), "utf8"), context, { filename: file });
  }
  await settle();
  assert.match(historyList.innerHTML, /data-review-id="run-1"/);
  search.value = "ghost";
  search.handlers.input();
  assert.match(historyList.innerHTML, /No results found/);
  search.value = "receipt";
  search.handlers.input();
  assert.match(historyList.innerHTML, /Receipt.png/);
  const row = { getAttribute() { return "run-1"; } };
  historyList.handlers.click({ target: { closest() { return row; } } });
  await settle();
  assert.deepEqual(requests, ["/api/vision/history", "/api/vision/history/run-1"]);
  assert.match(historyList.innerHTML, /aria-pressed="true"/);
  assert.match(resultsBody.innerHTML, /run-1/);
}

testHistory().then(() => console.log("Vision history search and reopen: PASS"));
