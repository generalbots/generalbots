"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const otherPins = [
  { kind: "widget", id: "chat" },
  { kind: "app", appId: "docs", title: "Docs" },
  { kind: "web", url: "https://example.org/", title: "Example" }
];
const storage = new Map([
  ["gb-installed-apps", '["chat"]'],
  ["gb-pinned-launcher", JSON.stringify(otherPins)]
]);
const requests = [];
const tick = () => new Promise(resolve => setImmediate(resolve));

async function loadStore(launcher) {
  const status = {};
  const pin = {
    dataset: { pinFor: "chat" },
    addEventListener(event, handler) { this[event] = handler; }
  };
  const grid = {
    querySelectorAll(selector) { return selector === "[data-pin-for]" ? [pin] : []; }
  };
  const context = vm.createContext({
    URL, console,
    window: {
      location: { href: "https://suite.example/suite/store/", origin: "https://suite.example" },
      GBPinnedLauncher: launcher,
      gbLogError() {},
      localStorage: {
        getItem(key) { return storage.get(key) ?? null; },
        setItem(key, value) { storage.set(key, value); }
      }
    },
    document: {
      readyState: "loading",
      addEventListener() {},
      getElementById(id) { return { storeGrid: grid, storeActionStatus: status }[id]; }
    },
    async fetch(url, options) {
      if (url === "/api/apps/catalog") return Response.json({ apps: [
        { id: "chat", title: "Chat", enabled: true, url: "/suite/chat/" }
      ] });
      if (url === "/api/apps/install/stats") return Response.json({ installs: {} });
      assert.equal(url, "/api/apps/pin");
      if (!options) return Response.json({ok:true, installed:["chat","unknown"], pinned:["chat","unknown"]});
      requests.push(JSON.parse(options.body));
      return Response.json({ ok: true, app_id: "chat" });
    }
  });
  for (const file of ["openability.js", "store.js"]) {
    vm.runInContext(fs.readFileSync(path.join(__dirname, "../store", file), "utf8"), context);
  }
  context.window.GBAppStore.loadCatalog();
  await tick();
  return {
    grid, status,
    async toggle() {
      pin.click({ stopPropagation() {} });
      await tick();
    }
  };
}

function launcherHasChat() {
  const context = {
    window: {},
    gbStoreGet(key, fallback) {
      return storage.has(key) ? JSON.parse(storage.get(key)) : fallback;
    }
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../js/pinned-launcher.js"), "utf8"), context);
  return context.window.GBPinnedLauncher.isPinned({ kind: "app", appId: "chat" });
}

async function main() {
  const first = await loadStore();
  assert.match(first.grid.innerHTML, /aria-pressed="false"/);
  await first.toggle();
  const pins = JSON.parse(storage.get("gb-pinned-launcher"));
  assert.equal(launcherHasChat(), true);
  assert.deepEqual(pins.slice(0, -1), otherPins);
  assert.equal(pins.at(-1).kind, "app");
  assert.equal(pins.at(-1).appId, "chat");

  const reloaded = await loadStore();
  assert.match(reloaded.grid.innerHTML, /aria-pressed="true"/);
  await reloaded.toggle();
  assert.equal(launcherHasChat(), false);
  assert.deepEqual(JSON.parse(storage.get("gb-pinned-launcher")), otherPins);
  assert.deepEqual(requests, [{ app_id: "chat", pinned: true }, { app_id: "chat", pinned: false }]);
  assert.match(reloaded.grid.innerHTML, /aria-pressed="false"/);

  const denied = await loadStore({ isPinned: () => false, pinApp: () => false });
  await denied.toggle();
  assert.match(denied.status.textContent, /could not pin/);

  storage.set("gb-pinned-launcher", "{}");
  const invalid = await loadStore();
  await invalid.toggle();
  assert.equal(storage.get("gb-pinned-launcher"), "{}");
  assert.match(invalid.status.textContent, /could not pin/);
  storage.clear();
  await loadStore();
  assert.deepEqual(JSON.parse(storage.get("gb-installed-apps")), ["chat"]);
  assert.equal(launcherHasChat(), true);
  storage.set("gb-installed-apps", "[]");
  await loadStore();
  assert.equal(storage.get("gb-installed-apps"), "[]");
  console.log("issue 4777 Store launcher pins: PASS");
}

main().catch(error => { console.error(error); process.exitCode = 1; });
