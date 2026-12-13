"use strict";
/*
 * #3378 — Preview is an internal, contextual surface.
 *
 * This offline test owns the deep-link contract that the launcher guard
 * (botui/tests/launcher_removed_apps.test.js) does not cover:
 *
 *   1. the server declares the context keys the documented link uses
 *      (`app://preview?path=…` with its conversation), so the chat renderer
 *      keeps the link instead of degrading it to plain text;
 *   2. an authorized deep link opens the Preview window directly with Preview
 *      mode off — no "turn on Preview mode" modal;
 *   3. `file`/`conversation_id` aliases become `path`/`conversation` before the
 *      window opens;
 *   4. closing an owned Preview window returns focus to the caller.
 *
 * Run: node botui/ui/suite/tests/issue_3378_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE = path.resolve(__dirname, "..");
var ROOT = path.resolve(SUITE, "..", "..", "..");

var pass = 0;
var fail = 0;
function test(name, fn) {
  return Promise.resolve()
    .then(fn)
    .then(function () {
      pass += 1;
      console.log("[PASS] " + name);
    })
    .catch(function (error) {
      fail += 1;
      console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
    });
}
function assert(condition, message) {
  if (!condition) throw new Error(message || "Assertion failed");
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function suite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}
async function settle() {
  for (var i = 0; i < 8; i += 1) await flush();
}

function storage(seed) {
  var data = Object.assign({}, seed || {});
  return {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
  };
}

function makeHost(options) {
  var opts = options || {};
  var events = [];
  var confirmations = 0;
  var modal = {
    confirm: function (message) {
      confirmations += 1;
      return Promise.resolve(true);
    },
  };
  var document = {
    readyState: "complete",
    _listeners: {},
    body: { classList: { contains: function () { return false; }, add: function () {}, remove: function () {} } },
    documentElement: { style: { setProperty: function () {} } },
    title: "",
    getElementById: function (id) {
      if (opts.elements && opts.elements[id]) return opts.elements[id];
      return null;
    },
    addEventListener: function (type, handler) {
      document._listeners[type] = document._listeners[type] || [];
      document._listeners[type].push(handler);
    },
    removeEventListener: function () {},
    dispatchEvent: function (event) {
      events.push({ type: event.type, detail: event.detail });
      return true;
    },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function () {
      return {
        style: {}, classList: { add: function () {}, remove: function () {}, contains: function () { return false; } },
        setAttribute: function () {}, appendChild: function () {}, remove: function () {},
      };
    },
  };
  var context = {
    console: console,
    Promise: Promise,
    Date: Date,
    Math: Math,
    JSON: JSON,
    Object: Object,
    Array: Array,
    RegExp: RegExp,
    String: String,
    Number: Number,
    encodeURIComponent: encodeURIComponent,
    decodeURIComponent: decodeURIComponent,
    URLSearchParams: URLSearchParams,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    setInterval: setInterval,
    clearInterval: clearInterval,
    localStorage: storage(opts.localStorage),
    sessionStorage: storage(opts.sessionStorage),
    location: { search: "", href: "http://suite.test/default" },
    document: document,
    GBModal: modal,
    gbT: function (key, fallback) { return fallback == null ? key : fallback; },
    gbStoreGet: function () { return null; },
    gbLogError: function () {},
    addEventListener: function () {},
    dispatchEvent: function () { return true; },
    CustomEvent: function (type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    fetch: function (url) {
      events.push({ type: "fetch", url: String(url) });
      return Promise.resolve({
        ok: true,
        status: 200,
        text: function () { return Promise.resolve("<div id=\"gbPreview\"></div>"); },
        json: function () { return Promise.resolve({}); },
      });
    },
  };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  return {
    context: context,
    document: document,
    events: events,
    confirmations: function () { return confirmations; },
  };
}

function loadHost(host, rel) {
  vm.runInContext(suite(rel), host.context, { filename: rel });
}

/* Load the real registry and deep-link module, then return a manager whose
 * open()/body injection are observable. */
