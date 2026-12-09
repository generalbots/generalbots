"use strict";
/*
 * #3314 — `edition()` must report the server's deployment edition, not the
 * page's guess. The bug: the settings document loads `js/tauri-api.js`, which
 * publishes `window.GBTAURI` on every page (tauri-api.js:45), so the old
 * "no config + GBTAURI => desktop" branch reported **desktop** on a **cloud**
 * deployment: the eight OS/System items appeared and `dns`/`billing` hid.
 *
 * Documented precedence (settings/nav-registry.js `edition()`):
 *   1. the product profile — injected `window.productConfig` or one
 *      `/api/product` answer — decides: `edition` cloud|desktop|os, then
 *      shell flags => os, then desktop flags => desktop, else cloud;
 *   2. only when no profile answers: a real Tauri bridge => desktop;
 *   3. otherwise cloud.
 *
 * Run: node botui/ui/suite/tests/3314_edition_precedence.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var FILE = path.resolve(__dirname, "..", "settings", "nav-registry.js");
var SOURCE = fs.readFileSync(FILE, "utf8");

var OS_IDS = [
  "os-network", "os-power", "os-display", "os-sound",
  "os-keyboard", "os-storage-reset", "os-users", "os-diagnostics"
];
var NAV_IDS = ["profile", "billing", "dns"].concat(OS_IDS);

var PASS = 0;
var FAIL = 0;

function test(name, fn) {
  return Promise.resolve()
    .then(fn)
    .then(function () {
      PASS++;
      console.log("[PASS] " + name);
    })
    .catch(function (error) {
      FAIL++;
      console.log("[FAIL] " + name + " :: " + error.message);
    });
}

function assert(condition, message) {
  if (!condition) { throw new Error(message || "Assertion failed"); }
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

async function settle() {
  for (var i = 0; i < 6; i += 1) { await flush(); }
}

function store(seed) {
  var data = seed || {};
  return {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) { data[key] = String(value); }
  };
}

function navItem(id) {
  return {
    hidden: false,
    attributes: { href: "#" + id },
    getAttribute: function (key) { return this.attributes[key]; },
    setAttribute: function (key, value) { this.attributes[key] = String(value); }
  };
}

/* One module load = one sandbox: `profileAsked`/`profile` are module state, and
 * every scenario needs a fresh copy of it. */
function load(options) {
  var opts = options || {};
  var items = (opts.ids || NAV_IDS).map(navItem);
  var nav = {
    items: items,
    querySelectorAll: function (selector) {
      return selector === "a.nav-item" ? items : [];
    },
    item: function (id) {
      return items.filter(function (entry) {
        return entry.getAttribute("href") === "#" + id;
      })[0] || null;
    }
  };
  var body = {
    attributes: {},
    setAttribute: function (key, value) { this.attributes[key] = String(value); },
    addEventListener: function () { }
  };
  var document = {
    readyState: "complete",
    body: body,
    querySelector: function (selector) { return selector === ".settings-nav" ? nav : null; },
    addEventListener: function () { }
  };
  var logs = [];
  var quietConsole = {
    error: function () { logs.push(Array.prototype.slice.call(arguments).join(" ")); },
    warn: function () { logs.push(Array.prototype.slice.call(arguments).join(" ")); },
    log: function () { }
  };
  var calls = [];
  var window = {
    localStorage: store(opts.storage),
    console: quietConsole,
    gbLogError: function (error, where) { logs.push(String(where) + " " + String(error && error.message || error)); },
    addEventListener: function () { },
    dispatchEvent: function () { return true; }
  };
  if (opts.productConfig !== undefined) { window.productConfig = opts.productConfig; }
  if (opts.tauri) { window.GBTAURI = opts.tauri; }
  window.fetch = function (url) {
    calls.push(String(url));
    var route = (opts.fetch || {})[String(url)];
    if (!route) {
      return Promise.resolve({ ok: false, status: 404, json: function () { return Promise.resolve({}); } });
    }
    if (route.reject) { return Promise.reject(new Error(route.reject)); }
    return Promise.resolve({
      ok: true,
      status: 200,
      json: function () { return Promise.resolve(route.body); }
    });
  };
  var sandbox = {
    window: window,
    document: document,
    console: quietConsole,
    Promise: Promise,
    JSON: JSON
  };
  vm.createContext(sandbox);
  vm.runInContext(SOURCE, sandbox, { filename: "nav-registry.js" });
  return {
    registry: window.GBNavRegistry,
    window: window,
    document: document,
    body: body,
    nav: nav,
    calls: calls,
    logs: logs
  };
}

function isHidden(host, id) {
  var item = host.nav.item(id);
  assert(!!item, "nav item #" + id + " missing from the fixture");
  return item.hidden === true;
}

function visibleFlag(host, id) {
  var item = host.nav.item(id);
  assert(!!item, "nav item #" + id + " missing from the fixture");
  return item.getAttribute("data-gb-visible");
}

/* The evidence in the issue: productConfig null, GBTAURI an object (as on any
 * page that loads tauri-api.js), and /api/product answers cloud. */
var CLOUD_BODY = { name: "General Bots", edition: "cloud", shell_mode: false, no_security: false };
var TAURI_BROWSER = { available: false, invoke: function () { } };
var TAURI_REAL = { available: true, invoke: function () { } };

