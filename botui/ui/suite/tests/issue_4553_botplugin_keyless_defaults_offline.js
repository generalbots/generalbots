#!/usr/bin/env node
"use strict";

/*
 * #4553 — BotPlugin preselects only verified keyless routes (Kilo Free,
 * LLM7.io, Free.ai), keeps keyed/optional-incomplete providers off, and
 * persists explicit opt-out or Clear/Disconnect across reload/upgrade.
 * Run: node botui/ui/suite/tests/issue_4553_botplugin_keyless_defaults_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const providersSource = read("botplugin/free-providers.js");
const router = read("botplugin/llm-router.js");
const options = read("botplugin/options/03_llm_router.js");
const manifest = JSON.parse(read("botplugin/manifest.json"));
const readme = read("botplugin/README.md");

assert.ok(manifest.host_permissions.includes("https://api.kilo.ai/*"), "Kilo host permission is present");

const context = vm.createContext({ globalThis: {} });
context.globalThis = context;
vm.runInContext(providersSource, context);
const FreeProviders = context.FreeProviders;
assert.ok(FreeProviders && typeof FreeProviders.defaultSelected === "function");
const selected = Array.from(FreeProviders.list.filter((def) => FreeProviders.defaultSelected(def)).map((def) => def.id)).sort();
assert.strictEqual(JSON.stringify(selected), JSON.stringify(["free_ai", "kilo", "llm7"]),
  "only verified keyless routes are preselected; keyed, optional-incomplete and custom rows stay off");
const kilo = FreeProviders.byId("kilo");
assert.ok(kilo && kilo.requiresKey === false && kilo.baseUrl === "https://api.kilo.ai/api/gateway");
assert.strictEqual(JSON.stringify(Array.from(kilo.defaultModels).map((m) => m.id)),
  JSON.stringify(["openrouter/free", "nvidia/nemotron-3.5-lightning:free"]));
for (const id of ["kiro", "nvidia", "freeai", "openrouter", "groq", "cerebras", "gemini", "mistral", "custom", "pollinations"]) {
  const def = FreeProviders.byId(id);
  assert.ok(def, `${id} provider remains present`);
  assert.strictEqual(FreeProviders.defaultSelected(def), false, `${id} is not preselected`);
}

assert.match(router, /function normalizeProviderConfig\(def, raw, allowDefault\)/);
assert.match(router, /defaultSelected\(def\)/);
assert.match(router, /clearProviders\(\)[\s\S]*?llmRouterProviders: \{ __cleared: true \}/);
assert.match(router, /var cleared = !!\(providers && providers\.__cleared === true\)/);
assert.match(router, /normalizeProviderConfig\(def, incoming\[def\.id\], false\)/);
assert.match(options, /storedProviders\.__cleared === true/);
assert.match(options, /FreeProviders\.defaultSelected\(def\)/);
assert.match(options, /storedProviders = \{ __cleared: true \}/);
assert.match(readme, /Kilo Free/);
assert.match(readme, /LLM7\.io.*Bearer unused/);
assert.match(readme, /Free\.ai.*Bearer unused/);
assert.match(readme, /Pollinations.*HTTP 400/);

console.log("issue 4553 BotPlugin verified keyless defaults: PASS");
