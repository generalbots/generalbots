#!/usr/bin/env node
"use strict";

/*
 * #4137 — saving a workbook painted its receipt in a shared Docs window.
 *
 * Docs, Sheet and Slides are HTMX fragments inside one desktop document, so
 * every app ships `id="officeSaveStatus"`. The shared notice resolved the host
 * with `document.getElementById(...)` and therefore returned the first office
 * window in document order (Docs, opened first). A Sheet save then rendered
 * "Written in place: budget.gbsheet.xlsx" inside the Docs window.
 *
 * Offline regression, no browser/server/cargo:
 *   1. Docs and Sheet are open, each with its own save-status region and its
 *      own office-save host; the document-wide id lookup returns Docs (the bug);
 *   2. a workbook receipt appears in the Sheet window only — Docs keeps its own
 *      status text and an empty receipt;
 *   3. a Docs save still lands in the Docs window and leaves Sheet untouched;
 *   4. a delayed workbook reply, after switching windows, renders once in the
 *      Sheet window and never in Docs;
 *   5. a reply whose Sheet window was disposed renders nowhere, not in Docs and
 *      not in a newly reopened Sheet window;
 *   6. export headers and XHR replies follow the same per-app routing.
 *
 * Run: node botui/ui/suite/tests/issue_4137_office_save_receipt_scope_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var passed = 0;

var DESKTOP_HTML =
    '<div id="desktop-content">' +
      '<div class="window" id="window-docs" data-gb-window-app="docs">' +
        '<div class="window-body" id="window-body-docs" data-gb-window-app="docs">' +
          '<div class="docs-status-bar"><span><span class="save-status" id="saveStatus" ' +
            'role="status" aria-live="polite">All changes saved</span></span></div>' +
          '<div class="gb-office-save" id="officeSaveStatus" role="status" ' +
            'aria-live="polite" aria-atomic="true" hidden></div>' +
        '</div>' +
      '</div>' +
      '<div class="window" id="window-sheet" data-gb-window-app="sheet">' +
        '<div class="window-body" id="window-body-sheet" data-gb-window-app="sheet">' +
          '<div class="sheet-status"><span id="sheetSaveStatus" ' +
            'role="status" aria-live="polite"></span></div>' +
          '<div class="gb-office-save" id="officeSaveStatus" role="status" ' +
            'aria-live="polite" aria-atomic="true" hidden></div>' +
        '</div>' +
      '</div>' +
    '</div>';

function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}

function readSuite(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function boot() {
    var document = createDocument();
    document.body.innerHTML = DESKTOP_HTML;

    var sandbox = {
        document: document,
        console: { log: console.log, warn: console.warn, error: console.error, debug: function () {} },
        Object: Object,
        Array: Array,
        JSON: JSON,
        Number: Number,
        String: String,
        RegExp: RegExp,
        isFinite: isFinite,
        gbT: function (key, fallback, params) {
            var text = fallback || key;
            if (params) {
                Object.keys(params).forEach(function (name) {
                    text = String(text).split("{" + name + "}").join(String(params[name]));
                });
            }
            return text;
        }
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(readSuite("js/office-save-outcome.js"), sandbox, { filename: "office-save-outcome.js" });
    vm.runInContext(readSuite("js/office-save-notice.js"), sandbox, { filename: "office-save-notice.js" });

    var docsBody = document.getElementById("window-body-docs");
    var sheetBody = document.getElementById("window-body-sheet");
    var hosts = docsBody.querySelectorAll("[id=\"officeSaveStatus\"]");
    var hostsSheet = sheetBody.querySelectorAll("[id=\"officeSaveStatus\"]");
    return {
        document: document,
        Notice: sandbox.GBOfficeSaveNotice,
        docsBody: docsBody,
        sheetBody: sheetBody,
        docsHost: hosts[0],
        sheetHost: hostsSheet[0],
        docsStatus: document.getElementById("saveStatus"),
        sheetStatus: document.getElementById("sheetSaveStatus")
    };
}

function hostCount(document) {
    return document.querySelectorAll("[data-office-save-status]").length;
}

var app = boot();
var document = app.document;
var Notice = app.Notice;

/* Precondition: this is exactly the situation the bug needed — both apps ship
 * the same id and the first one wins a document-wide lookup. */
check(document.getElementById("officeSaveStatus") === app.docsHost,
    "precondition: the document-wide host lookup resolves the Docs window");
check(app.docsHost && app.sheetHost && app.docsHost !== app.sheetHost,
    "precondition: Docs and Sheet each own a host");
check(Notice.windowRoot("docs") === app.docsBody, "the Docs window root is addressable by app id");
check(Notice.windowRoot("sheet") === app.sheetBody, "the Sheet window root is addressable by app id");

/* 1. Workbook save while Docs is also open. */
Notice.show({
    success: true,
    id: "wb-4137",
    target: { bucket: "bot.gbai", path: "budget.gbsheet.xlsx", in_place: true },
    fidelity: "in_place"
}, { app: "sheet", dedupe: true });

check(app.sheetHost.hidden === false, "the Sheet receipt is visible");
check(app.sheetHost.textContent.indexOf("Written in place: budget.gbsheet.xlsx") >= 0,
    "the Sheet receipt names the workbook");
check(app.sheetHost.getAttribute("data-gb-office-app") === "sheet",
    "the Sheet receipt carries the app identity");
check(app.sheetHost.getAttribute("data-office-save-status") === "1",
    "the Sheet host is marked as a notice host");

check(app.docsHost.hidden === true, "the Docs receipt stays hidden");
check(app.docsHost.textContent === "", "the Docs receipt stays empty");
check(app.docsStatus.textContent === "All changes saved",
    "the Docs status keeps its own independent text");
