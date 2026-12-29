"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

async function main() {
  let installs = 7;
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
        return Promise.resolve({ json: () => Promise.resolve({ installs: { chat: installs } }) });
      }
      if (url === "/api/apps/pin") return Promise.resolve(Response.json({ok:true, installed:[], pinned:[]}));
      throw new Error("Unexpected fetch: " + url);
    },
    window: {
      location: { href: "https://suite.example/suite/store/", origin: "https://suite.example" },
      gbT(_key, fallback) { return fallback; },
      localStorage: {
        getItem(key) {
          return key === "gb-installed-apps" ? "[\"chat\"]" : null;
        },
      },
    },
    document: {
      readyState: "loading",
      cookie: "",
      addEventListener() {},
      getElementById(id) { return id === "storeGrid" ? grid : null; },
    },
  };
  let pinCheckedObject = false;
  context.window.GBPinnedLauncher = {
    isPinned(item) {
      if (item && item.kind === "app" && item.appId === "chat") {
        pinCheckedObject = true;
        return true;
      }
      return false;
    },
    pinApp() {},
    unpinApp() {},
  };
  context.window.window = context.window;
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/openability.js", "utf8"), context);
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/store.js", "utf8"), context);
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/store-search.js", "utf8"), context);
  context.window.GBAppStore.loadCatalog();
  await new Promise((resolve) => setImmediate(resolve));
  assert.match(grid.innerHTML, /7 installs/);
  installs = 1;
  context.window.GBAppStore.loadCatalog();
  await new Promise((resolve) => setImmediate(resolve));
  assert.match(grid.innerHTML, />1 install</);
  assert.doesNotMatch(grid.innerHTML, /\{count\}/);
  assert.equal(pinCheckedObject, true);
  assert.match(grid.innerHTML, /aria-pressed="true"/);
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
