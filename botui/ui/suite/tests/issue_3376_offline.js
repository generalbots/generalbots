"use strict";
/*
 * #3376 — Message Templates live inside Campaigns, and old /templates links
 * redirect to the Templates tab with the template id intact.
 * Run: node botui/ui/suite/tests/issue_3376_offline.js
 *
 * Offline only: source checks plus the shared tiny DOM harness. No server,
 * browser, network or cargo is used.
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
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function readRepo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

test("the standalone Templates launcher is retired into Campaigns", function () {
  var sandbox = makeSandbox(makeDocument());
  sandbox.context.location = { search: "", href: "" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.sessionStorage = {
    getItem: function () { return null; },
    setItem: function () {},
    removeItem: function () {},
  };
  sandbox.context.fetch = function () { return Promise.resolve({ ok: false }); };
  load("js/window-manager/01_registry.js", sandbox);
  var WM = sandbox.context.__GBWindowManager;
  assert(WM, "window-manager registry loaded");
  assert(!(WM.APPS_REGISTRY || []).some(function (app) { return app.id === "templates"; }),
    "templates is not a launcher app");
  assert(WM.APP_ALIASES.templates === "campaigns", "templates aliases to campaigns");
  assert(WM.APP_ALIASES["templates-app"] === "campaigns", "templates-app aliases to campaigns");
  assert(WM.APP_ALIAS_PARAMS.templates.tab === "templates", "alias opens the Templates tab");
  assert(WM.APP_ALIAS_PARAMS["templates-app"].tab === "templates", "second spelling opens it too");
});

test("campaigns exposes a Templates tab and mounts the shared editor there", function () {
  var html = src("campaigns/campaigns.html");
  assert(/data-view="templates"/.test(html), "Templates tab button");
  assert(/id="templates-view"/.test(html), "Templates view container");
  assert(/id="campaigns-templates-host"/.test(html), "shared editor host");
  assert(html.indexOf("/suite/templates/templates-core.js") >= 0, "shared core loaded");
  assert(html.indexOf("/suite/templates/templates-editor.js") >= 0, "shared editor loaded");
  assert(html.indexOf("/suite/campaigns/campaigns-tabs.js") >= 0, "tab controller loaded");
  assert(/data-i18n="campaigns-templates"/.test(html), "tab label localised");
});

test("the legacy /templates fragment forwards to the Campaigns tab", function () {
  var js = src("templates/templates.js");
  assert(js.indexOf('params.get("template")') >= 0, "reads the template id");
  assert(js.indexOf('params.get("template_id")') >= 0, "accepts the legacy key");
  assert(js.indexOf('"/campaigns" + query') >= 0, "forwards to /campaigns");
  assert(js.indexOf('"?tab=templates"') >= 0, "targets the Templates tab");
  assert(js.indexOf('&template=" + encodeURIComponent(templateId)') >= 0, "keeps the template id");
  assert(js.indexOf('&mode=" + mode') >= 0, "keeps preview mode");
  var html = src("templates/templates.html");
  assert(/href="\/campaigns\?tab=templates"/.test(html), "fallback link keeps working");
});

test("the server redirects /templates before the desktop shell boots", function () {
  var mod = readRepo("botui/src/ui_server/mod.rs");
  assert(mod.indexOf('route("/templates", get(legacy_templates_redirect))') >= 0, "GET /templates");
  assert(mod.indexOf('route("/templates-app", get(legacy_templates_redirect))') >= 0, "GET /templates-app");
  var suite = readRepo("botui/src/ui_server/suite.rs");
  assert(suite.indexOf("pub fn templates_redirect_target") >= 0, "target builder exported");
  assert(suite.indexOf('"/campaigns?tab=templates"') >= 0, "canonical target");
  assert(suite.indexOf('"template" | "template_id" | "id"') >= 0, "legacy keys canonicalised");
  assert(suite.indexOf('Redirect::temporary(&templates_redirect_target') >= 0, "temporary redirect");
});

test("templates-* and campaigns-* labels exist in every locale", function () {
  var keys = [
    "campaign-new",
    "campaigns-all",
    "campaigns-lists",
    "campaigns-templates",
    "campaigns-title",
    "templates-title",
    "templates-moved-to-campaigns",
    "templates-open-in-campaigns",
  ];
  LOCALES.forEach(function (locale) {
    var text = readRepo("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
    keys.forEach(function (key) {
      assert(new RegExp("^" + key + " =", "m").test(text), locale + " defines " + key);
    });
  });
});

/*
 * Campaigns tab state: a `/campaigns?tab=templates&template=tpl-1` load must
 * activate the Templates tab, mount the shared module and open that record.
 */
