"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const tick = () => new Promise(setImmediate);

test("provider switches discard late results, reload recovers and denial clears inputs", async () => {
  const nodes = {};
  function el(id) {
    return nodes[id] ||= {
      dataset: {}, events: {}, addEventListener(key, fn) { this.events[key] = fn; },
      setAttribute() {}, removeAttribute() {}, reset() { this.resetCalled = true; },
      replaceChildren() { this.innerHTML = ""; },
    };
  }
  const providers = ["google", "microsoft"].map(provider => ({ provider, exists: true, name: provider }));
  const requests = [];
  const window = {
    addEventListener(key, fn) { this[key] = fn; },
    GBAuthProvidersData: {
      createClient: () => ({ request: path => new Promise(resolve => requests.push({ path, resolve })) }),
      normalizeProviders: () => providers, isKnownProvider: () => true,
      normalizeProvider: provider => provider,
    },
    GBAuthProvidersForm: {
      el, buildRenderHelpers() {}, fillForm() {},
      clearTestResult() { el("auth-test-result").hidden = true; },
    },
    GBAuthProvidersRender: {
      renderList: rows => rows.map(p => p.provider).join(","),
      renderTestResult: name => ({ text: name, tone: "ok" }),
    },
  };
  vm.runInNewContext(fs.readFileSync(require.resolve("../js/cloud-auth-providers.js"), "utf8"),
    { window, document: { readyState: "complete", querySelectorAll: () => [] } });
  requests.shift().resolve({ ok: true, data: {} });
  await tick();
  el("auth-test-btn").events.click();
  const pending = requests.shift();
  assert.equal(pending.path, "/google/test");
  el("provider-list").events.click({ target: { closest: () => ({
    getAttribute: key => key === "data-action" ? "edit" : "microsoft",
  }) } });
  pending.resolve({ ok: true, data: { ok: true } });
  await tick();
  window.localeChanged();
  assert.equal(el("auth-test-result").hidden, true);
  el("auth-toggle-btn").events.click();
  const enable = requests.shift();
  assert.equal(enable.path, "/microsoft/enable");
  enable.resolve({ ok: true, data: { provider: providers[1] } });
  await tick();
  assert.equal(el("auth-reload-btn").disabled, false);
  el("auth-client-secret").value = "unsaved-fixture";
  el("auth-reload-btn").events.click();
  requests.shift().resolve({ ok: false, status: 403 });
  await tick();
  assert.equal(el("auth-denied").hidden, false);
  assert.equal(el("auth-admin-area").hidden, true);
  assert.equal(el("auth-client-secret").value, "");
  assert.equal(el("provider-form").resetCalled, true);
  assert.equal(el("provider-list").innerHTML, "");
});
