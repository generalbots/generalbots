#!/usr/bin/env node
"use strict";

/*
 * #4152 — the mobile shell went empty when Chat or Drive was chosen from the
 * sidebar drawer. The drawer closed and no app painted, because the deep-link
 * module carried an unbalanced brace: it never defined openDeepLink, so every
 * rail tile threw before a window existed.
 *
 * This regression parses the navigation module, boots the shipped window
 * manager + mobile rail in the tiny DOM at 390px and 650px, and exercises the
 * real paths: fresh launch, a second app (compact parking), a restored
 * minimized window, and the retry state when the app request fails.
 *
 * Copy reuses the existing action-retry / gb-state-error-desc catalogs.
 * No server, browser, network or cargo.
 * Run: node botui/ui/suite/tests/issue_4152_mobile_shell_navigation_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
  if (condition) {
    passed += 1;
  } else {
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
  }
}
function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

// The shared mini DOM has no HTML-snippet insertion; the window manager only
// uses it to add a status bar, which this scenario does not assert.
MiniNode.prototype.insertAdjacentHTML = function () {};

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function makeStorage() {
  return {
    map: Object.create(null),
    getItem(key) {
      return this.map[key] === undefined ? null : this.map[key];
    },
    setItem(key, value) {
      this.map[key] = String(value);
    },
    removeItem(key) {
      delete this.map[key];
    },
  };
}

function makeShell(width, options) {
  const opts = options || {};
  const doc = createDocument();
  doc.readyState = "complete";
  doc.body.innerHTML =
    '<div class="build-container">' +
    '<aside class="chat-sidebar collapsed" id="chatSidebar">' +
    '<nav class="chat-sidebar-apps" id="sidebarAppsNav"></nav>' +
    '<div class="chat-sidebar-collapsed-icons"><div class="chat-sidebar-collapsed-icon" data-app="chat" role="button" tabindex="0"></div></div>' +
    "</aside>" +
    '<div class="main-wrapper"><main class="workspace-v15" id="desktop-content" role="main"></main></div>' +
    "</div>";

  const workspace = doc.getElementById("desktop-content");
  const rect = {
    left: 0, top: 0, width: width, height: 780,
    right: width, bottom: 780, x: 0, y: 0,
  };
  workspace.getBoundingClientRect = function () { return rect; };
  const createElement = doc.createElement.bind(doc);
  doc.createElement = function (tag) {
    const el = createElement(tag);
    el.getBoundingClientRect = function () {
      return el.id === "desktop-content" ? rect : { left: 0, top: 0, width: width, height: 780, right: width, bottom: 780, x: 0, y: 0 };
    };
    return el;
  };

  const storage = makeStorage();
  const fetchState = { failLaunch: false, launches: 0 };
  const sandbox = {
    console: console,
    Promise: Promise,
    Date: Date,
    Math: Math,
    JSON: JSON,
    String: String,
    Object: Object,
    Array: Array,
    RegExp: RegExp,
    Number: Number,
    Set: Set,
    Map: Map,
    document: doc,
    navigator: { onLine: true },
    location: { search: "", href: "http://localhost:3000/suite/desktop.html", pathname: "/suite/desktop.html" },
    localStorage: storage,
    sessionStorage: storage,
    innerWidth: width,
    innerHeight: 780,
    setTimeout: function (fn) { fn(); return 1; },
    clearTimeout: function () {},
    setInterval: function () { return 1; },
    clearInterval: function () {},
    requestAnimationFrame: function (fn) { fn(); return 1; },
    addEventListener: function () {},
    removeEventListener: function () {},
    dispatchEvent: function () {},
    CustomEvent: function (name, init) { this.type = name; this.detail = init && init.detail; },
    matchMedia: function (query) {
      return {
        matches: /max-width:\s*768px/.test(query) ? width <= 768 : false,
        addEventListener: function () {},
        removeListener: function () {},
      };
    },
    MutationObserver: function () {
      this.observe = function () {};
      this.disconnect = function () {};
    },
    history: { pushState: function () {}, back: function () {} },
    GBSession: { isAuthenticated: function () { return true; } },
    GBPreviewMode: { isOn: function () { return false; }, set: function () {} },
    gbT: function (key, fallback, params) {
      let text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    gbLogError: function (error) { console.error("gbLogError", error); },
    gbStoreGet: function () { return null; },
    gbAppTitle: function (app) { return app.title; },
    fetch: function (url) {
      const target = String(url);
      if (target.indexOf("/suite/") === 0) {
        fetchState.launches += 1;
        if (opts.failLaunch && fetchState.failLaunch) {
          return Promise.reject(new Error("offline"));
        }
        return Promise.resolve({
          ok: true,
          text: function () { return Promise.resolve('<div class="app-content">App ready</div>'); },
          json: function () { return Promise.resolve({}); },
        });
      }
      return Promise.resolve({
        ok: true,
        text: function () { return Promise.resolve(""); },
        json: function () { return Promise.resolve({}); },
      });
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.self = sandbox;
  const ctx = vm.createContext(sandbox);

  [
    "js/window-manager/01_registry.js",
    "js/window-manager/01b_compat.js",
    "js/window-manager/02_class_core.js",
    "js/window-manager/03_window_chrome.js",
    "js/window-manager/04_window_state.js",
    "js/window-manager/06_deeplinks.js",
    "js/window-manager/09_compact_split.js",
    "js/mobile-nav.js",
  ].forEach(function (rel) {
    vm.runInContext(read(rel), ctx, { filename: rel });
  });

  const WM = ctx.__GBWindowManager;
  const proto = WM.WindowManager.prototype;
  proto._applyWindowPreference = function () {};
  proto._addTaskbarDockItem = function () {};
  proto._makeDraggable = function () {};
  proto._makeResizable = function () {};
  proto._statusBarInit = function () {};
  proto._trackRecent = function () {};
  proto.closeStartMenu = function () {};

  sandbox.WindowManager = new WM.WindowManager();
  sandbox.openDeepLink = function (appId, params, linkOpts) {
    return sandbox.WindowManager.openDeepLink(appId, params, linkOpts);
  };
  sandbox.MobileNav.init();

  function addTile(appId) {
    const tile = doc.createElement("div");
    tile.className = "gb-side-app-tile";
    tile.setAttribute("data-app-id", appId);
    tile.closest = function (selector) {
      return selector.indexOf(".gb-side-app-tile") !== -1 ? tile : null;
    };
    tile.addEventListener("click", function () {
      sandbox.openDeepLink(appId, {});
    });
    doc.getElementById("sidebarAppsNav").appendChild(tile);
    return tile;
  }

  return {
    doc: doc,
    ctx: ctx,
    sandbox: sandbox,
    manager: sandbox.WindowManager,
    fetchState: fetchState,
    addTile: addTile,
    visible: function (appId) {
      const el = doc.getElementById("window-" + appId);
      return !!el && el.style.display !== "none";
    },
    element: function (appId) {
      return doc.getElementById("window-" + appId);
    },
    body: function (appId) {
      return doc.getElementById("window-body-" + appId);
    },
    railOpen: function () {
      return doc.body.classList.contains("gb-rail-open");
    },
    resize: function (nextWidth) {
      sandbox.innerWidth = nextWidth;
      rect.width = nextWidth;
      rect.right = nextWidth;
    },
  };
}

async function scenario(width) {
  const label = width + "px";
  const run = makeShell(width);

  check(typeof run.manager.openDeepLink === "function",
    label + ": the navigation module defines openDeepLink");

  run.sandbox.MobileNav.open();
  check(run.railOpen(), label + ": opening the hamburger opens the rail drawer");

  run.addTile("chat").click();
  await flush(6);
  check(!run.railOpen(), label + ": choosing Chat closes the drawer");
  check(run.visible("chat"), label + ": choosing Chat paints a visible Chat window");
  check(!!run.element("chat") && run.element("chat").classList.contains("gb-window-sheet"),
    label + ": the phone window is the sheet that owns the viewport");

  const driveTile = run.addTile("drive");
  run.sandbox.MobileNav.open();
  driveTile.click();
  await flush(6);
  check(!run.railOpen(), label + ": choosing Drive closes the reopened drawer");
  check(run.visible("drive"), label + ": choosing Drive paints a visible Drive window");
  check(run.manager.openWindows.length === 2, label + ": both apps stay mounted");
  if (run.manager._compactLayout) {
    check(run.manager._compactLayout.activeId === "drive",
      label + ": Drive becomes the single active app");
    check(!run.visible("chat"), label + ": Chat is parked, not destroyed");
  } else {
    check(run.visible("chat"), label + ": a width with room keeps Chat visible");
  }

  // Narrow -> desktop -> narrow keeps the app the user was working on.
  run.resize(1280);
  run.manager._syncCompactLayout();
  check(!run.manager._isCompactLayout(), label + ": widening leaves single-app mode");
  check(run.visible("chat") && run.visible("drive"),
    label + ": widening restores both app windows");
  run.resize(width);
  run.manager._syncCompactLayout();
  check(run.manager._isCompactLayout(), label + ": shrinking returns to single-app mode");
  check(run.manager._compactLayout && run.manager._compactLayout.activeId === "drive",
    label + ": the visible active app survives the narrow round trip");
  check(run.visible("drive") && !run.visible("chat"),
    label + ": the round trip parks the other app, not the active one");

  // Restored session: the window exists but is minimized. A rail selection
  // must bring it back instead of leaving display:none.
  const restored = makeShell(width);
  restored.addTile("chat").click();
  await flush(4);
  restored.manager.toggleMinimize("chat");
  check(!restored.visible("chat"), label + ": a minimized restored app is hidden");
  restored.sandbox.MobileNav.open();
  restored.addTile("chat").click();
  await flush(4);
  check(!restored.railOpen(), label + ": reopening a minimized app closes the drawer");
  check(restored.visible("chat"), label + ": reopening a minimized app makes it visible");
  check(restored.manager.activeWindowId === "chat",
    label + ": the reopened app owns the focus");

  // A deep link to an already open app must not leave the workspace empty
  // when another window was parked in compact mode.
  run.sandbox.MobileNav.open();
  run.addTile("chat").click();
  await flush(4);
  check(run.visible("chat"), label + ": Chat comes back after Drive was active");
  check(!run.railOpen(), label + ": switching apps also closes the drawer");
}

async function retryScenario() {
  const run = makeShell(390, { failLaunch: true });
  run.fetchState.failLaunch = true;
  run.sandbox.MobileNav.open();
  run.addTile("chat").click();
  await flush(8);

  const body = run.body("chat");
  const retry = body && body.querySelector("[data-gb-launch-retry]");
  check(!!retry, "failure: a rejected app request paints an actionable retry state");
  check(!!retry && retry.textContent.trim() === "Retry", "failure: the retry control is labelled Retry");
  check(!!body && body.textContent.indexOf("The request failed") !== -1,
    "failure: the retry state explains the failure using the shared catalog string");

  run.fetchState.failLaunch = false;
  if (retry) retry.click();
  await flush(10);
  check(!run.body("chat").querySelector("[data-gb-launch-retry]"),
    "failure: a successful retry replaces the retry state");
  check(run.body("chat").textContent.indexOf("App ready") !== -1,
    "failure: the retried surface paints its content");
  check(run.visible("chat"), "failure: the window remains visible after retry");
}

async function main() {
  const navigation = read("js/window-manager/06_deeplinks.js");
  let parses = true;
  try {
    new vm.Script(navigation, { filename: "06_deeplinks.js" });
  } catch (error) {
    parses = false;
    check(false, "06_deeplinks.js must parse; a brace regression kills every deep link", String(error && error.message));
  }
  if (parses) check(true, "06_deeplinks.js parses and can define the deep-link contract");

  await scenario(390);
  await scenario(650);
  await retryScenario();

  console.log(passed + " passed, " + failed + " failed");
  process.exitCode = failed ? 1 : 0;
}

main().catch(function (error) {
  console.error("FAIL harness crashed: " + (error && error.stack ? error.stack : error));
  console.log(passed + " passed, " + (failed + 1) + " failed");
  process.exitCode = 1;
});