function tabsSandbox(search) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var views = {};
  ["campaigns-view", "lists-view", "templates-view", "campaigns-templates-host"].forEach(function (id) {
    views[id] = doc.createElement("div");
    views[id].id = id;
    doc.body.appendChild(views[id]);
  });
  var tabs = ["all", "lists", "templates"].map(function (view) {
    var tab = doc.createElement("button");
    tab.className = "xrm-tab" + (view === "all" ? " active" : "");
    tab.dataset.view = view;
    return tab;
  });
  var root = doc.createElement("div");
  root.setAttribute("data-gb-app", "campaigns");
  root.querySelectorAll = function (selector) {
    return selector === ".xrm-tab[data-view]" ? tabs : [];
  };
  doc.querySelector = function (selector) {
    return selector === '[data-gb-app="campaigns"]' ? root : null;
  };
  doc.getElementById = function (id) { return views[id] || null; };

  var mounted = null;
  var opened = [];
  var dispatch = {};
  sandbox.context.GBTemplates = {
    mount: function (options) {
      mounted = options;
      return {
        ready: Promise.resolve([{ id: "tpl-1", name: "Welcome" }]),
        openTemplate: function (id, mode) { opened.push({ id: id, mode: mode }); },
      };
    },
  };
  sandbox.context.location = { search: search, pathname: "/campaigns", hash: "" };
  sandbox.context.history = {
    replaceState: function (state, title, url) { sandbox.context.__lastUrl = url; },
  };
  sandbox.context.localStorage = {
    getItem: function () { return null; },
    setItem: function (key, value) { sandbox.context.__stored = { key: key, value: value }; },
  };
  sandbox.context.addEventListener = function (type, handler) { dispatch[type] = handler; };
  sandbox.context.document.addEventListener = function (type, handler) { dispatch[type] = handler; };
  sandbox.context.URLSearchParams = URLSearchParams;
  load("campaigns/campaigns-tabs.js", sandbox);
  return {
    sandbox: sandbox,
    tabs: tabs,
    views: views,
    mounted: function () { return mounted; },
    opened: function () { return opened; },
    dispatch: dispatch,
  };
}

test("?tab=templates mounts the editor and opens the linked template", function () {
  var loaded = tabsSandbox("?tab=templates&template=tpl-1");
  var templatesTab = loaded.tabs.filter(function (tab) { return tab.dataset.view === "templates"; })[0];
  assert(templatesTab.classList.contains("active"), "Templates tab active");
  assert(templatesTab.getAttribute("aria-selected") === "true", "tab announced as selected");
  assert(loaded.views["templates-view"].classList.contains("active"), "Templates view visible");
  assert(!loaded.views["campaigns-view"].classList.contains("active"), "Monitor view hidden");
  var mount = loaded.mounted();
  assert(mount && mount.context === "campaigns", "shared module mounted for campaigns");
  assert(mount.root === loaded.views["campaigns-templates-host"], "mounted into the tab host");
  assert(loaded.sandbox.context.__lastUrl === "/campaigns?tab=templates&template=tpl-1",
    "URL keeps the template id");
  return Promise.resolve().then(function () {
    var opened = loaded.opened();
    assert(opened.length === 1, "one template opened");
    assert(opened[0].id === "tpl-1" && opened[0].mode === "edit", "linked template opened for edit");
  });
});

test("a preview deep link opens the same tab in preview mode", function () {
  var loaded = tabsSandbox("?tab=templates&template_id=tpl-9&mode=preview");
  return Promise.resolve().then(function () {
    var opened = loaded.opened();
    assert(opened.length === 1, "template opened once");
    assert(opened[0].id === "tpl-9", "template_id accepted");
    assert(opened[0].mode === "preview", "preview mode preserved");
    assert(loaded.sandbox.context.__lastUrl === "/campaigns?tab=templates&template=tpl-9&mode=preview",
      "URL carries the canonical template and mode");
  });
});

test("an open Campaigns window reacts to a gb:deep-link event", function () {
  var loaded = tabsSandbox("?tab=all");
  var event = { detail: { appId: "campaigns", params: { tab: "templates", template: "tpl-2" } } };
  loaded.dispatch["gb:deep-link"](event);
  var templatesTab = loaded.tabs.filter(function (tab) { return tab.dataset.view === "templates"; })[0];
  assert(templatesTab.classList.contains("active"), "deep link switches to Templates");
  return Promise.resolve().then(function () {
    var opened = loaded.opened();
    assert(opened.length === 1 && opened[0].id === "tpl-2", "deep link opens the record");
  });
});

h.finish();
