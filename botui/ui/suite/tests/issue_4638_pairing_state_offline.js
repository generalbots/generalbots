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
    getElementById(id) { return elements[id] ||= { style: {}, setAttribute() {} }; },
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
