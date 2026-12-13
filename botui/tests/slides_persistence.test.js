"use strict";
const { test } = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");
const source = file => fs.readFileSync(path.join(__dirname, "../ui/suite/slides/modules", file), "utf8");

function harness(fetch) {
  const handlers = {};
  const title = { value: "Q1", addEventListener() {} };
  const status = {};
  const button = { addEventListener(event, fn) { handlers[event] = fn; } };
  const root = {
    isConnected: true, dataset: {}, addEventListener() {},
    querySelector(selector) {
      return { "#presTitle": title, "#saveStatus": status, "#slidesSaveBtn": button }[selector];
    }
  };
  const document = { getElementById: () => root, readyState: "loading" };
  const window = {
    addEventListener() {}, getSlidesPresentationId: () => "a", __SLIDES_PRESENTATION_ID: "a"
  };
  const context = { window, document, fetch };
  vm.runInNewContext(source("01_persistence.js"), context);
  return { window, root, title, status, handlers, context };
}

test("first edit creates a blank deck and serializes style, text, then explicit Save", async () => {
  const calls = [];
  const app = harness(async (url, options) => {
    calls.push([url, JSON.parse(options.body)]);
    return { ok: true, json: async () => ({ id: "a", success: true }) };
  });
  app.root.dataset.newDeck = "a";
  const edit = data => app.window.gbSlidesWrite("/api/slides/element/update", {
    body: JSON.stringify({ presentation_id: "a", ...data })
  });
  await Promise.all([edit({ style: { font_weight: "bold" } }), edit({ text: "Title" }), app.handlers.click()]);
  assert.equal(calls[0][1].new_blank, true);
  assert.equal(calls[1][1].style.font_weight, "bold");
  assert.equal(calls[2][1].text, "Title");
  assert.deepEqual(calls[3][1], { id: "a", name: "Q1", new_blank: false });
  assert.equal(app.status.textContent, "Saved");
});

test("failed style request never displays Saved", async () => {
  const app = harness(async () => ({ ok: false, status: 403 }));
  await assert.rejects(app.window.gbSlidesWrite("/api/slides/element/update", {
    body: JSON.stringify({ presentation_id: "a" })
  }), /403/);
  assert.equal(await app.handlers.click(), false);
  assert.match(app.status.textContent, /failed/);
});

test("failed open keeps the previous title and save target", async () => {
  const app = harness(async () => ({ ok: false, status: 403 }));
  vm.runInNewContext(source("99_init.js"), app.context);
  await app.context.loadDeckById("b");
  assert.equal(app.window.__SLIDES_PRESENTATION_ID, "a");
  assert.equal(app.title.value, "Q1");
  assert.match(app.status.textContent, /access/);
});