check(app.sheetStatus.textContent === "", "the Sheet save did not write the Docs status bar");
check(document.getElementById("officeSaveStatus") === app.docsHost,
    "the receipt did not move the document-wide host");

/* 2. A Docs save still reports in the Docs window. */
Notice.show({
    success: true,
    id: "doc-4137",
    target: { bucket: "bot.gbai", path: "notes.docx", in_place: true },
    fidelity: "in_place"
}, { app: "docs", dedupe: true });

check(app.docsHost.hidden === false, "the Docs receipt is visible after a Docs save");
check(app.docsHost.textContent.indexOf("Written in place: notes.docx") >= 0,
    "the Docs receipt names the document");
check(app.docsHost.getAttribute("data-gb-office-app") === "docs",
    "the Docs receipt carries the app identity");
check(app.sheetHost.textContent.indexOf("budget.gbsheet.xlsx") >= 0,
    "the Sheet receipt is preserved while Docs reports its own save");

/* 3. Delayed workbook reply after switching focus to the Docs window. */
var originSheetRoot = Notice.windowRoot("sheet");
document.getElementById("window-docs").classList.add("active");
document.getElementById("window-sheet").classList.remove("active");
Notice.show({
    success: true,
    target: { bucket: "bot.gbai", path: "delayed.gbsheet.xlsx", in_place: true },
    fidelity: "in_place"
}, { app: "sheet", dedupe: true, root: originSheetRoot });

check(app.sheetHost.textContent.indexOf("delayed.gbsheet.xlsx") >= 0,
    "the delayed reply lands in the originating Sheet window");
check(app.docsHost.textContent.indexOf("delayed.gbsheet.xlsx") === -1,
    "the delayed reply never reaches the focused Docs window");
check(app.docsHost.textContent.indexOf("notes.docx") >= 0,
    "the focused Docs window keeps its own receipt");

/* 4. A reply whose origin window was disposed renders nowhere. */
document.getElementById("desktop-content").removeChild(document.getElementById("window-sheet"));
var stale = Notice.show({
    success: true,
    target: { bucket: "bot.gbai", path: "stale.gbsheet.xlsx", in_place: true },
    fidelity: "in_place"
}, { app: "sheet", root: originSheetRoot });
check(stale === null, "a reply for a disposed window renders nothing");
check(Notice.show({ success: true, message: "Stale workbook" }, { app: "sheet" }) === null,
    "a reply without an origin root is dropped once the Sheet window is gone");
check(app.docsHost.textContent.indexOf("stale.gbsheet.xlsx") === -1,
    "the disposed window's reply never reaches Docs");

/* A reopened Sheet window (desktop sheet windows can carry a suffixed id) must
 * not inherit the previous window's reply. */
var reopened = document.createElement("div");
reopened.id = "window-body-sheet-2";
reopened.setAttribute("data-gb-window-app", "sheet");
reopened.innerHTML = '<div class="gb-office-save" id="officeSaveStatus" ' +
    'role="status" aria-live="polite" aria-atomic="true" hidden></div>';
document.getElementById("desktop-content").appendChild(reopened);
Notice.show({
    success: true,
    target: { bucket: "bot.gbai", path: "stale.gbsheet.xlsx", in_place: true },
    fidelity: "in_place"
}, { app: "sheet", root: originSheetRoot });
var reopenedHost = reopened.querySelector("[id=\"officeSaveStatus\"]");
check(reopenedHost.hidden === true && reopenedHost.textContent === "",
    "a stale reply does not paint a reopened Sheet window");
check(app.docsHost.textContent.indexOf("stale.gbsheet.xlsx") === -1,
    "a stale reply does not paint Docs");

/* 5. Export headers and XHR replies follow the same routing. */
var sheetRoot = Notice.windowRoot("sheet");
check(sheetRoot === reopened, "the reopened Sheet window is the current root");
Notice.fromHeaders({
    "x-gb-xlsx-fidelity": "preserved",
    "x-gb-cells-preserved": "12"
}, { app: "sheet", filename: "budget.xlsx", root: sheetRoot });
check(reopenedHost.textContent.indexOf("File: budget.xlsx") >= 0,
    "an export receipt lands in the Sheet window");
check(app.docsHost.textContent.indexOf("budget.xlsx") === -1,
    "an export receipt never reaches Docs");

Notice.fromXhr({
    status: 200,
    responseText: JSON.stringify({
        success: true,
        target: { bucket: "bot.gbai", path: "xhr.gbsheet.xlsx", in_place: true },
        fidelity: "in_place"
    })
}, { app: "sheet", root: sheetRoot });
check(reopenedHost.textContent.indexOf("xhr.gbsheet.xlsx") >= 0,
    "an XHR receipt lands in the Sheet window");
check(app.docsHost.textContent.indexOf("xhr.gbsheet.xlsx") === -1,
    "an XHR receipt never reaches Docs");

/* 6. Every routed host is marked; the shipped app shells keep the shared id. */
check(hostCount(document) === 2, "every rendered host carries the notice marker");
var docsHtml = readSuite("docs/docs.html");
var sheetHtml = readSuite("sheet/sheet.html");
var slidesHtml = readSuite("slides/slides.html");
check(/id="officeSaveStatus"[^>]*role="status"[^>]*aria-live="polite"/.test(docsHtml),
    "docs.html keeps the shared status host");
check(/id="officeSaveStatus"[^>]*role="status"[^>]*aria-live="polite"/.test(sheetHtml),
    "sheet.html keeps the shared status host");
check(/id="officeSaveStatus"[^>]*role="status"[^>]*aria-live="polite"/.test(slidesHtml),
    "slides.html keeps the shared status host");

process.stdout.write("issue_4137_office_save_receipt_scope_offline: " + passed + " checks passed\n");
