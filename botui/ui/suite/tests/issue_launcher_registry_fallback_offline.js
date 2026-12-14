"use strict";
/*
 * Launcher registry fallback — a launch must not depend on the product filter.
 *
 * Live defect (prod c6fdb613): the retail product lists
 * drive/terminal/integrations/chat/sheet/editor, so the rebuilt
 * `window.APPS_REGISTRY` has no `retail` or `kyc` entry. A programmatic or
 * restored `launchFromMenu('retail', 'Retail')` therefore resolved no app, no
 * `hxGet`, and returned a 197 B loading shell with 0 requests. The shell still
 * serves those apps: `WM.APPS_REGISTRY` keeps the unfiltered registry, so
 * launch resolution must fall back to it while the start menu stays
 * product-filtered (an app that is not a tile may still be launched).
 *
 * Offline only: the shipped modules run in the shared tiny DOM. No server,
 * browser, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_launcher_registry_fallback_offline.js
 */
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;
var flush = h.flush;

// The retail product from the live defect: these are the only ids the filtered
// registry keeps, so retail/kyc are addressable but not listable.
var PRODUCT_APPS = ["drive", "terminal", "integrations", "chat", "sheet", "editor"];
var FALLBACK_HX = {
  retail: "/suite/retail/retail.html",
  kyc: "/suite/kyc/kyc.html",
};
var APP_HTML = '<div id="app-content">loaded</div>';
var WS_RECT = {
  left: 48, top: 0, width: 1232, height: 800,
  right: 1280, bottom: 800, x: 48, y: 0,
};

function boot() {
  var doc = makeDocument();
  var workspace = doc.createElement("main");
  workspace.id = "desktop-content";
  workspace.className = "workspace-v15";
  workspace.getBoundingClientRect = function () { return WS_RECT; };
  workspace.clientLeft = 0;
  workspace.clientTop = 0;
  workspace.clientWidth = WS_RECT.width;
  workspace.clientHeight = WS_RECT.height;
  doc.body.appendChild(workspace);

  // `open()` builds the chrome with insertAdjacentHTML; the tiny DOM has no
  // parser, so the window element only needs the call to exist.
  var createElement = doc.createElement;
  doc.createElement = function (tag) {
    var el = createElement(tag);
    el.insertAdjacentHTML = function () {};
    return el;
  };

  var sandbox = makeSandbox(doc);
  var env = { doc: doc, fetches: [], injected: [], sandbox: sandbox };
  var context = sandbox.context;
  context.innerWidth = 1280;
  context.innerHeight = 800;
  context.location = { search: "", href: "", pathname: "/" };
  context.URLSearchParams = URLSearchParams;
  context.sessionStorage = {
    getItem: function () { return null; },
    setItem: function () {},
    removeItem: function () {},
  };
  context.gbStoreGet = function () { return []; };
  context.fetch = function (url) {
    var target = String(url);
    // The registry's /api/product and /api/apps/catalog probes must not
    // rebuild the registry mid-test; a never-settling thenable keeps the
    // sandbox registry exactly the filtered list the test set.
    if (target.indexOf("/api/") === 0) {
      return { then: function () { return this; }, catch: function () { return this; } };
    }
    env.fetches.push(target);
    return Promise.resolve({
      text: function () { return Promise.resolve(APP_HTML); },
    });
  };

  load("js/window-manager/01_registry.js", sandbox);
  load("js/window-manager/02_class_core.js", sandbox);
  load("js/window-manager/03_window_chrome.js", sandbox);
  load("js/window-manager/05_start_menu.js", sandbox);
  // `getWindow`/`getApp` live with the navigation module; the launcher reads
  // them, so load the shipped file (its deep-link path is not under test).
  load("js/window-manager/06_deeplinks.js", sandbox);

  var WM = context.__GBWindowManager;
  var proto = WM.WindowManager.prototype;
  proto.focus = function () {};
  proto._makeDraggable = function () {};
  proto._makeResizable = function () {};
  proto._addTaskbarDockItem = function () {};
  proto._trackRecent = function () {};
  proto._applyWindowPreference = function () {};
  proto._statusBarInit = function () {};
  proto._clampWindowIntoView = function () {};
  proto._injectBodyContent = function (id, html) {
    env.injected.push({ id: id, html: html });
  };

  env.WM = WM;
  env.manager = new WM.WindowManager();

  // Reproduce the live product: only listed apps survive the registry rebuild,
  // while WM.APPS_REGISTRY keeps every app the shell can address.
  context.productConfig = { apps: PRODUCT_APPS.slice() };
  context.GBPreviewMode = WM.GBPreviewMode;
  context.APPS_REGISTRY = WM.APPS_REGISTRY.filter(function (app) {
    return PRODUCT_APPS.indexOf(app.id) !== -1;
  });
  return env;
}

function tick() {
  return new Promise(function (resolve) { setTimeout(resolve, 0); });
}

function windowEl(env, id) {
  return env.doc.getElementById("window-" + id);
}

