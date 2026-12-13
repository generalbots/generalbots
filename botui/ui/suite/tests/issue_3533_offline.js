"use strict";
/* #3533 — old clock shortcuts resolve to the single Clock view.
 * Run: node botui/ui/suite/tests/issue_3533_offline.js */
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

function sandboxWithWindow() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "", pathname: "/" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.fetch = function () {
    return { then: function () { return this; }, catch: function () { return this; } };
  };
  return { doc: doc, sandbox: sandbox };
}

function loadCompat(doc) {
  var sandbox = sandboxWithWindow().sandbox;
  sandbox.context.document = doc;
  load("js/window-manager/01_registry.js", sandbox);
  load("js/window-manager/01b_compat.js", sandbox);
  return sandbox;
}

test("old widget ids and the widgets host route resolve to Clock", function () {
  var sandbox = loadCompat(makeDocument());
  var WM = sandbox.context.__GBWindowManager;
  assert(WM.resolveAppId("clock-widget", {}, "test").id === "clock", "clock-widget -> Clock");
  assert(WM.resolveAppId("widgets", {}, "test").id === "clock", "widgets route -> Clock");
  assert(WM.resolveAppId("clock", {}, "test").status === "registered", "clock stays registered");
  var clock = WM.APPS_REGISTRY.filter(function (app) { return app.id === "clock"; });
  assert(clock.length === 1, "exactly one Clock registry entry");
  assert(clock[0].hxGet === "/suite/clock/clock.html", "Clock opens the main view");
});

test("both stored clock ids collapse to one widget and one partial", function () {
  var doc = makeDocument();
  var sandbox = sandboxWithWindow().sandbox;
  sandbox.context.document = doc;
  sandbox.context.APPS_REGISTRY = [{ id: "clock", title: "Clock", hxGet: "/suite/clock/clock.html" }];
  sandbox.context.gbStoreGet = function () {
    return [
      { id: "app-clock-widget", kind: "app", appId: "clock-widget",
        partial: "/suite/widgets/clock.html", x: 10, y: 10 },
      { id: "app-clock", kind: "app", appId: "clock", x: 20, y: 20 },
    ];
  };
  sandbox.context.GBWidgetRenderer = {
    mount: function (inst) {
      var el = doc.createElement("div");
      el.id = "gb-widget-" + inst.id;
      return el;
    },
    refreshBody: function () {},
  };
  load("js/widget-registry.js", sandbox);
  var widgets = sandbox.context.GBWidgets;
  widgets.init(doc.body);
  var list = widgets.list();
  assert(list.length === 1, "one widget instance after restore, got " + list.length);
  assert(list[0].id === "app-clock", "instance id is app-clock");
  assert(list[0].appId === "clock", "instance app id is clock");
  assert(list[0].partial === "/suite/clock/clock.html?widget=1",
    "legacy partial points at the shared widget view");
  widgets.systemWidgets().forEach(function (def) {
    assert(def.partial !== "/suite/widgets/clock.html", "no duplicate clock partial");
  });
});

test("two deep links open one Clock request and one window", function () {
  var doc = makeDocument();
  var sandbox = sandboxWithWindow().sandbox;
  sandbox.context.document = doc;
  sandbox.context.location = { search: "", href: "" };
  load("js/window-manager/01_registry.js", sandbox);
  load("js/window-manager/01b_compat.js", sandbox);
  var WM = sandbox.context.__GBWindowManager;
  var state = { fetch: [], opened: [] };
  WM.defineMethods = function (proto, methods) { Object.assign(proto, methods); };
  WM.WindowManager = function WindowManager() {};
  var proto = WM.WindowManager.prototype;
  proto.openWindows = [];
  proto.closeStartMenu = function () {};
  proto.getWindow = function (id) {
    return this.openWindows.filter(function (w) { return w.id === id; })[0] || null;
  };
  proto.open = function (id, title) {
    state.opened.push({ id: id, title: title });
    this.openWindows.push({ id: id, title: title });
  };
  proto.close = function () {};
  proto.focus = function () {};
  proto._clampWindowIntoView = function () {};
  proto._injectBodyContent = function () {};
  sandbox.context.APPS_REGISTRY = WM.APPS_REGISTRY.slice();
  sandbox.context.GBPreviewMode = { isOn: function () { return false; }, set: function () {} };
  sandbox.context.fetch = function (url) {
    state.fetch.push(url);
    return { then: function () { return this; }, catch: function () { return this; } };
  };
  load("js/window-manager/06_deeplinks.js", sandbox);
  var seenWindow = proto.getWindow;
  proto.getWindow = function (id) {
    var found = seenWindow.call(this, id);
    console.log("getWindow", id, !!found, this.openWindows.length);
    return found;
  };
  var manager = new WM.WindowManager();
  manager.openDeepLink("clock-widget", {}, {});
  console.log("after first", manager.openWindows);
  manager.openDeepLink("clock", {}, {});
  assert(state.opened.length === 1, "one Clock window: " + JSON.stringify(state.opened) + " fetch=" + JSON.stringify(state.fetch));
  assert(state.opened[0].id === "clock", "the surviving window id is clock");
  assert(state.fetch.length === 1, "one update/fetch source");
  assert(state.fetch[0].indexOf("/suite/clock/clock.html?") === 0, "main Clock view is loaded");
});

test("the desktop route table routes legacy entries through the resolver", function () {
  var route = fs.readFileSync(
    path.join(ROOT, "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js"), "utf8");
  assert(route.indexOf("resolveAppId(routeName") !== -1,
    "desktop route uses the one compatibility resolver");
  assert(/['"]clock-widget['"]/.test(route), "clock-widget is a known route");
  var html = src("clock/clock.html");
  assert((html.match(/clock\.js\?/g) || []).length === 1, "one clock implementation per view");
  assert(html.indexOf("/suite/widgets/clock.html") === -1, "no old widget partial");
});

h.finish();