function makeManager(host) {
  var context = host.context;
  loadHost(host, "js/window-manager/01_registry.js");
  var WM = context.__GBWindowManager;
  assert(!!WM, "registry did not publish __GBWindowManager");
  // 99_init.js publishes the same object in the real shell; the deep-link
  // module reads it from window.
  context.GBPreviewMode = WM.GBPreviewMode;

  function WindowManager() {}
  context.WindowManager = WindowManager;
  WM.WindowManager = WindowManager;
  WM.defineMethods = function (proto, methods) {
    Object.keys(methods).forEach(function (key) { proto[key] = methods[key]; });
  };
  loadHost(host, "js/window-manager/06_deeplinks.js");

  var manager = new WindowManager();
  manager.openWindows = [];
  manager.activeWindowId = null;
  manager.zIndexCounter = 10;
  manager.opened = [];
  manager.injected = [];
  manager.closedStartMenu = 0;
  manager.closeStartMenu = function () { manager.closedStartMenu += 1; };
  manager.open = function (id, title, url, openOpts) {
    manager.opened.push({ id: id, title: title, url: url, opts: openOpts || {} });
    manager.openWindows.push({ id: id, title: title, ownerId: (openOpts && openOpts.ownerId) || null });
    manager.activeWindowId = id;
  };
  manager._injectBodyContent = function (id, html) {
    manager.injected.push({ id: id, html: html });
  };
  manager._clampWindowIntoView = function () {};
  manager._updateDockActive = function () {};
  manager.focus = function (id) { manager.activeWindowId = id; };
  return { manager: manager, WM: WM };
}

/* --- 1. server declaration: the documented contextual keys survive the
 * chat renderer's `deep_link_params` gate. ------------------------------- */
function declaredPreviewKeys() {
  var source = read("botserver/src/apps/commands/app_deep_links_extra.rs");
  var start = source.indexOf('"preview",');
  assert(start !== -1, "preview is not declared in app_deep_links_extra.rs");
  var end = source.indexOf("];", start);
  assert(end !== -1, "preview deep-link table is not closed");
  var block = source.slice(start, end);
  var keys = [];
  var re = /key:\s*"([a-z_]+)"/g;
  var match = re.exec(block);
  while (match) {
    keys.push(match[1]);
    match = re.exec(block);
  }
  return keys;
}

/* --- 2. runtime: an internal Preview deep link opens directly and keeps its
 * context. --------------------------------------------------------------- */
async function runtimeChecks() {
  var host = makeHost({ localStorage: { "gb-preview-mode": "0" } });
  var loaded = makeManager(host);
  var manager = loaded.manager;
  var WM = loaded.WM;

  assert(WM.isInternalAppId("preview") === true, "Preview must be an internal app");
  assert(WM.isPreviewId("preview") === false,
    "an internal app is never a Preview-mode discovery, even with the catalog absent");

  manager.openDeepLink("preview",
    { file: "output/report.pdf", conversation_id: "conv-1" },
    { ownerId: "chat" });
  await settle();

  assert(host.confirmations() === 0, "the Preview-mode modal must not open for an internal app");
  assert(manager.opened.length === 1, "exactly one Preview window opens");
  assert(manager.opened[0].id === "preview", "the window id is preview");
  assert(manager.opened[0].opts.ownerId === "chat", "the caller owns the Preview window");

  var params = host.context.__gbAppParams__ || {};
  assert(params.path === "output/report.pdf", "file alias becomes the path context: " + params.path);
  assert(params.conversation === "conv-1", "conversation_id alias becomes the conversation context: " + params.conversation);
  assert(params.file === "output/report.pdf", "the legacy file param is preserved");
  assert(params.conversation_id === "conv-1", "the legacy conversation_id param is preserved");

  var fetchEvent = host.events.filter(function (event) {
    return event.type === "fetch" && event.url.indexOf("/suite/partials/preview.html") === 0;
  })[0];
  assert(!!fetchEvent, "the Preview partial is requested");
  assert(fetchEvent.url.indexOf("/suite/partials/preview.html?") === 0,
    "the Preview partial is the one fetched: " + fetchEvent.url);
  assert(fetchEvent.url.indexOf("path=output%2Freport.pdf") !== -1,
    "the fetch carries the normalized path: " + fetchEvent.url);
  assert(fetchEvent.url.indexOf("conversation=conv-1") !== -1,
    "the fetch carries the normalized conversation: " + fetchEvent.url);

  var deepLink = host.events.filter(function (event) { return event.type === "gb:deep-link"; })[0];
  assert(!!deepLink, "gb:deep-link is dispatched after the partial loads");
  assert(deepLink.detail.appId === "preview", "the event targets preview");
  assert(deepLink.detail.params.path === "output/report.pdf",
    "the event carries the path context");
  assert(deepLink.detail.params.conversation === "conv-1",
    "the event carries the conversation context");
}

