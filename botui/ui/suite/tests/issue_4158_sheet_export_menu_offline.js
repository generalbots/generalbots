#!/usr/bin/env node
"use strict";

/*
 * #4158 — Mobile Sheets showed two export controls ("Exportar" on the toolbar
 * and a second, English "Export" copy from the shared overflow) and neither
 * opened a visible format picker: the old menu was `position:absolute` on
 * document.body with z-index 60, so it painted behind the floating desktop
 * window (z-index 100+) and used viewport coordinates on a scrolled page.
 *
 * This runs the shipped export module (plus the shipped toolbar-command
 * landmark filter) in the tiny DOM harness:
 *   1. exactly one localized export command is registered, even when the
 *      wiring timer runs again;
 *   2. the command is a declared primary landmark, so the shared overflow does
 *      not copy it into "More" under its raw English label;
 *   3. clicking it opens a fixed, role="menu" picker with all seven formats,
 *      44px rows and a layer above the owning window;
 *   4. the picker clamps/flips inside 390 and 650 CSS px viewports;
 *   5. Escape (menu close) restores focus and aria-expanded;
 *   6. choosing XLSX posts the workbook id + format and downloads the name;
 *   7. a failed export keeps a visible Retry that re-issues the same format;
 *   8. every one of the ten locale catalogs defines the new picker label.
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4158_sheet_export_menu_offline.js
 */

var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;
var flush = h.flush;
var src = h.src;

var FORMAT_LABELS = ["CSV", "XLSX", "Markdown", "ODS", "PDF", "HTML", "JSON"];
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

var WORKBOOK = {
  id: "wb-4158-id",
  name: "GB-QA-Eric-mobile-XLSX",
  worksheets: [{ name: "Sheet1", data: { A1: { v: "7231" } } }],
};

function deferred() {
  var resolve;
  var promise = new Promise(function (done) { resolve = done; });
  return { promise: promise, resolve: resolve };
}

function okResponse(marker) {
  return {
    ok: true,
    status: 200,
    headers: {
      get: function (name) {
        if (String(name).toLowerCase() === "x-gb-xlsx-fidelity") return "preserved";
        return null;
      },
    },
    blob: function () { return Promise.resolve({ size: 12, marker: marker }); },
  };
}

function failureResponse() {
  return {
    ok: false,
    status: 500,
    headers: { get: function () { return "application/json"; } },
    json: function () { return Promise.resolve({ error: "the export could not be produced" }); },
  };
}

function settle() {
  return new Promise(function (resolve) { setTimeout(resolve, 0); });
}

function insertBefore(child, reference) {
  var index = reference ? this.children.indexOf(reference) : this.children.length;
  if (index < 0) index = this.children.length;
  child.parentNode = this;
  this.children.splice(index, 0, child);
  if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child;
  return child;
}