function lastFetch(env) {
  return env.fetches.length ? env.fetches[env.fetches.length - 1] : "";
}

test("the live product filter drops retail/kyc from window.APPS_REGISTRY", function () {
  var env = boot();
  var filtered = env.sandbox.context.APPS_REGISTRY.map(function (app) { return app.id; });
  assert(filtered.indexOf("retail") === -1, "retail is not in the filtered launcher registry");
  assert(filtered.indexOf("kyc") === -1, "kyc is not in the filtered launcher registry");
  assert(env.WM.APPS_REGISTRY.some(function (app) { return app.id === "retail"; }),
    "the unfiltered registry still addresses retail");
  assert(env.WM.APPS_REGISTRY.some(function (app) { return app.id === "kyc"; }),
    "the unfiltered registry still addresses kyc");
});

test("2-arg launch of retail fetches its hxGet from WM.APPS_REGISTRY", function () {
  var env = boot();
  env.manager.launchFromMenu("retail", "Retail");
  flush(env.sandbox);
  assert(windowEl(env, "retail"), "window-retail is created");
  // The tiny DOM has no HTML parser, so `open()` cannot build the body host;
  // provide it before the fetch resolves so the inject path can run.
  var body = env.doc.createElement("div");
  body.id = "window-body-retail";
  env.doc.body.appendChild(body);
  return tick().then(function () {
    assert(env.fetches.length === 1,
      "exactly one request is issued, got " + JSON.stringify(env.fetches));
    assert(lastFetch(env).indexOf(FALLBACK_HX.retail + "?") === 0,
      "retail hxGet fetched: " + lastFetch(env));
    assert(env.injected.some(function (entry) { return entry.html === APP_HTML; }),
      "the fetched markup reaches the window body");
  });
});

test("2-arg launch of kyc keeps the caller title and fetches its hxGet", function () {
  var env = boot();
  env.manager.launchFromMenu("kyc", "KYC");
  flush(env.sandbox);
  var win = env.manager.getWindow("kyc");
  assert(win && win.title === "KYC", "the explicit title wins");
  assert(windowEl(env, "kyc"), "window-kyc is created");
  return tick().then(function () {
    assert(env.fetches.length === 1 && lastFetch(env).indexOf(FALLBACK_HX.kyc + "?") === 0,
      "kyc hxGet fetched: " + lastFetch(env));
  });
});

test("reload-restore: a restored 2-arg launch uses the same registry fallback", function () {
  // A reload rebuilds the product-filtered window.APPS_REGISTRY; the restored
  // session only carries the app id, so hxGet must come from the registry.
  var env = boot();
  env.manager.launchFromMenu("retail", "Retail");
  flush(env.sandbox);
  return tick().then(function () {
    assert(env.fetches.length === 1 && lastFetch(env).indexOf(FALLBACK_HX.retail + "?") === 0,
      "restored retail resolves its hxGet, not /suite/partials/retail.html");

    var again = boot();
    again.manager.launchFromMenu("kyc", "KYC", "", { width: 980, height: 640 });
    flush(again.sandbox);
    var win = again.manager.getWindow("kyc");
    assert(win && win.title === "KYC", "restore with geometry keeps the title");
    return tick().then(function () {
      assert(again.fetches.length === 1 &&
        lastFetch(again).indexOf(FALLBACK_HX.kyc + "?") === 0,
        "restore with geometry fetches kyc hxGet: " + lastFetch(again));
    });
  });
});

test("a launch before the registry is rebuilt resolves through WM.APPS_REGISTRY", function () {
  // The reload-restore timer can fire before the product fetch lands, so the
  // page-global registry may not exist yet.
  var env = boot();
  delete env.sandbox.context.APPS_REGISTRY;
  env.manager.launchFromMenu("retail", "Retail");
  flush(env.sandbox);
  assert(windowEl(env, "retail"), "window-retail is created");
  return tick().then(function () {
    assert(env.fetches.length === 1 && lastFetch(env).indexOf(FALLBACK_HX.retail + "?") === 0,
      "retail hxGet fetched without window.APPS_REGISTRY: " + lastFetch(env));
  });
});

test("the product filter still hides the retail tile from the start menu", function () {
  var env = boot();
  var html = env.manager._buildStartMenuHTML();
  assert(html.indexOf('data-app-id="chat"') !== -1, "a product app is still listed");
  assert(html.indexOf('data-app-id="retail"') === -1, "retail stays out of the menu");
  assert(html.indexOf('data-app-id="kyc"') === -1, "kyc stays out of the menu");
});

test("an id no registry addresses still opens a shell without a request", function () {
  var env = boot();
  env.manager.launchFromMenu("ghost-app", "Ghost");
  flush(env.sandbox);
  assert(windowEl(env, "ghost-app"), "the shell still opens");
  return tick().then(function () {
    assert(env.fetches.length === 0, "no guessed URL is fetched");
  });
});

h.finish();
