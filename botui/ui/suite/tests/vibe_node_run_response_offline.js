"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");

const source = fs.readFileSync(
  require.resolve("../vibe/vibe-shell/toolbar/04_status.js"), "utf8");

function fixture(response) {
  const calls = [];
  const context = {
    window: {},
    vibeAuthFetch(path, options) {
      calls.push([path, options.method]);
      return Promise.resolve(response);
    },
    noteDevVmStarted() { calls.push(["started"]); },
    vibeShellT(_key, fallback) { return fallback; }
  };
  vm.runInNewContext(source.slice(0, source.indexOf("    var vibeAppStatusByProject")), context);
  return { start: context.startDevVm, calls };
}

test("Node Run accepts a successful HTTP response with a ready URL", async () => {
  const f = fixture({ ok: true, status: 200, json: async () => ({ success: true, url: "http://127.0.0.1:3000" }) });
  const result = await f.start("node-project");
  assert.equal(result.url, "http://127.0.0.1:3000");
  assert.deepEqual(f.calls, [
    ["/api/vibe/projects/node-project/run", "POST"],
    ["started"]
  ]);
});

test("Node Run rejects HTTP failures even when their body claims success", async () => {
  const f = fixture({ ok: false, status: 502, json: async () => ({ success: true, url: "http://127.0.0.1:3000" }) });
  await assert.rejects(f.start("node-project"), error => {
    assert.equal(error.message, "HTTP 502");
    assert.equal(error.phase, "provision");
    return true;
  });
  assert.equal(f.calls.length, 1, "failed HTTP response must not mark a VM started");
});

test("Node Run rejects a missing HTTP response", async () => {
  const f = fixture(null);
  await assert.rejects(f.start("node-project"), /HTTP \?/);
  assert.equal(f.calls.length, 1);
});