function boot(options) {
  options = options || {};
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  ctx.innerWidth = options.width || 390;
  ctx.innerHeight = options.height || 844;
  var exportWord = options.exportWord || "Exportar";
  ctx.gbT = function (key, fallback) {
    if (key === "table-export") return exportWord;
    return fallback == null ? key : String(fallback);
  };
  load("sheet/js/constants/01_constants.js", sandbox);

  var host = doc.createElement("div");
  host.id = "sheet-app";
  doc.body.appendChild(host);

  var right = doc.createElement("div");
  right.className = "toolbar-right";
  host.appendChild(right);
  host._map[".toolbar-right"] = right;
  right.insertBefore = insertBefore;
  var share = doc.createElement("button");
  share.id = "shareBtn";
  right.appendChild(share);

  var body = doc.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  body.isConnected = true;
  doc.body.appendChild(body);
  doc.activeElement = body;

  var name = doc.createElement("input");
  name.id = "sheetName";
  name.value = WORKBOOK.name;
  body.appendChild(name);
  body._map["#sheetName"] = name;

  var inst = {
    windowId: "sheet-1",
    body: body,
    sheetId: WORKBOOK.id,
    loadedSheet: WORKBOOK,
    worksheetIndex: 0,
    grid: null,
  };
  ctx.__SHEET_INSTANCES__["sheet-1"] = inst;
  ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";
  var D = ctx.SheetDefaults;
  D.bindSheet(inst, WORKBOOK.id, WORKBOOK);

  var requests = [];
  var notices = [];
  var shown = [];
  var markers = [];
  ctx.URL = {
    createObjectURL: function (blob) {
      markers.push(blob && blob.marker);
      return "blob:" + (blob && blob.marker);
    },
    revokeObjectURL: function () {},
  };
  ctx.fetch = function (url, requestOptions) {
    var wait = deferred();
    var payload = {};
    try { payload = JSON.parse(requestOptions && requestOptions.body ? requestOptions.body : "{}"); }
    catch (error) { payload = {}; }
    requests.push({
      url: String(url),
      id: payload.id,
      format: payload.format,
      wait: wait,
      settled: false,
    });
    return wait.promise;
  };
  ctx.GBOfficeSaveNotice = {
    fromHeaders: function (headers, notice) { notices.push(notice || {}); },
    show: function (input, notice) { shown.push({ input: input, options: notice || {} }); },
  };

  load("sheet/js/modules-sheet-advanced/12_export.js", sandbox);
  flush(sandbox, 3);

  var btn = doc.getElementById("exportSheetBtn");
  if (btn) {
    var rect = options.rect || { left: 300, right: 344, top: 8, bottom: 52, width: 44, height: 44 };
    btn.getBoundingClientRect = function () { return rect; };
    if (options.windowEl) btn.closest = function () { return options.windowEl; };
  }

  function menuNode() {
    var found = doc.body.children.filter(function (child) {
      return (" " + String(child.className) + " ").indexOf(" ss-export-menu ") >= 0;
    });
    return found.length ? found[0] : null;
  }

  function menuItems() {
    var node = menuNode();
    if (!node) return [];
    return node.children.filter(function (child) {
      return child.getAttribute && child.getAttribute("role") === "menuitem";
    });
  }

  function item(format) {
    var matches = menuItems().filter(function (child) {
      return child.getAttribute("data-export-format") === format;
    });
    return matches.length ? matches[0] : null;
  }

  var api = {
    ctx: ctx,
    sandbox: sandbox,
    doc: doc,
    host: host,
    right: right,
    btn: btn,
    requests: requests,
    notices: notices,
    shown: shown,
    markers: markers,
    flush: function () { flush(sandbox, 2); },
    menuNode: menuNode,
    menuItems: menuItems,
    item: item,
    open: function () { if (btn) btn.click(); },
    resolveLast: function (response) {
      var pending = null;
      requests.forEach(function (request) {
        if (!request.settled) pending = request;
      });
      assert(pending, "no pending export request");
      pending.settled = true;
      pending.wait.resolve(response);
    },
    downloads: function () {
      return doc.body.children.filter(function (child) {
        return String(child.tagName) === "A";
      }).map(function (anchor) { return String(anchor.download || ""); });
    },
    toast: function () { return doc.getElementById("ss-export-toast"); },
  };
  return api;
}

test("exactly one localized export command is registered, even on a re-wire", function () {
  var app = boot();
  assert(app.btn, "the export button exists");
  assert(app.right.children.filter(function (child) {
    return child.id === "exportSheetBtn";
  }).length === 1, "one export button in the toolbar");
  assert(app.btn.title === "Exportar", "title is localized; got " + app.btn.title);
  assert(app.btn.getAttribute("aria-label") === "Exportar", "aria-label is localized");
  assert(app.btn.getAttribute("data-i18n-title") === "table-export", "the locale can relabel it later");

  app.flush();
  assert(app.right.children.filter(function (child) {
    return child.id === "exportSheetBtn";
  }).length === 1, "a second wiring pass adds no second button");
  assert(app.btn.parentNode === app.right, "the first button stays in place");
  var english = app.right.children.filter(function (child) {
    return child !== app.btn && (child.getAttribute("title") === "Export" ||
      child.getAttribute("aria-label") === "Export");
  });
  assert(english.length === 0, "no second English-labelled export control; got " + english.length);
});

