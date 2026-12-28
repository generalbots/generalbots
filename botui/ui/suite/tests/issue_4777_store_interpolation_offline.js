"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

async function main() {
  const grid = {
    innerHTML: "",
    querySelectorAll() { return []; },
  };
  const context = {
    URL,
    Promise,
    console,
    CustomEvent,
    fetch(url) {
      if (url === "/api/apps/catalog") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve({ apps: [{
          id: "chat", title: "Chat", category: "AI", url: "/suite/chat/index.html",
          enabled: true, compiled: true, available: true,
        }] }) });
      }
      if (url === "/api/apps/install/stats") {
        return Promise.resolve({ json: () => Promise.resolve({ installs: { chat: 7 } }) });
      }
      throw new Error("Unexpected fetch: " + url);
    },
    window: {
      location: { href: "https://suite.example/suite/store/", origin: "https://suite.example" },
      gbT(_key, fallback) { return fallback; },
      localStorage: { getItem() { return null; } },
    },
    document: {
      readyState: "loading",
      cookie: "",
      addEventListener() {},
      getElementById(id) { return id === "storeGrid" ? grid : null; },
    },
  };
  context.window.window = context.window;
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/openability.js", "utf8"), context);
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/store.js", "utf8"), context);
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/store-search.js", "utf8"), context);
  context.window.GBAppStore.loadCatalog();
  await new Promise((resolve) => setImmediate(resolve));
  assert.match(grid.innerHTML, /7 installs/);
  assert.doesNotMatch(grid.innerHTML, /\{count\}/);
  const matchHtml = context.window.GBStoreSearch.renderMatch(
    { id: "calendar" },
    { command: { label: "List events", name: "calendar.events.list", deep_link: null } },
    { openable: true },
    () => "",
  );
  assert.match(matchHtml, /Matched action: List events/);
  assert.doesNotMatch(matchHtml, /\{label\}/);
}

main().then(() => console.log("issue 4777 Store interpolation: PASS"));
