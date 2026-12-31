#!/usr/bin/env node
"use strict";

/* #4785 — deep links use installed routes when product catalog filters tiles. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const base = path.join(__dirname, "../js/window-manager");
const startMenu = fs.readFileSync(path.join(base, "05_start_menu.js"), "utf8");
const deepLinks = fs.readFileSync(path.join(base, "06_deeplinks.js"), "utf8");
const registry = fs.readFileSync(path.join(base, "01_registry.js"), "utf8");

const marker = "  function resolveLaunchApp(id) {";
const start = startMenu.indexOf(marker);
const end = startMenu.indexOf("  WM.resolveLaunchApp = resolveLaunchApp;", start);
assert.ok(start >= 0 && end > start, "shared deep-link route resolver exists");
const context = {
  window: {
    APPS_REGISTRY: [{ id: "chat", hxGet: "/suite/partials/chat.html" }],
    __GBWindowManager: {
      APPS_REGISTRY: [
        { id: "chat", hxGet: "/suite/partials/chat.html" },
        { id: "translation", hxGet: "/suite/translation/translation.html" },
      ],
    },
  },
  WM: null,
};
context.WM = context.window.__GBWindowManager;
vm.runInNewContext(startMenu.slice(start, end) + "\nthis.result = resolveLaunchApp('translation');", context);
assert.equal(context.result.hxGet, "/suite/translation/translation.html",
  "resolver finds Translation's installed route after product filtering");

assert.match(deepLinks, /WM\.resolveLaunchApp\s*\?\s*WM\.resolveLaunchApp\(appId\)/,
  "deep-link window creation uses the shared installed-route resolver");
assert.match(registry, /\{ id: "translation",[^\n]+hxGet: "\/suite\/translation\/translation\.html"/,
  "Translation route remains in the built-in registry");
assert.doesNotMatch(registry, /ALWAYS_EMBEDDED_APP_IDS/,
  "deep-link resolution does not override product availability");

console.log("issue 4785 Translation deep-link catalog: PASS");
