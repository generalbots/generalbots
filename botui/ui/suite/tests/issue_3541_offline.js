"use strict";
/*
 * #3541 — App Store preview states whether an app can actually be opened.
 * Run: node botui/ui/suite/tests/issue_3541_offline.js
 *
 * Offline only: the Rust contract is read as text, the store document is never
 * fetched, and the real `openability.js` runs in the tiny shared sandbox.
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var load = h.load;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;

var ROOT = path.resolve(__dirname, "..", "..", "..", "..");
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var KEYS = [
  "store-detail-openable",
  "store-action-preview",
  "store-open-not-compiled",
  "store-open-missing-component",
  "store-preview-opening",
];

function repo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function helperSandbox() {
  var sandbox = makeSandbox(makeDocument());
  sandbox.context.gbT = function (key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  };
  load("store/openability.js", sandbox);
  return sandbox;
}

test("registry declares the launch contract and blocker order", function () {
  var launch = repo("botserver/src/apps/registry/launch.rs");
  ["NotCompiled", "MissingComponent", "NoRoute"].forEach(function (variant) {
    assert(launch.indexOf("    " + variant + ",") !== -1, "missing blocker " + variant);
  });
  ["not_compiled", "missing_component", "no_route"].forEach(function (code) {
    assert(launch.indexOf('"' + code + '"') !== -1, "missing wire code " + code);
  });
  var compiled = launch.indexOf("if !compiled");
  var available = launch.indexOf("if !available");
  var route = launch.indexOf("if !has_launch_route");
  assert(compiled >= 0 && available > compiled && route > available,
    "blocker order must be build, component, route");
  assert(launch.indexOf("pub fn has_launch_route") !== -1, "route predicate is exported");
});

test("catalog publishes one openable verdict beside compiled/available", function () {
  var catalog = repo("botserver/src/apps/catalog_handler.rs");
  assert(catalog.indexOf("registry::launch_blocker(compiled, available, &a.url)") !== -1,
    "catalog does not compute the launch verdict");
  assert(catalog.indexOf('"openable": open_blocker.is_none()') !== -1,
    "catalog does not publish openable");
  assert(catalog.indexOf('"open_blocker": open_blocker.map(registry::OpenBlocker::code)') !== -1,
    "catalog does not publish the blocker code");
  var dynamic = repo("botserver/src/apps/bot_launcher_apps.rs");
  assert(dynamic.indexOf('"openable": true') !== -1, "dynamic tiles omit openable");
  assert(dynamic.indexOf('"open_blocker": serde_json::Value::Null') !== -1,
    "dynamic tiles omit the blocker field");
});

test("store preview carries the verdict, blocker text and a Preview action", function () {
  var store = src("store/store.js");
  assert(store.indexOf("openable: a.openable !== false") !== -1, "catalog verdict dropped");
  assert(store.indexOf("open_blocker: a.open_blocker") !== -1, "blocker code dropped");
  assert(store.indexOf("store-detail-openable") !== -1, "detail sheet has no verdict row");
  assert(store.indexOf("storeDetailPreview") !== -1, "detail sheet has no preview button");
  assert(store.indexOf("store-action-preview") !== -1, "preview action has no label");
  assert(store.indexOf("store-app-blocked") !== -1, "blocked cards stay silent");
  assert(store.indexOf("if (!openVerdict(app).openable)") !== -1,
    "install/open action does not honour the verdict");
  assert(store.indexOf("previewApp(app)") !== -1, "preview action is not bound");
  assert(store.indexOf("openability: openVerdict") !== -1, "verdict is not testable");
  var html = src("store/store.html");
  assert(html.indexOf("openability.js") !== -1, "page does not load the contract");
  assert(html.indexOf("openability.js") < html.indexOf("store.js"),
    "the contract must load before the store");
});

test("every locale translates the new preview strings", function () {
  LOCALES.forEach(function (locale) {
    var text = repo("botlib/locales/" + locale + "/apps.ftl");
    KEYS.forEach(function (key) {
      assert(new RegExp("^" + key + " = .+", "m").test(text),
        locale + " is missing " + key);
    });
  });
});

test("verdict matches build, component, route and the server override", function () {
  var helper = helperSandbox().context.GBStoreOpenability;
  var base = {
    id: "calendar",
    compiled: true,
    available: true,
    url: "/suite/calendar/calendar.html",
    openable: true,
    open_blocker: "",
  };
  assert(helper.verdict(base).openable === true, "a complete app opens");
  assert(helper.verdict(Object.assign({}, base, { compiled: false })).blocker === "not_compiled",
    "uncompiled app must be blocked");
  assert(helper.verdict(Object.assign({}, base, { available: false })).blocker === "missing_component",
    "missing component must be blocked");
  assert(helper.verdict(Object.assign({}, base, { url: "" })).blocker === "no_route",
    "no route must be blocked");
  assert(helper.verdict(Object.assign({}, base, { url: "#panel" })).blocker === "no_route",
    "fragment placeholders are not routes");
  assert(helper.verdict(Object.assign({}, base, {
    openable: false,
    open_blocker: "missing_component",
  })).blocker === "missing_component", "server verdict wins");
});

test("blocker text names the real cause and preview launches through deep links", function () {
  var sandbox = helperSandbox();
  var helper = sandbox.context.GBStoreOpenability;
  var app = { title: "Mail", unavailable_reason: "Needs the mail server (Stalwart)" };
  assert(helper.label(app, { blocker: "not_compiled" }).indexOf("does not include") !== -1,
    "build blocker is explained");
  assert(helper.label(app, { blocker: "missing_component" }).indexOf("Stalwart") !== -1,
    "component requirement is reused");
  assert(helper.label(app, { blocker: "no_route" }).indexOf("no launch route") !== -1,
    "missing route is explained");
  var store = src("store/store.js");
  assert(store.indexOf("openDeepLink(app.id") !== -1,
    "preview must resolve the app through the shared deep link");
  assert(store.indexOf("previewApp(app)") !== -1, "preview action must be wired");
});

test("store exports the verdict for previews and older catalogs still work", function () {
  var sandbox = makeSandbox(makeDocument());
  load("store/openability.js", sandbox);
  load("store/store.js", sandbox);
  var store = sandbox.context.GBAppStore;
  assert(store && typeof store.openability === "function", "store does not export openability");
  var verdict = store.openability({ compiled: false, available: true, url: "/suite/x.html" });
  assert(verdict.openable === false && verdict.blocker === "not_compiled",
    "store export does not use the contract");
  var legacy = store.openability({ compiled: true, available: true, url: "/suite/x.html" });
  assert(legacy.openable === true, "a catalog without openable keeps working");
});

h.finish();
