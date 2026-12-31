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
