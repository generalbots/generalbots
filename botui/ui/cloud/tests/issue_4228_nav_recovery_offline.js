"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../js/cloud-shell-nav.js"), "utf8");
const sidebar = fs.readFileSync(require.resolve("../partials/sidebar.html"), "utf8");

for (const invalid of ["", "<!doctype html><html><body>Login</body></html>", "<p>Unavailable</p>", sidebar + sidebar]) {
  test("navigation rejects invalid 200 response and recovers on retry, length " + invalid.length, async () => {
    let retry, count = 0;
    const region = {
      querySelector() { return { addEventListener(_, handler) { retry = handler; } }; },
      querySelectorAll() { return []; }
    };
    const state = { region };
    const api = { _state: state, _contextReady: true, skeletonMarkup: () => "", announce() {}, t: (_, s) => s };
    const document = {
      readyState: "loading", addEventListener() {},
      body: { classList: { add() {}, remove() {} } },
      createElement() {
        return {
          querySelectorAll(selector) {
            return selector === ".mgmt-nav.cloud-nav" ? this.innerHTML.match(/mgmt-nav cloud-nav/g) || [] : [];
          },
          querySelector(selector) {
            return selector.includes("a.mgmt-nav-link") && this.innerHTML.includes('class="mgmt-nav-link"');
          },
        };
      }
    };
    const window = { GBCloudShell: api, addEventListener() {}, dispatchEvent() {}, gbLogError() {} };
    vm.runInNewContext(source, {
      document, window, CustomEvent: class {},
      fetch: async () => ({ ok: true, text: async () => count++ ? sidebar : invalid })
    });
    await api.loadNav();
    assert.equal(state.navLoaded, false);
    assert.match(region.innerHTML, /data-cloud-nav-retry/);
    retry();
    await state.navPromise;
    assert.equal(state.navLoaded, true);
    assert.equal(count, 2);
  });
}

test("history closes a mobile drawer without moving focus to a hidden link", () => {
  const handlers = {};
  let restored = 0, activeFocus = 0, syncs = 0, mainFocus = 0;
  const link = { offsetWidth: 200, focus: () => activeFocus++ };
  const button = { offsetWidth: 44, addEventListener() {} };
  const state = {
    menuButton: button,
    main: { focus: () => mainFocus++ },
    rail: { querySelector: selector => selector.includes("aria-current")
      ? link : null }
  };
  const api = { _state: state, _contextReady: true };
  const window = { GBCloudShell: api, addEventListener(name, fn) { handlers[name] = fn; } };
  const document = { readyState: "loading", addEventListener() {} };
  vm.runInNewContext(source.replace("function setupDrawer()", "api.setupDrawer = setupDrawer; function setupDrawer()"), { window, document });
  api.closeDrawer = restore => { if (restore) restored++; };
  api.syncActive = () => syncs++;
  api.setupDrawer();
  handlers.popstate();
  handlers.pageshow({ persisted: false });
  handlers.pageshow({ persisted: true });
  assert.deepEqual([restored, activeFocus, syncs], [2, 0, 2]);
  button.offsetWidth = 0;
  handlers.popstate();
  assert.deepEqual([restored, activeFocus, syncs], [2, 1, 3]);
  link.offsetWidth = 0;
  document.body = {};
  document.activeElement = document.body;
  handlers.popstate();
  assert.equal(mainFocus, 1);
  document.activeElement = button;
  handlers.popstate();
  assert.equal(mainFocus, 1);
  assert.equal(activeFocus, 1);
});

for (const moved of [false, true]) {
  test("navigation retry " + (moved ? "preserves focus moved during reload" : "focuses the recovered current link"), async () => {
    let click;
    const retry = { addEventListener(_, fn) { click = fn; } };
    const document = { activeElement: retry, readyState: "loading", addEventListener() {}, body: { classList: { add() {} } } };
    const link = { offsetWidth: 120, focus() { document.activeElement = this; } };
    const region = {
      setAttribute() {}, focus() { document.activeElement = this; },
      querySelector(selector) { return selector.includes("aria-current") ? link : retry; }
    };
    const api = { _state: { region }, _contextReady: true, skeletonMarkup: () => "", t: (_, s) => s };
    const window = { GBCloudShell: api, addEventListener() {} };
    vm.runInNewContext(source, { document, window, fetch: async () => ({ ok: false, status: 503 }) });
    await api.loadNav();
    let finish;
    api.loadNav = () => new Promise(resolve => { finish = resolve; });
    click();
    assert.equal(document.activeElement, region);
    const outside = {};
    if (moved) document.activeElement = outside;
    finish();
    await Promise.resolve();
    assert.equal(document.activeElement, moved ? outside : link);
  });
}
