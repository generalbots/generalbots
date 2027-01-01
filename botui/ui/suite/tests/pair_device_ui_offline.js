"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync(require.resolve("../../login/js/pair-device.js"), "utf8");

function createPage(href, response) {
  const nodes = {};
  const requests = [];
  const node = id => nodes[id] ||= {
    value: "", hidden: id === "pair-device-panel", disabled: false,
    textContent: "", attributes: {}, events: {},
    classList: { add() {}, remove() {} },
    addEventListener(name, fn) { this.events[name] = fn; },
    setAttribute(name, value) { this.attributes[name] = value; },
    focus() { this.focused = true; },
  };
  const context = {
    document: { readyState: "complete", getElementById: node },
    location: { href, origin: "https://login.example.test" },
    history: { replaceState() {} },
    URL, URLSearchParams, AbortController, setTimeout, clearTimeout,
    fetch: (url, options) => {
      requests.push({ url, options });
      return Promise.resolve({ ok: response.ok, status: response.status,
        text: () => Promise.resolve(JSON.stringify(response.body)) });
    },
  };
  context.window = context;
  vm.runInNewContext(source, context);
  return { context, node, requests };
}

test("opening QR requires explicit approval and cancel clears the pending code", () => {
  const page = createPage("https://login.example.test/login?pair=PAIR-LOGN-4638",
    { ok: false, status: 400, body: { error: "pairing-invalid-code" } });
  assert.equal(page.requests.length, 0);
  assert.equal(page.node("pair-device-code").value, "PAIR-LOGN-4638");
  page.node("pair-device-cancel").events.click();
  assert.equal(page.node("pair-device-code").value, "");
  assert.equal(page.requests.length, 0, "cancel does not claim the code");
  assert.match(page.node("pair-device-status").textContent, /Pairing cancelled/);
});

test("malformed codes are rejected locally without a claim request", async () => {
  const page = createPage("https://login.example.test/login",
    { ok: false, status: 400, body: { error: "pairing-invalid-code" } });
  const result = await page.context.GBPairDevice.claimCode("short-code");
  assert.equal(result, false);
  assert.equal(page.requests.length, 0);
  assert.match(page.node("pair-device-status").textContent, /invalid or already used/);
});

test("server invalid and expired codes keep actionable status and allow retry", async () => {
  for (const error of ["pairing-invalid-code", "pairing-code-expired"]) {
    const page = createPage("https://login.example.test/login",
      { ok: false, status: 400, body: { error } });
    assert.equal(await page.context.GBPairDevice.claimCode("PAIR-LOGN-4638"), false);
    assert.equal(page.requests.length, 1);
    assert.equal(page.node("pair-device-submit").disabled, false);
    assert.ok(page.node("pair-device-status").textContent.length > 0);
  }
});