/* --- 3. an internal deep link inherits the active caller as its owner. --- */
async function ownerInferenceChecks() {
  var host = makeHost({});
  var loaded = makeManager(host);
  var manager = loaded.manager;
  manager.activeWindowId = "drive";

  manager.openDeepLink("preview", { path: "output/saved.pdf", conversation: "conv-3" }, {});
  await settle();

  assert(manager.opened.length === 1, "the Preview window opens");
  assert(manager.opened[0].opts.ownerId === "drive",
    "an ownerless deep link inherits the active caller: " + manager.opened[0].opts.ownerId);
}

/* --- 4. a stale catalog cannot turn the internal surface into a Preview-mode
 * offer. ---------------------------------------------------------------- */
async function offerGuardChecks() {
  var host = makeHost({});
  var loaded = makeManager(host);
  var manager = loaded.manager;

  manager.offerPreviewApp("preview", { path: "output/notes.md", conversation: "conv-2" }, {});
  await settle();

  assert(host.confirmations() === 0,
    "offerPreviewApp must not ask to enable Preview mode for an internal surface");
  assert(manager.opened.length === 1, "the contextual window still opens");
  assert(manager.opened[0].opts.ownerId === null, "no owner is invented when the caller omitted one");
}

/* --- 5. closing an owned Preview window focuses the caller. -------------- */
function closeFocusChecks() {
  var host = makeHost({});
  loadHost(host, "js/window-manager/01_registry.js");
  var WM = host.context.__GBWindowManager;
  function WindowManager() {}
  host.context.WindowManager = WindowManager;
  WM.WindowManager = WindowManager;
  WM.defineMethods = function (proto, methods) {
    Object.keys(methods).forEach(function (key) { proto[key] = methods[key]; });
  };
  loadHost(host, "js/window-manager/04_window_state.js");

  var manager = new WindowManager();
  var focused = [];
  manager.openWindows = [
    { id: "chat", title: "Chat", ownerId: null },
    { id: "preview", title: "Preview", ownerId: "chat" },
  ];
  manager.activeWindowId = "preview";
  manager.getWindow = function (id) {
    return manager.openWindows.filter(function (win) { return win.id === id; })[0] || null;
  };
  manager.focus = function (id) { focused.push(id); manager.activeWindowId = id; };
  manager._updateDockActive = function () {};
  manager._closeNow("preview");

  assert(focused.indexOf("chat") !== -1,
    "closing Preview returns focus to its owner: " + focused.join(","));
  assert(manager.getWindow("preview") === null, "the Preview window is gone");
  assert(manager.getWindow("chat") !== null, "the caller window stays open");

  var forced = new WindowManager();
  var forcedFocus = [];
  forced.openWindows = [
    { id: "chat", title: "Chat", ownerId: null },
    { id: "preview", title: "Preview", ownerId: "chat" },
  ];
  forced.activeWindowId = "preview";
  forced.getWindow = function (id) {
    return forced.openWindows.filter(function (win) { return win.id === id; })[0] || null;
  };
  forced.focus = function (id) { forcedFocus.push(id); };
  forced._updateDockActive = function () {};
  forced._closeNow("preview", { force: true });
  assert(forcedFocus.length === 0, "forced child teardown does not steal focus");

  var unowned = new WindowManager();
  var unownedFocus = [];
  unowned.openWindows = [{ id: "preview", title: "Preview", ownerId: null }];
  unowned.activeWindowId = "preview";
  unowned.getWindow = function (id) {
    return unowned.openWindows.filter(function (win) { return win.id === id; })[0] || null;
  };
  unowned.focus = function (id) { unownedFocus.push(id); };
  unowned._updateDockActive = function () {};
  unowned._closeNow("preview");
  assert(unownedFocus.length === 0, "an unowned window has no caller to focus");
}

async function main() {
  await test("server declares every contextual Preview deep-link key", function () {
    var keys = declaredPreviewKeys();
    ["path", "file", "conversation", "conversation_id"].forEach(function (key) {
      assert(keys.indexOf(key) !== -1,
        "app_deep_links_extra.rs must declare the " + key + " key: " + keys.join(","));
    });
  });

  await test("internal Preview deep link opens directly with its context", runtimeChecks);
  await test("an ownerless Preview deep link inherits the active caller", ownerInferenceChecks);
  await test("a stale preview arg cannot force the Preview-mode offer", offerGuardChecks);
  await test("closing an owned Preview window returns focus to the caller", closeFocusChecks);

  console.log("\n" + pass + " passed, " + fail + " failed");
  if (fail > 0) process.exit(1);
}

main().catch(function (error) {
  console.log("[FAIL] harness :: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
