"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const source = require("node:fs").readFileSync(
  require.resolve("../vibe/vibe-shell/toolbar/05_build.js"), "utf8");
function fixture(status = 200, type = "text/html; charset=utf-8") {
  const state = { id: "site", branch: "main", ready: true, starts: [], requests: [] };
  const context = {
    S: { projectId: () => state.id },
    selectionReady: () => state.ready,
    branchSelect: () => ({ value: state.branch }),
    window: { location: { origin: "https://suite.example" } },
    startDevVm(id) { state.starts.push(id); return Promise.resolve({ url: "/vm" }); },
    vibeAuthFetch(path, options) {
      state.requests.push([path, options.method, options.redirect]);
      return Promise.resolve({ status, ok: status === 200, headers: { get: () => type } });
    }
  };
  vm.runInNewContext(source.slice(0, source.indexOf("function build()")), context);
  state.open = context.browserDestination;
  return state;
}
test("static Browser resolves only the selected Website index without a VM", async () => {
  const f = fixture();
  const path = "/api/vibe/projects/site/serve/index.html?preview=static";
  assert.equal((await f.open("site", "website")).url, "https://suite.example" + path);
  assert.deepEqual(f.requests, [[path, "HEAD", "error"]]);
  assert.deepEqual(f.starts, []);
});
test("Apps and sites without an index use runtime readiness", async () => {
  const f = fixture(404);
  await f.open("app", "apps");
  await f.open("site", "website");
  assert.deepEqual(f.starts, ["app", "site"]);
  assert.equal(f.requests.length, 1);
});
test("denials, server errors and non-HTML responses cannot open a preview", async () => {
  for (const f of [fixture(403), fixture(503), fixture(200, "application/json")]) {
    await assert.rejects(f.open("site", "website"));
    assert.deepEqual(f.starts, []);
  }
});
test("changing project or branch discards delayed probes before any VM starts", async () => {
  for (const change of [{ id: "other" }, { branch: "other" }, { ready: false }]) {
    const f = fixture(404);
    const pending = f.open("site", "website");
    Object.assign(f, change);
    assert.equal(await pending, null);
    assert.deepEqual(f.starts, []);
  }
});
test("Editor delegates the Preview prompt and project context to the window manager", () => {
  const shared = require("node:fs").readFileSync(require.resolve("../vibe/vibe-shell/toolbar/01_shared.js"), "utf8");
  const calls = [];
  const context = { window: { WindowManager: {
    getApp: () => null,
    openDeepLink: (app, params, options) => calls.push([app, params.project, options.ownerId])
  } } };
  vm.runInNewContext(shared.slice(0, shared.indexOf("function openTerminal()")), context);
  context.openSharedApp("editor", { project: "site" });
  assert.deepEqual(calls, [["editor", "site", "vibe"]]);
});