async function main() {
  await test("profile cloud + GBTAURI defined (browser) => cloud", async function () {
    var host = load({
      productConfig: null,
      tauri: TAURI_BROWSER,
      fetch: { "/api/product": { body: CLOUD_BODY } }
    });
    assert(host.registry.edition() === "cloud", "before the profile lands: " + host.registry.edition());
    await settle();
    assert(host.calls.indexOf("/api/product") !== -1, "the profile must be requested once: " + host.calls.join(","));
    assert(host.registry.edition() === "cloud", "after the profile lands: " + host.registry.edition());
    assert(host.body.attributes["data-gb-edition"] === "cloud",
      "nav must be re-applied with the server answer: " + host.body.attributes["data-gb-edition"]);
  });

  await test("profile cloud wins over a live Tauri bridge", async function () {
    var host = load({
      productConfig: null,
      tauri: TAURI_REAL,
      fetch: { "/api/product": { body: CLOUD_BODY } }
    });
    await settle();
    assert(host.registry.edition() === "cloud", "server profile must beat GBTAURI: " + host.registry.edition());
  });

  await test("profile cloud + GBTAURI defined + admin => os-* hidden, dns/billing shown", async function () {
    var host = load({
      productConfig: CLOUD_BODY,
      tauri: TAURI_BROWSER,
      storage: { "gb-user": JSON.stringify({ roles: ["admin"] }), "gb-preview-mode": "1" }
    });
    host.registry.applyNavVisibility();
    assert(host.registry.edition() === "cloud", "edition: " + host.registry.edition());
    OS_IDS.forEach(function (id) {
      assert(isHidden(host, id) === true, id + " must be hidden on a cloud deployment");
    });
    assert(isHidden(host, "dns") === false, "dns must be offered on cloud");
    assert(isHidden(host, "billing") === false, "billing must be offered on cloud");
    assert(visibleFlag(host, "dns") === "true", "dns data-gb-visible: " + visibleFlag(host, "dns"));
    assert(visibleFlag(host, "billing") === "true", "billing data-gb-visible: " + visibleFlag(host, "billing"));
  });

  await test("no profile + GBTAURI => desktop (fallback keeps its meaning)", async function () {
    var host = load({
      productConfig: null,
      tauri: TAURI_REAL,
      storage: { "gb-user": JSON.stringify({ roles: ["admin"] }), "gb-preview-mode": "1" },
      fetch: { "/api/product": { reject: "offline" } }
    });
    await settle();
    assert(host.registry.edition() === "desktop", "edition: " + host.registry.edition());
    assert(host.logs.join(" ").indexOf("product profile") !== -1,
      "an unreachable profile must be reported, not swallowed: " + host.logs.join(" | "));
    host.registry.applyNavVisibility();
    OS_IDS.forEach(function (id) {
      assert(isHidden(host, id) === true, id + " must be hidden on desktop");
    });
    assert(isHidden(host, "dns") === true, "dns is cloud/os only");
    assert(isHidden(host, "billing") === true, "billing is cloud only");
  });

  await test("no profile + GBTAURI published without a bridge stays cloud", async function () {
    var host = load({
      productConfig: null,
      tauri: TAURI_BROWSER,
      fetch: { "/api/product": { reject: "offline" } }
    });
    await settle();
    assert(host.registry.edition() === "cloud",
      "tauri-api.js defines GBTAURI on every page; only a bridge means desktop: " + host.registry.edition());
  });

  await test("profile os => os", async function () {
    var host = load({
      productConfig: { edition: "os", shell_mode: true },
      tauri: TAURI_BROWSER,
      storage: { "gb-user": JSON.stringify({ roles: ["admin"] }), "gb-preview-mode": "1" }
    });
    assert(host.registry.edition() === "os", "edition: " + host.registry.edition());
    host.registry.applyNavVisibility();
    OS_IDS.forEach(function (id) {
      assert(isHidden(host, id) === false, id + " must be offered on the os edition");
    });
    assert(isHidden(host, "dns") === false, "dns must be offered on os");
  });

  await test("a profile that answers makes no request", async function () {
    var host = load({
      productConfig: { edition: "cloud" },
      tauri: TAURI_BROWSER,
      fetch: { "/api/product": { body: CLOUD_BODY } }
    });
    await settle();
    assert(host.calls.indexOf("/api/product") === -1, "no request expected: " + host.calls.join(","));
  });

  await test("legacy shell flags in a profile still mean os", async function () {
    var host = load({ productConfig: { no_security: true }, tauri: TAURI_BROWSER });
    assert(host.registry.edition() === "os", "edition: " + host.registry.edition());
  });

  await test("an empty config object is not a profile", async function () {
    var host = load({
      productConfig: {},
      tauri: TAURI_REAL,
      fetch: { "/api/product": { body: CLOUD_BODY } }
    });
    assert(host.registry.edition() === "desktop", "a config with no signal must not silence the fallback");
    await settle();
    assert(host.registry.edition() === "cloud", "the fetched profile still wins: " + host.registry.edition());
  });

  console.log("\n" + PASS + " passed, " + FAIL + " failed");
  if (FAIL > 0) { process.exit(1); }
}

main().catch(function (error) {
  console.log("[FAIL] harness :: " + (error && error.stack || error));
  process.exit(1);
});