test("the export command is a primary landmark outside the shared overflow", function () {
  var app = boot();
  assert(app.btn.getAttribute("data-gb-primary") === "true",
    "the overflow must not copy a declared primary action into More");
  load("js/toolbar-command.js", app.sandbox);
  var commands = app.ctx.GBToolbarCommands;
  assert(commands && typeof commands.insideSearch === "function", "the shared command module loaded");
  assert(commands.insideSearch(app.btn) === true,
    "the shared landmark filter excludes the single export entry from the overflow");
  var html = src("sheet/sheet.html");
  var includes = html.match(/modules-sheet-advanced\/12_export\.js/g) || [];
  assert(includes.length === 1, "the toolbar loads the export module once; got " + includes.length);
});

test("the picker opens as a fixed menu with all seven formats and 44px rows", function () {
  var app = boot({ windowEl: { style: { zIndex: "4200" } } });
  app.open();
  var menu = app.menuNode();
  assert(menu, "the format picker is mounted");
  assert(menu.getAttribute("role") === "menu", "the picker is a menu");
  assert(menu.getAttribute("aria-label") === "Export format", "the picker is labelled; got " + menu.getAttribute("aria-label"));
  assert(menu.style.position === "fixed", "the picker is fixed-position, not absolute on body");
  assert(menu.style.zIndex === "4201", "the picker sits above its window (4200); got " + menu.style.zIndex);
  assert(app.btn.getAttribute("aria-expanded") === "true", "the trigger reports the open picker");
  assert(app.btn.getAttribute("aria-haspopup") === "menu", "the trigger announces a menu");

  app.open();
  assert(app.doc.body.children.filter(function (child) {
    return (" " + String(child.className) + " ").indexOf(" ss-export-menu ") >= 0;
  }).length === 1, "activating the control again never stacks a second picker");

  var items = app.menuItems();
  var labels = items.map(function (child) { return String(child.textContent); });
  assert(items.length === 7, "seven format choices; got " + items.length);
  assert(JSON.stringify(labels) === JSON.stringify(FORMAT_LABELS),
    "every format is listed in order; got " + JSON.stringify(labels));
  items.forEach(function (child) {
    assert(child.getAttribute("role") === "menuitem", "each format is a menuitem");
    assert(String(child.style.cssText).indexOf("min-height:44px") >= 0,
      "touch rows keep a 44px target");
  });
  assert(items[1].getAttribute("data-export-format") === "xlsx", "XLSX is selectable");
});

test("the picker stays inside a 390 CSS px viewport and flips above the trigger", function () {
  var app = boot({
    width: 390,
    height: 844,
    rect: { left: 300, right: 344, top: 730, bottom: 838, width: 44, height: 44 },
  });
  app.open();
  var menu = app.menuNode();
  var left = parseInt(menu.style.left, 10);
  var top = parseInt(menu.style.top, 10);
  assert(left >= 8 && left + 200 <= 382, "horizontally clamped at 390px; got left " + left);
  assert(top >= 8 && top + 310 <= 836, "vertically clamped at 390x844; got top " + top);
  assert(top < 730, "no room below: the picker flips above the trigger; got top " + top);
});

test("the picker stays inside a 650 CSS px viewport", function () {
  var app = boot({
    width: 650,
    height: 844,
    rect: { left: 600, right: 644, top: 12, bottom: 60, width: 44, height: 44 },
  });
  app.open();
  var menu = app.menuNode();
  var left = parseInt(menu.style.left, 10);
  var top = parseInt(menu.style.top, 10);
  assert(left >= 8 && left + 200 <= 642, "horizontally clamped at 650px; got left " + left);
  assert(top >= 8 && top + 310 <= 836, "vertically inside 650x844; got top " + top);
  assert(top > 60, "room below: the picker opens under the trigger; got top " + top);
});

