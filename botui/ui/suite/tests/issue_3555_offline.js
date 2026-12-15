"use strict";
/*
 * #3555 — suite navigation reconciliation.
 * Run: node botui/ui/suite/tests/issue_3555_offline.js
 *
 * Offline only: both catalogs are parsed as text, then the real registry,
 * compatibility resolver, deep links and pinned-launcher run in the tiny
 * shared DOM sandbox. No server, browser, network or cargo is used.
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROOT = path.resolve(__dirname, "..", "..", "..", "..");
var REGISTRY = "js/window-manager/01_registry.js";
var COMPAT = "js/window-manager/01b_compat.js";
var DEEPLINK = "js/window-manager/06_deeplinks.js";

var RETIRED = ["clock-widget", "concierge", "compliance", "templates", "templates-app"];

function repo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function idsIn(text) {
  var out = [];
  var re = /id:\s*"([^"]+)"/g;
  var m;
  while ((m = re.exec(text)) !== null) out.push(m[1]);
  return out;
}
function registryBlock(file) {
  var text = src(file);
  var start = text.indexOf("const APPS_REGISTRY = [");
  assert(start >= 0, "APPS_REGISTRY not found in " + file);
  var end = text.indexOf("\n];", start);
  assert(end > start, "APPS_REGISTRY array not closed in " + file);
  return text.slice(start, end);
}
function productList(text, key) {
  var m = new RegExp("^" + key + "=(.*)$", "m").exec(text);
  return m ? m[1].split(",").map(function (s) { return s.trim(); }).filter(Boolean) : [];
}
function registrySandbox() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.sessionStorage = {
    getItem: function () { return null; },
    setItem: function () {},
    removeItem: function () {},
  };
  sandbox.context.fetch = function () { return Promise.resolve({ ok: false }); };
  return sandbox;
}
function loadRegistry(sandbox) {
  load(REGISTRY, sandbox);
  load(COMPAT, sandbox);
  return sandbox.context.__GBWindowManager;
}

// ----- both catalogs -------------------------------------------------------
test("client and server catalogs carry the same stable id set", function () {
  var client = idsIn(registryBlock(REGISTRY));
  var server = idsIn(repo("botserver/src/apps/registry/entries.rs"))
    .concat(idsIn(repo("botserver/src/apps/registry/entries_extra.rs")));
  var clientSet = new Set(client);
  var serverSet = new Set(server);
  assert(client.length === clientSet.size, "duplicate client registry ids");
  assert(server.length === serverSet.size, "duplicate server registry ids");
  var onlyClient = client.filter(function (id) { return !serverSet.has(id); });
  var onlyServer = server.filter(function (id) { return !clientSet.has(id); });
  assert(onlyClient.length === 0, "client-only ids: " + onlyClient.join(", "));
  assert(onlyServer.length === 0, "server-only ids: " + onlyServer.join(", "));
  assert(clientSet.size > 60, "catalog unexpectedly small: " + clientSet.size);
  RETIRED.forEach(function (id) {
    assert(!clientSet.has(id), "retired id still in the client registry: " + id);
    assert(!serverSet.has(id), "retired id still in the server registry: " + id);
  });
});

test("product profiles classify the same surviving ids exactly once", function () {
  var client = new Set(idsIn(registryBlock(REGISTRY)));
  ["botserver/.product", "botserver/.product.desktop-local"].forEach(function (file) {
    var text = repo(file);
    var all = productList(text, "apps")
      .concat(productList(text, "preview_apps"))
      .concat(productList(text, "hidden_apps"));
    var seen = new Set();
    all.forEach(function (id) {
      assert(!seen.has(id), file + " classifies " + id + " twice");
      seen.add(id);
      assert(client.has(id) || id === "sources", file + " names unknown id " + id);
      assert(RETIRED.indexOf(id) === -1, file + " still advertises " + id);
    });
    client.forEach(function (id) {
      if (id === "about" || id === "settings" || id === "auth") return;
      assert(seen.has(id), file + " does not classify registry app " + id);
    });
  });
});

// ----- compatibility table -------------------------------------------------
test("aliases and host-only routes point only at permitted destinations", function () {
  var sandbox = registrySandbox();
  var WM = loadRegistry(sandbox);
  var ids = new Set(WM.APPS_REGISTRY.map(function (app) { return app.id; }));

  function resolved(id) { return WM.resolveAppId(id, {}, "test"); }
  assert(resolved("templates").id === "campaigns", "templates -> Campaigns");
  assert(resolved("templates-app").id === "campaigns", "templates-app -> Campaigns");
  assert(resolved("templates").params.tab === "templates", "templates opens its tab");
  assert(resolved("clock-widget").id === "clock", "clock-widget -> Clock");
  assert(resolved("crm").id === "xrm", "crm -> XRM");
  assert(resolved("sales").id === "xrm", "sales -> XRM");
  assert(resolved("admin").id === "settings", "admin -> Settings");
  assert(resolved("auth").id === "settings", "auth is a host-only Settings route");
  assert(resolved("assistant").id === "chat", "assistant shell -> Chat");
  assert(resolved("widgets").id === "clock", "widgets -> Clock");
  assert(resolved("dashboards").status === "host-only", "dashboards is host-only");
  assert(resolved("dashboards").url === "/suite/dashboards/dashboards.html", "dashboards URL");
  assert(resolved("concierge").status === "removed", "concierge is removed");
  assert(resolved("compliance").status === "removed", "compliance is removed");
  assert(resolved("ghost-id").status === "unknown", "unknown ids stay unknown");
  assert(WM.unmatchedAppIds().indexOf("test:ghost-id") !== -1, "unknown id is reported");

  Object.keys(WM.APP_ALIASES).forEach(function (id) {
    var target = resolved(id).id;
    assert(ids.has(target), "alias " + id + " targets missing app " + target);
  });
  Object.keys(WM.HOST_ONLY_ROUTES).forEach(function (id) {
    var route = WM.HOST_ONLY_ROUTES[id];
    if (route.app) assert(ids.has(route.app), "host-only " + id + " targets missing app " + route.app);
    if (route.url) {
      assert(route.url.indexOf("/suite/") === 0, "host-only " + id + " has a suite URL");
      assert(fs.existsSync(path.join(ROOT, "botui/ui" + route.url)), "host-only " + id + " URL exists");
    }
    assert(!!route.app !== !!route.url, "host-only " + id + " names exactly one destination");
  });
  Object.keys(WM.PIN_ALIASES).forEach(function (id) {
    assert(ids.has(WM.PIN_ALIASES[id]), "pin alias " + id + " targets a missing app");
  });
});

// ----- restored sessions ---------------------------------------------------
test("stored pins migrate to the surviving surface and drop dead ids", function () {
  var sandbox = registrySandbox();
  var WM = loadRegistry(sandbox);
  sandbox.context.APPS_REGISTRY = WM.APPS_REGISTRY.slice();
  sandbox.context.gbStoreGet = function () {
    return [
      { kind: "app", appId: "templates" },
      { kind: "app", appId: "clock-widget" },
      { kind: "app", appId: "minutes" },
      { kind: "app", appId: "crm" },
      { kind: "app", appId: "concierge" },
      { kind: "app", appId: "compliance" },
      { kind: "app", appId: "ghost-pin" },
      { kind: "widget", appId: "clock-widget", id: "app-clock-widget" },
    ];
  };
  load("js/gb-icons.js", sandbox);
  load("js/pinned-launcher.js", sandbox);
  var pins = sandbox.context.GBPinnedLauncher.list();
  var appIds = pins.filter(function (p) { return p.kind === "app"; })
    .map(function (p) { return p.appId; });
  assert(appIds.indexOf("campaigns") !== -1, "Templates pin -> Campaigns");
  assert(appIds.indexOf("clock") !== -1, "clock-widget pin -> Clock");
  assert(appIds.indexOf("meet") !== -1, "Minutes pin -> Meet");
  assert(appIds.indexOf("xrm") !== -1, "crm pin -> XRM");
  ["templates", "clock-widget", "minutes", "concierge", "compliance", "ghost-pin"]
    .forEach(function (id) { assert(appIds.indexOf(id) === -1, "stale pin survived: " + id); });
  var widget = pins.filter(function (p) { return p.kind === "widget"; })[0];
  assert(widget && widget.appId === "clock" && widget.id === "app-clock", "widget layout migrates");
  appIds.forEach(function (id) {
    assert(WM.APPS_REGISTRY.some(function (app) { return app.id === id; }),
      "pin has no registry entry: " + id);
  });
  assert(sandbox.context.__GBWindowManager.unmatchedAppIds().indexOf("pin:ghost-pin") !== -1,
    "dropped unknown pin is reported");
});

// ----- actual navigation ---------------------------------------------------
function navSandbox() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.GBPreviewMode = { isOn: function () { return false; } };
  var state = { fetch: [], opened: [], injected: [], closed: [] };
  sandbox.context.fetch = function (url) {
    state.fetch.push(url);
    return { then: function () { return this; }, catch: function () { return this; } };
  };
  var WM = loadRegistry(sandbox);
  WM.defineMethods = function (proto, methods) { Object.assign(proto, methods); };
  WM.WindowManager = function WindowManager() {};
  var proto = WM.WindowManager.prototype;
  proto.openWindows = [];
  proto.closeStartMenu = function () {};
  proto.getWindow = function () { return null; };
  proto.open = function (id, title) {
    state.opened.push({ id: id, title: title });
    var body = doc.createElement("div");
    body.id = "window-body-" + id;
    doc.body.appendChild(body);
  };
  proto.close = function (id) { state.closed.push(id); };
  proto.focus = function () {};
  proto._clampWindowIntoView = function () {};
  proto._injectBodyContent = function (id, html) { state.injected.push({ id: id, html: html }); };
  sandbox.context.APPS_REGISTRY = WM.APPS_REGISTRY.slice();
  load(DEEPLINK, sandbox);
  return { sandbox: sandbox, WM: WM, state: state,
    manager: function () { return new WM.WindowManager(); } };
}

test("navigation resolves compatibility, host-only and removed ids", function () {
  var nav = navSandbox();
  nav.state.fetch.length = 0;

  nav.manager().openDeepLink("templates", { template: "tpl-4" }, {});
  assert(nav.state.fetch.length === 1, "templates issues one request");
  assert(nav.state.fetch[0].indexOf("/suite/campaigns/campaigns.html?") === 0,
    "templates opens Campaigns: " + nav.state.fetch[0]);
  assert(nav.state.fetch[0].indexOf("tab=templates") !== -1, "templates tab preserved");
  assert(nav.state.fetch[0].indexOf("template=tpl-4") !== -1, "template id preserved");

  nav.state.fetch.length = 0;
  nav.manager().openDeepLink("clock-widget", {}, {});
  assert(nav.state.fetch.length === 1 &&
    nav.state.fetch[0].indexOf("/suite/clock/clock.html?") === 0,
    "old widget link opens Clock: " + nav.state.fetch[0]);

  nav.state.fetch.length = 0;
  nav.state.injected.length = 0;
  nav.manager().openDeepLink("concierge", {}, {});
  assert(nav.state.fetch.length === 0, "removed app issues no request");
  assert(nav.state.injected.length === 1, "removed app explains itself");
  assert(nav.state.injected[0].html.indexOf("data-gb-removed-close") !== -1,
    "removed explanation has a dismiss action");
  assert(nav.state.injected[0].html.indexOf("data-gb-removed-open") !== -1,
    "removed app offers its authorized destination");

  nav.state.fetch.length = 0;
  nav.manager().openDeepLink("dashboards", {}, {});
  assert(nav.state.fetch.length === 1 &&
    nav.state.fetch[0].indexOf("/suite/dashboards/dashboards.html?") === 0,
    "host-only page is fetched, not a blank partial: " + nav.state.fetch[0]);

  nav.state.fetch.length = 0;
  nav.manager().openDeepLink("mystery", {}, {});
  assert(nav.state.fetch.length === 1 &&
    nav.state.fetch[0].indexOf("/suite/partials/mystery.html?") === 0,
    "unknown id keeps the legacy fallback");
  assert(nav.WM.unmatchedAppIds().indexOf("deep-link:mystery") !== -1,
    "unknown navigation is reported, never silent");
});

test("internal and admin surfaces keep their approved host", function () {
  var nav = navSandbox();

  nav.state.fetch.length = 0;
  nav.manager().openDeepLink("minutes", { meeting_id: "m-1" }, {});
  assert(nav.state.fetch.length === 1 &&
    nav.state.fetch[0].indexOf("/suite/minutes/minutes.html?") === 0,
    "Minutes opens from its approved deep link");

  nav.state.fetch.length = 0;
  nav.state.injected.length = 0;
  nav.manager().openDeepLink("events", {}, {});
  assert(nav.state.fetch.length === 0, "admin console never loads for a non-admin");
  assert(nav.state.injected.length === 1 &&
    /administrator/i.test(nav.state.injected[0].html),
    "non-admin gets a readable explanation");

  nav.state.fetch.length = 0;
  nav.manager().openDeepLink("auth", {}, {});
  assert(nav.state.fetch.length === 1 &&
    nav.state.fetch[0].indexOf("/suite/settings/index.html?section=account") === 0,
    "host-only auth route lands in Settings: " + nav.state.fetch[0]);
});

// ----- public app list -----------------------------------------------------
test("anonymous public list is stable and excludes discovery-only entries", function () {
  // The embedded list is the stub catalog, so read it before installing the
  // fake API responses (the module fetches on load).
  var probe = registrySandbox();
  load(REGISTRY, probe);
  var embedded = probe.context.__GBWindowManager.APPS_REGISTRY;
  var catalog = embedded.map(function (app) {
    return {
      id: app.id,
      title: app.title,
      category: app.category,
      url: app.hxGet,
      launcher_visibility: app.internal ? "internal" : app.admin ? "admin" : "always",
      enabled: true,
      compiled: true,
    };
  });
  var sandbox = registrySandbox();
  sandbox.context.fetch = function (url) {
    if (url === "/api/product") {
      return Promise.resolve({ ok: true, json: function () {
        return Promise.resolve({ apps: embedded.map(function (a) { return a.id; }), preview_apps: [] });
      } });
    }
    if (url === "/api/apps/catalog") {
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ apps: catalog }); } });
    }
    return Promise.resolve({ ok: false });
  };
  load(REGISTRY, sandbox);
  load(COMPAT, sandbox);
  var WM = sandbox.context.__GBWindowManager;
  return new Promise(function (resolve) { setTimeout(resolve, 25); }).then(function () {
    var list = sandbox.context.APPS_REGISTRY || [];
    var ids = list.map(function (app) { return app.id; });
    assert(ids.length > 0, "public list was not built");
    assert(new Set(ids).size === ids.length, "public list repeats an icon/id");
    ["drive", "terminal", "editor", "browser", "integrations", "migration"]
      .forEach(function (id) { assert(ids.indexOf(id) === -1, "anonymous list leaks " + id); });
    ["chat", "settings", "about"].forEach(function (id) {
      assert(ids.indexOf(id) !== -1, "public list is missing " + id);
    });
    var byId = {};
    list.forEach(function (app) { byId[app.id] = app; });
    assert(byId.minutes && !WM.isDiscoverableApp(byId.minutes), "Minutes stays deep-link only");
    assert(byId.preview && !WM.isDiscoverableApp(byId.preview), "Preview stays deep-link only");
    assert(byId.events && !WM.isDiscoverableApp(byId.events), "Events stays admin-only");
    assert(WM.isDiscoverableApp(byId.chat), "Chat is discoverable");
    load("js/gb-icons.js", sandbox);
    list.forEach(function (app) {
      assert(sandbox.context.GBIcons.appIds.includes(app.id), "public app without a catalog icon: " + app.id);
      assert(app.hxGet, "public app without a launch route: " + app.id);
    });
    var before = ids.slice().sort().join(",");
    WM.refreshAppsCatalog();
    var after = (sandbox.context.APPS_REGISTRY || []).map(function (app) { return app.id; }).sort().join(",");
    assert(before === after, "restoring a session changes the public app list");
  });
});

test("discovery surfaces route through the resolver", function () {
  var store = src("store/store.js");
  var spotlight = src("js/spotlight.js");
  var opener = store;
  var openabilityPath = path.join(ROOT, "botui/ui/suite/store/openability.js");
  if (fs.existsSync(openabilityPath)) opener += fs.readFileSync(openabilityPath, "utf8");
  assert(store.indexOf("a.discoverable === false") !== -1, "store honours the server verdict");
  assert(store.indexOf("launcher_visibility === \"internal\"") !== -1, "store hides internal entries");
  assert(opener.indexOf("openDeepLink(app.id") !== -1, "store opens through the resolver");
  assert(spotlight.indexOf("openDeepLink(r.id") !== -1, "search opens through the resolver");
  var ui = repo("botui/src/ui_server/mod.rs");
  assert(ui.indexOf("/suite/widgets/clock.html") !== -1, "retired widget URL is routed");
  assert(ui.indexOf("/suite/clock/clock.html?widget=1") !== -1, "old widget URL lands on Clock");
});

h.finish();
