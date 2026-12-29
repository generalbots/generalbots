#!/usr/bin/env node
"use strict";

/* #4777 — catalog presentation fields cannot inject markup or CSS. */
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
        return Promise.resolve({ ok: true, json: () => Promise.resolve({ apps: [
          {
            id: "safe", title: "Safe", category: "system", url: "/suite/safe.html",
            enabled: true, compiled: true, available: true, color: "#123abc",
            icon: '<path d="M1 2"/>',
          },
          {
            id: "unsafe", title: "Unsafe", category: "system", url: "/suite/unsafe.html",
            enabled: true, compiled: true, available: true,
            color: 'red; background:url("//attacker.example")',
            icon: '<script>alert(1)</script><path d="M3 4"/>',
          },
        ] }) });
      }
      if (url === "/api/apps/install/stats") {
        return Promise.resolve({ json: () => Promise.resolve({ installs: {} }) });
      }
      if (url === "/api/apps/pin") return Promise.resolve(Response.json({ok:true, installed:[], pinned:[]}));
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
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/store-search.js", "utf8"), context);
  vm.runInNewContext(fs.readFileSync("botui/ui/suite/store/store.js", "utf8"), context);

  context.window.GBAppStore.loadCatalog();
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));

  assert.match(grid.innerHTML, /#123abc/);
  assert.match(grid.innerHTML, /<path d="M1 2"\/>/);
  assert.match(grid.innerHTML, /color:var\(--id-accent\)/);
  assert.doesNotMatch(grid.innerHTML, /<script|attacker\.example|background:url/);
  console.log("issue 4777 Store catalog presentation safety: PASS");
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