test("closing the picker clears aria-expanded and returns focus to the trigger", function () {
  var app = boot();
  app.open();
  assert(app.menuNode(), "the picker is open");
  app.ctx.SheetExportMenu.close(true);
  assert(app.menuNode() === null, "the picker is removed");
  assert(app.btn.getAttribute("aria-expanded") === "false", "the trigger reports the closed picker");
  assert(app.doc.activeElement === app.btn, "focus returns to the export control");
});

test("choosing XLSX posts the workbook id and downloads the named workbook", function () {
  var app = boot();
  app.open();
  app.item("xlsx").click();
  assert(app.menuNode() === null, "choosing a format closes the picker");
  assert(app.doc.activeElement === app.btn, "focus returns to the export control after choosing");
  assert(app.requests.length === 1, "one export request; got " + app.requests.length);
  assert(app.requests[0].url === "/api/sheet/export", "it uses the sheet export endpoint");
  assert(app.requests[0].id === WORKBOOK.id, "the request is bound to the workbook");
  assert(app.requests[0].format === "xlsx", "the chosen format is sent; got " + app.requests[0].format);
  app.resolveLast(okResponse("marker-xlsx"));
  return settle().then(function () {
    assert(app.downloads().length === 1, "one download; got " + JSON.stringify(app.downloads()));
    assert(app.downloads()[0] === "GB-QA-Eric-mobile-XLSX.xlsx",
      "the download keeps the workbook name; got " + app.downloads()[0]);
    assert(app.markers[0] === "marker-xlsx", "the saved bytes are the exported package");
    assert(app.notices.length === 1 && app.notices[0].filename === "GB-QA-Eric-mobile-XLSX.xlsx",
      "the fidelity notice names the exported file");
  });
});

test("a failed export keeps a visible retry that re-issues the same format", function () {
  var app = boot();
  app.open();
  app.item("pdf").click();
  assert(app.requests.length === 1 && app.requests[0].format === "pdf", "PDF starts the export");
  app.resolveLast(failureResponse());
  return settle().then(function () {
    var toast = app.toast();
    assert(toast, "a visible status notice exists");
    assert(String(toast.textContent).indexOf("could not be produced") >= 0,
      "the failure text is visible; got " + toast.textContent);
    assert(toast.style.display === "flex", "the failure notice stays visible");
    var retry = toast.children.filter(function (child) {
      return (" " + String(child.className) + " ").indexOf(" ss-export-retry ") >= 0;
    });
    assert(retry.length === 1, "the failure notice offers one retry");

    retry[0].click();
    assert(app.requests.length === 2, "retry issues a second request; got " + app.requests.length);
    assert(app.requests[1].format === "pdf", "retry keeps the same format; got " + app.requests[1].format);
    assert(app.requests[1].id === WORKBOOK.id, "retry keeps the workbook binding");
    app.resolveLast(okResponse("marker-pdf"));
    return settle().then(function () {
      assert(app.downloads()[0] === "GB-QA-Eric-mobile-XLSX.pdf",
        "the retried export downloads the PDF; got " + app.downloads()[0]);
      assert(app.markers[0] === "marker-pdf", "the retried export saved its own bytes");
    });
  });
});

test("all ten locale catalogs define the picker label and the export command", function () {
  var root = path.resolve(__dirname, "../../../../botlib/locales");
  LOCALES.forEach(function (locale) {
    var shell = fs.readFileSync(path.join(root, locale, "ui-shell.ftl"), "utf8");
    assert(/^table-export\s*=\s*\S+/m.test(shell), locale + " keeps table-export");
    var commands = fs.readFileSync(path.join(root, locale, "office-commands.ftl"), "utf8");
    var match = commands.match(/^command-export-format\s*=\s*(.+)$/m);
    assert(match && match[1].trim(), locale + " defines command-export-format");
    assert(match[1].trim() !== "command-export-format", locale + " translates command-export-format");
  });
});

h.finish();
