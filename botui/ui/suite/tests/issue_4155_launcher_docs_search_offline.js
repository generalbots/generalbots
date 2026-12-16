#!/usr/bin/env node
"use strict";

/*
 * #4155 — the Portuguese launcher listed two identical "Documentos" tiles and
 * did not find the Docs app when the user typed its canonical English name.
 *
 * Root cause: the start-menu filter indexed only the rendered label, so the
 * translated label ("Documentos") hid the canonical registry name ("Docs"),
 * and Docs + Paper shared that one translated label.
 *
 * This loads the shipped registry, translator and start-menu modules in a Node
 * vm with the real `botlib/locales/**` catalogs and pins the contract:
 *   1. every catalog names the two editors uniquely (pt-BR fixed) and carries
 *      the launcher alias keys;
 *   2. a tile's search index is [localized label, canonical name, id, aliases];
 *   3. "Docs" and "Documentos" both find the Docs tile, and only that tile;
 *   4. "Paper"/"Papel" find the text-editor tile;
 *   5. the canonical names resolve in all 10 catalogs, not only pt-BR;
 *   6. the accessible names are unique and the tiles keep the keyboard
 *      contract (role="button", tabindex="0").
 *
 * Offline only: no server, browser, network or cargo.
 * Run: node botui/ui/suite/tests/issue_4155_launcher_docs_search_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var LOCALES = path.resolve(SUITE, "../../../botlib/locales");
var CATALOGS = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readCatalog(locale) {
  var entries = {};
  ["apps.ftl", "ui-shell.ftl"].forEach(function (name) {
    var file = path.join(LOCALES, locale, name);
    var text = fs.readFileSync(file, "utf8");
    Array.from(text.matchAll(/^([\w-]+) = (.+)$/gm)).forEach(function (match) {
      entries[match[1]] = match[2].trim();
    });
  });
  return entries;
}

var catalogs = {};
CATALOGS.forEach(function (locale) { catalogs[locale] = readCatalog(locale); });

function trFor(locale) {
  var catalog = catalogs[locale] || {};
  return function (key, fallback) {
    return Object.prototype.hasOwnProperty.call(catalog, key) ? catalog[key] : fallback;
  };
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function neverSettles() {
  return { then: function () { return this; }, catch: function () { return this; } };
}

function boot(locale) {
  var document = createDocument();
  var listeners = Object.create(null);
  var window = {
    document: document,
    console: console,
    navigator: { language: locale },
    location: { search: "", href: "", pathname: "/" },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    productConfig: null,
    gbT: trFor(locale),
    fetch: function (url) {
      // /api/product and /api/apps/catalog must not rebuild the registry in
      // this offline test; the embedded registry is the fixture.
      if (String(url).indexOf("/api/") === 0) return neverSettles();
      return Promise.resolve({ ok: false, json: function () { return Promise.resolve({}); } });
    },
    CustomEvent: function CustomEvent(type, init) {
      return { type: type, detail: init && init.detail };
    },
    addEventListener: function (type, handler) {
      (listeners[type] || (listeners[type] = [])).push(handler);
    },
    removeEventListener: function (type, handler) {
      listeners[type] = (listeners[type] || []).filter(function (item) { return item !== handler; });
    },
    dispatchEvent: function (event) {
      (listeners[event.type] || []).slice().forEach(function (handler) { handler(event); });
      return true;
    },
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
  };
  window.window = window;
  vm.createContext(window);
  function load(rel) {
    vm.runInContext(readSuite(rel), window, { filename: rel });
  }
  load("js/window-manager/01_registry.js");
  load("js/app-i18n.js");
  load("js/window-manager/02_class_core.js");
  load("js/window-manager/05_start_menu.js");
  var WM = window.__GBWindowManager;
  var manager = new WM.WindowManager();
  manager.getRecentApps = function () { return []; };
  return { window: window, document: document, WM: WM, manager: manager };
}

// Build the real menu markup into the tiny DOM, so `_filterStartMenu` runs
// against the shipped tile attribute, category and label structure.
function renderMenu(app) {
  var host = app.document.createElement("div");
  host.innerHTML = app.manager._buildStartMenuHTML();
  app.document.body.appendChild(host);
  var input = app.document.getElementById("startMenuSearchInput");
  check(!!input, "the start menu renders its search input");
  return input;
}

function tileFor(app, id) {
  return app.document.querySelector('.start-menu-app[data-app-id="' + id + '"]');
}

function visibleIds(app) {
  var ids = [];
  app.document.querySelectorAll(".start-menu-app").forEach(function (tile) {
    if (tile.style.display !== "none") ids.push(tile.getAttribute("data-app-id"));
  });
  return ids;
}

function search(app, input, query) {
  input.value = query;
  app.manager._filterStartMenu();
  return visibleIds(app);
}

function has(ids, id) { return ids.indexOf(id) !== -1; }

// ---------------------------------------------------------------------------
// 1. Catalogs
// ---------------------------------------------------------------------------
CATALOGS.forEach(function (locale) {
  var catalog = catalogs[locale];
  ["app-docs-name", "app-paper-name", "app-docs-aliases", "app-paper-aliases"].forEach(function (key) {
    check(!!catalog[key], locale + " defines " + key);
  });
  check(/docs/i.test(catalog["app-docs-aliases"]),
    locale + " indexes the canonical Docs name, got " + catalog["app-docs-aliases"]);
  check(/paper/i.test(catalog["app-paper-aliases"]),
    locale + " indexes the canonical Paper name, got " + catalog["app-paper-aliases"]);
});

check(catalogs["pt-BR"]["app-docs-name"] === "Documentos",
  "pt-BR keeps the documents label on Docs, got " + catalogs["pt-BR"]["app-docs-name"]);
check(catalogs["pt-BR"]["app-paper-name"] !== catalogs["pt-BR"]["app-docs-name"],
  "pt-BR gives Paper its own name, got " + catalogs["pt-BR"]["app-paper-name"]);
check(catalogs["pt-BR"]["app-paper-name"].length > 0,
  "pt-BR Paper name is not empty");

// ---------------------------------------------------------------------------
// 2. Search vocabulary: label, canonical name, id and aliases
// ---------------------------------------------------------------------------
var pt = boot("pt-BR");
var ptInput = renderMenu(pt);
var docsApp = pt.WM.APPS_REGISTRY.filter(function (app) { return app.id === "docs"; })[0];
var paperApp = pt.WM.APPS_REGISTRY.filter(function (app) { return app.id === "paper"; })[0];
check(!!docsApp && !!paperApp, "the registry still carries docs and paper");
check(typeof pt.WM.launcherSearchTerms === "function",
  "the launcher exposes its search vocabulary");

var termsOf = typeof pt.WM.launcherSearchTerms === "function"
  ? pt.WM.launcherSearchTerms
  : function () { return []; };
var foldOf = typeof pt.WM.foldLauncherSearch === "function"
  ? pt.WM.foldLauncherSearch
  : function () { return ""; };
var docsTerms = termsOf(docsApp);
var paperTerms = termsOf(paperApp);
check(docsTerms.indexOf("Docs") !== -1, "Docs index contains its canonical name: " + docsTerms);
check(paperTerms.indexOf("Paper") !== -1, "Paper index contains its canonical name: " + paperTerms);
check(docsTerms.indexOf("Documentos") !== -1, "Docs index contains the localized label: " + docsTerms);
check(paperTerms.indexOf("Editor de Texto") !== -1,
  "Paper index contains its own localized label: " + paperTerms);
check(foldOf("Documentos") === "documentos",
  "search folding strips accents without changing letters");

// ---------------------------------------------------------------------------
// 3. Search behaviour in pt-BR
// ---------------------------------------------------------------------------
var docsTile = tileFor(pt, "docs");
var paperTile = tileFor(pt, "paper");
check(!!docsTile && !!paperTile, "both Office tiles render");
var docsIndex = docsTile.getAttribute("data-search-terms") || "";
check(docsIndex.indexOf("docs") !== -1,
  "the Docs tile carries its search index, got " + docsIndex);

var docsHit = search(pt, ptInput, "Docs");
check(has(docsHit, "docs"), "typing Docs finds the Docs tile, got " + docsHit);
check(!has(docsHit, "paper"), "typing Docs does not return the text editor, got " + docsHit);

var documentsHit = search(pt, ptInput, "Documentos");
check(has(documentsHit, "docs"), "typing Documentos finds the Docs tile, got " + documentsHit);
check(!has(documentsHit, "paper"), "typing Documentos does not return a second identical tile, got " + documentsHit);

var docHit = search(pt, ptInput, "doc");
check(has(docHit, "docs"), "typing Doc finds the Docs tile, got " + docHit);

var paperHit = search(pt, ptInput, "Paper");
check(has(paperHit, "paper"), "typing Paper finds the text editor, got " + paperHit);
check(!has(paperHit, "docs"), "typing Paper does not return Docs, got " + paperHit);

var papelHit = search(pt, ptInput, "Papel");
check(has(papelHit, "paper"), "typing Papel finds the text editor, got " + papelHit);

var notesHit = search(pt, ptInput, "Notas");
check(has(notesHit, "paper"), "typing a localized alias finds the text editor, got " + notesHit);

var accentedHit = search(pt, ptInput, "reunioes");
check(has(accentedHit, "meet"), "an unaccented search finds an accented label, got " + accentedHit);

var sheetHit = search(pt, ptInput, "Planilha");
check(has(sheetHit, "sheet"), "the reported Planilha search still finds Sheets, got " + sheetHit);
var mailHit = search(pt, ptInput, "E-mail");
check(has(mailHit, "mail"), "the reported E-mail search still finds Mail, got " + mailHit);

var emptyHit = search(pt, ptInput, "");
check(emptyHit.length > 10, "an empty query restores the whole launcher, got " + emptyHit.length);

// ---------------------------------------------------------------------------
// 4. Canonical names work in every catalog, not only pt-BR
// ---------------------------------------------------------------------------
CATALOGS.forEach(function (locale) {
  var app = boot(locale);
  var input = renderMenu(app);
  var canonicalDocs = search(app, input, "Docs");
  check(has(canonicalDocs, "docs"), locale + ": Docs finds the Docs tile, got " + canonicalDocs);
  var canonicalPaper = search(app, input, "Paper");
  check(has(canonicalPaper, "paper"), locale + ": Paper finds the text editor, got " + canonicalPaper);
  var localizedDocs = search(app, input, catalogs[locale]["app-docs-name"]);
  check(has(localizedDocs, "docs"),
    locale + ": the localized Docs label finds its tile, got " + localizedDocs);
  var localizedPaper = search(app, input, catalogs[locale]["app-paper-name"]);
  check(has(localizedPaper, "paper"),
    locale + ": the localized Paper label finds its tile, got " + localizedPaper);
});

// ---------------------------------------------------------------------------
// 5. Accessible label + keyboard contract
// ---------------------------------------------------------------------------
check(docsTile.getAttribute("aria-label") === "Documentos",
  "the Docs tile exposes its label as the accessible name, got " + docsTile.getAttribute("aria-label"));
check(paperTile.getAttribute("aria-label") === "Editor de Texto",
  "the Paper tile exposes a distinct accessible name, got " + paperTile.getAttribute("aria-label"));
check(docsTile.getAttribute("aria-label") !== paperTile.getAttribute("aria-label"),
  "the two Office tiles have unique accessible names");
["docs", "paper"].forEach(function (id) {
  var tile = tileFor(pt, id);
  check(tile.getAttribute("role") === "button", id + " tile is a button for assistive tech");
  check(tile.getAttribute("tabindex") === "0", id + " tile stays in the keyboard order");
});

// Enter/Space on a focused tile run the same launch as a click.
var kb = boot("pt-BR");
kb.manager.openStartMenu();
var kbTile = kb.document.querySelector('.start-menu-app[data-app-id="docs"]');
check(!!kbTile, "the open launcher renders the Docs tile");
var activations = 0;
kbTile.addEventListener("click", function () { activations += 1; });
["Enter", " "].forEach(function (key) {
  kbTile.dispatchEvent({
    type: "keydown",
    key: key,
    preventDefault: function () { this.defaultPrevented = true; },
    stopPropagation: function () {},
  });
});
check(activations === 2, "Enter and Space activate the focused tile, got " + activations);

console.log("[PASS] " + passed + " assertions in issue_4155_launcher_docs_search_offline.js");
