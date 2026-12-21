#!/usr/bin/env node
"use strict";

/*
 * #4554 — Desktop Chat Assistant workshop exposes Browser Plugin · Free AI
 * alongside direct Free model, discovers the paired extension's enabled
 * models, and applies the selected model through the chat preference while
 * keeping credentials out of Chat.
 * Run: node botui/ui/suite/tests/issue_4554_chat_workshop_browser_plugin_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const workshop = read("botui/ui/suite/chat/assistant-parity/01_workshop.js");
const init = read("botui/ui/suite/chat/assistant-parity/99_init.js");

assert.match(workshop, /var MODES = \["acp", "local", "own_key", "free", "browser_plugin"\];/);
assert.match(workshop, /browser_plugin: \["chat-parity-where-browser", "Browser Plugin · Free AI"\]/);
assert.match(workshop, /browser_plugin: \["chat-parity-sub-browser", "Paired browser extension"\]/);
assert.match(workshop, /function browserPluginCard\(data\)/);
assert.match(workshop, /function bindBrowserPlugin\(root, data\)/);
assert.match(workshop, /postJson\("\/api\/ai-accounts\/free\/status", \{\}\)/);
assert.match(workshop, /getJson\("\/api\/ai-accounts\/free\/models"\)/);
assert.match(workshop, /chat-parity-browser-unpaired/);
assert.match(workshop, /chat-parity-browser-no-models/);
assert.match(workshop, /data-gb-parity-open-ai-accounts/);
assert.match(workshop, /data-gb-browser-model/);
assert.match(workshop, /id !== "auto" \? "sub:free\/" \+ id : "sub:free"/);
assert.match(workshop, /localStorage\.setItem\("gb-model-preference", value\)/);
assert.match(workshop, /picker\.value = value/);
assert.match(workshop, /dispatchEvent\(new Event\("change"/);
assert.match(workshop, /grid-template-columns:minmax\(110px,\.9fr\) repeat\(5,minmax\(130px,1fr\)\);min-width:900px/);
assert.ok(workshop.includes('browser_plugin') && workshop.includes('"free"'),
  "browser plugin stays distinguishable from the direct free model");
assert.ok(!workshop.includes("kilo-key") && !workshop.includes("credentials ="),
  "workshop never copies extension credentials into Chat");
assert.match(init, /01_workshop\.js\?v=6/);

const keys = [
  "chat-parity-where-browser", "chat-parity-sub-browser", "chat-parity-browser-title",
  "chat-parity-browser-desc", "chat-parity-browser-connected", "chat-parity-browser-unpaired",
  "chat-parity-browser-connect", "chat-parity-browser-no-models", "chat-parity-browser-use",
  "chat-parity-browser-used", "chat-parity-browser-error", "chat-parity-browser-auto",
  "chat-parity-need-browser", "chat-parity-go-browser"
];
for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/ui-chat.ftl`);
  for (const key of keys) {
    assert.ok(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale} has ${key}`);
  }
}

console.log("issue 4554 Chat workshop Browser Plugin Free AI: PASS");
