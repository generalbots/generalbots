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
  const providers = [
    { provider: "google", exists: true, name: "Google", enabled: true, version: 1 },
    { provider: "microsoft", exists: true, name: "Microsoft", enabled: false, version: 1 },
  ];
  const requests = [];
  const window = {
    addEventListener(key, fn) { this[key] = fn; },
    GBAuthProvidersData: {
      createClient: () => ({ request: (path, options) => new Promise(resolve => requests.push({ path, options, resolve })) }),
      normalizeProviders: () => providers, isKnownProvider: () => true,
      normalizeProvider: provider => provider,
      buildSecretBody: (client_secret, expected_version) => ({ client_secret, expected_version }),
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

  providers[1].enabled = true;
  providers[1].version = 2;
  el("auth-toggle-btn").events.click();
  const disable = requests.shift();
  assert.equal(disable.path, "/microsoft/disable");
  assert.equal(disable.options.method, "POST");
  disable.resolve({ ok: true, data: { provider: providers[1] } });
  await tick();

  providers[1].enabled = false;
  providers[1].version = 3;
  el("auth-client-secret").value = "unsaved-fixture";
  el("auth-client-id").value = "keep-this-client-id";
  // A secret rotation is a one-shot write; conflict does not erase the
  // editable provider fields or expose the secret in the status message.
  el("auth-secret-btn").events.click();
  const rotate = requests.shift();
  assert.equal(rotate.path, "/microsoft/secret");
  assert.equal(rotate.options.method, "POST");
  assert.equal(rotate.options.body.client_secret, "unsaved-fixture");
  assert.equal(el("auth-client-secret").value, "");
  rotate.resolve({ ok: false, status: 409, data: { error: "stale_version" } });
  await tick();
  assert.equal(el("auth-client-id").value, "keep-this-client-id");
  assert.ok(!el("auth-status").textContent.includes("unsaved-fixture"));

  // Permission revocation clears the complete editor and hides its contents.
  el("auth-client-secret").value = "discard-on-denial";
  el("auth-reload-btn").events.click();
  requests.shift().resolve({ ok: false, status: 403 });
  await tick();
  assert.equal(el("auth-denied").hidden, false);
  assert.equal(el("auth-admin-area").hidden, true);
  assert.equal(el("auth-client-secret").value, "");
  assert.equal(el("provider-form").resetCalled, true);
  assert.equal(el("provider-list").innerHTML, "");
});
