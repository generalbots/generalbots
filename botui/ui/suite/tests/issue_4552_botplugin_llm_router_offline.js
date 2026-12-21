#!/usr/bin/env node
"use strict";

/*
 * #4552 — BotPlugin Options → Free AI Router must enable a provider when the
 * user pastes a nonblank credential, while preserving an explicit uncheck
 * before Save. Source contracts plus a focused DOM simulation of the enable
 * and save semantics.
 * Run: node botui/ui/suite/tests/issue_4552_botplugin_llm_router_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(ROOT, "botplugin/options/03_llm_router.js"), "utf8");

assert.match(source, /root\.querySelectorAll\("\[data-llm-credentials\]"\)/);
assert.match(source, /var enable = function \(\) \{\s*if \(String\(el\.value \|\| ""\)\.trim\(\)\) box\.checked = true;\s*\};/);
assert.match(source, /el\.addEventListener\("input", enable\)/);
assert.match(source, /el\.addEventListener\("change", enable\)/);
assert.match(source, /enabled: !!\(enabledBox && enabledBox\.checked\),/);
assert.ok(!/enabled: !!\(enabledBox && enabledBox\.checked\) \|\|/.test(source),
  "save must not re-enable a provider from credential text after an explicit uncheck");
assert.match(source, /credentials: credentialsInput \|\| previous\.credentials \|\| ""/);
assert.match(source, /creds\.placeholder = "Saved — leave blank to keep"/);
assert.match(source, /el\.value = "";/);
assert.match(source, /if \(!response \|\| !response\.success\) \{\s*setStatus\("Could not save providers:/);

// Focused simulation of the paste -> check -> uncheck -> save contract.
function element(extra) {
  const listeners = {};
  return Object.assign({
    value: "", checked: false, textContent: "", placeholder: "",
    attributes: {},
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; },
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    fire(type) { (listeners[type] || []).forEach((fn) => fn({ type })); }
  }, extra || {});
}
const box = element();
const creds = element({ attributes: { "data-llm-credentials": "pplx" } });
const saveButton = element();
const status = element();
const root = element();
const providerDef = { id: "pplx", label: "PPLX", description: "", kind: "key" };
root.querySelectorAll = () => [creds];
root.querySelector = (selector) => selector.includes("data-llm-enabled") ? box : null;
const documentStub = {
  readyState: "loading",
  _domReady: [],
  addEventListener(type, fn) { if (type === "DOMContentLoaded") this._domReady.push(fn); },
  getElementById(id) {
    if (id === "llm-router-providers") return root;
    if (id === "btn-llm-save") return saveButton;
    if (id === "btn-llm-pair" || id === "btn-llm-clear") return null;
    if (id === "llm-router-status") return status;
    return null;
  },
  querySelector(selector) {
    if (selector.includes("data-llm-enabled")) return box;
    if (selector.includes("data-llm-credentials")) return creds;
    if (selector.includes("data-llm-base") || selector.includes("data-llm-models")) return element();
    return null;
  },
  querySelectorAll(selector) { return selector === "[data-llm-credentials]" ? [creds] : []; }
};
let savedProviders = null;
let pendingProviderSave = null;
const chromeStub = {
  storage: {
    sync: {
      get(defaults, cb) { cb(Object.assign({}, defaults, { authToken: "" })); },
      set(obj, cb) { if (cb) cb(); }
    },
    local: { get(keys, cb) { cb({ llmRouterProviders: {} }); } }
  },
  runtime: {
    lastError: null,
    sendMessage(msg, cb) {
      if (msg.action === "llmRouterStatus") cb && cb({ enabled: true, hasProviders: false });
      if (msg.action === "llmRouterSaveProviders") {
        savedProviders = msg.providers;
        pendingProviderSave = msg;
        cb && cb({ success: true });
      }
    }
  }
};
const vm = require("vm");
const context = vm.createContext({
  window: {},
  globalThis: {},
  document: documentStub,
  chrome: chromeStub,
  FreeProviders: { list: [providerDef] },
  setInterval() { return 1; },
  clearInterval() {},
  setTimeout(fn) { return 1; },
  clearTimeout() {},
  console
});
context.globalThis = context;
vm.runInContext(source, context);
documentStub._domReady.forEach((fn) => fn());

// Paste a key: only that provider enables.
creds.value = "  synthetic-key-4552  ";
creds.fire("input");
assert.strictEqual(box.checked, true, "pasting a credential checks its provider");

// Explicit uncheck after entry must survive Save even while the key remains.
box.checked = false;
saveButton.fire("click");
assert.ok(savedProviders && savedProviders.pplx, "save sends the provider config");
assert.strictEqual(savedProviders.pplx.enabled, false, "explicit uncheck after paste persists");
assert.strictEqual(savedProviders.pplx.credentials, "synthetic-key-4552", "key is trimmed and saved");

console.log("issue 4552 BotPlugin credential enable/uncheck: PASS");
