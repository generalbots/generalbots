"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");

function fixture() {
  const elements = {};
  const pending = [];
  const window = {};
  const document = {
    addEventListener() {},
    getElementById(id) { return elements[id] ||= { style: {}, setAttribute(k, v) { this[k] = v; }, getAttribute(k) { return this[k]; } }; },
  };
  const sandbox = {
    window, document,
    fetch: () => new Promise(resolve => pending.push(async data => {
      resolve({ ok: true, json: async () => data });
      await new Promise(setImmediate);
    })),
    setInterval: () => 1, clearInterval() {},
  };
  vm.runInNewContext(fs.readFileSync(require.resolve("../settings/settings-pairing.js"), "utf8"), sandbox);
  return {
    window, pending, pairing: window.GBSettingsPairing,
    status: document.getElementById("settings-pair-device-status"),
    result: document.getElementById("settings-pair-device-result"),
  };
}

test("inactive status never claims successful sign-in", async () => {
  const { pairing, pending, status, result } = fixture();
  pairing.start();
  await pending.shift()({ code: "fixture", expires_in: 120 });
  pairing.poll();
  await pending.shift()({});
  assert.equal(result.hidden, false);
  pairing.poll();
  await pending.shift()({ active: false });
  assert.equal(result.hidden, true);
  assert.match(status.textContent, /no longer active/);
  assert.doesNotMatch(status.textContent, /signed in|paired/i);
});

test("late poll and start replies cannot restore codes after regeneration or navigation", async () => {
  const { window, pairing, pending, result } = fixture();
  pairing.start();
  await pending.shift()({ code: "first", expires_in: 120 });
  pairing.poll();
  const late = pending.shift();
  pairing.start();
  assert.equal(result.hidden, true);
  await pending.shift()({ code: "second", expires_in: 120 });
  await late({ active: true, pairing: { code: "first" } });
  assert.match(result.innerHTML, /second/);
  pairing.start();
  window.GBSettingsOnSection("profile");
  await pending.shift()({ code: "third", expires_in: 120 });
  assert.equal(result.hidden, true);
  assert.equal(result.innerHTML, "");
});

test("unchanged status preserves keyboard focus and does not repeat announcements", async () => {
  const { pairing, pending, result, status } = fixture();
  pairing.start();
  await pending.shift()({ code: "first", expires_in: 115 });
  let writes = 0;
  for (const [node, key] of [[result, "innerHTML"], [status, "textContent"]]) {
    const initial = node[key];
    Object.defineProperty(node, key, { get: () => initial, set: () => { writes++; } });
  }
  pairing.poll();
  await pending.shift()({ active: true, pairing: { code: "first" } });
  assert.equal(writes, 0);
});

test("a code created by another tab does not replace this tab's code", async () => {
  const { pairing, pending, result, status } = fixture();
  pairing.start();
  await pending.shift()({ code: "first", expires_in: 115 });
  pairing.poll();
  await pending.shift()({ active: true, pairing: { code: "other-tab" } });
  assert.equal(result.hidden, true);
  assert.equal(result.innerHTML, "");
  assert.match(status.textContent, /no longer active/);
  pairing.poll();
  assert.equal(pending.length, 0);
});

test("an expired generation response never starts polling", async () => {
  const { pairing, pending, result, status } = fixture();
  pairing.start();
  await pending.shift()({ code: "expired", expires_in: 0 });
  assert.equal(result.hidden, true);
  assert.match(status.textContent, /expired/);
  pairing.poll();
  assert.equal(pending.length, 0);
});
