#!/usr/bin/env node
"use strict";

/*
 * #4133 — the Slides Files tab showed "My Sheets", "+ New" and the workbook
 * that the Sheet window had open. Both apps live in one desktop document, so
 * Sheet's document-level Ctrl+S handler resolved the Slides window, saved the
 * workbook with the deck's title and painted the workbook catalogue into the
 * first `#sidebar-files` it found. The Slides panel also kept whatever it had
 * from a previous open and the tab handler toggled every app's panels.
 *
 * Offline regression, no browser/server/cargo:
 *   1. a Sheet window and a Slides window share one document, the Sheet
 *      catalogue is loaded and the Slides panel shows deck cards;
 *   2. Ctrl+S pressed in the Slides window saves nothing and leaves the deck
 *      list untouched (the key reaches Slides, not Sheet);
 *   3. switching Files/thumbnails back and forth re-requests the deck list and
 *      never shows a Sheet row, the workbook name or stale deck content;
 *   4. even if the panel is handed Sheet markup, opening Files clears it and
 *      restores the deck catalogue;
 *   5. Ctrl+S inside the Sheet window still saves that workbook, and the
 *      Sheet tab did not toggle the Slides panels (nor the reverse).
 *
 * Run: node botui/ui/suite/tests/issue_4133_slides_files_scope_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var passed = 0;

var DECK_LIST_HTML =
    '<div class="sl-sidebar" id="presentation-list-sidebar">' +
      '<div class="sl-sidebar-header"><h3>Apresentações</h3>' +
        '<button type="button">+ Nova</button></div>' +
      '<div class="sl-sidebar-body">' +
        '<div class="sl-metadata-card" data-slides-deck-id="deck-review">' +
          '<div>Review deck</div><div>3 slide(s) • Atualizado 10/12/2026 09:00</div></div>' +
        '<div class="sl-metadata-card" data-slides-deck-id="deck-q3">' +
          '<div>Q3 results</div><div>2 slide(s) • Atualizado 09/12/2026 18:00</div></div>' +
      '</div></div>';

var WORKBOOK_NAME = "Workbook 4133";
var WORKBOOK_ID = "wb-4133";

var STALE_DECK_LIST_HTML =
    '<div class="sl-sidebar" id="presentation-list-sidebar">' +
      '<div class="sl-sidebar-header"><h3>Apresentações</h3></div>' +
      '<div class="sl-sidebar-body">' +
        '<div class="sl-metadata-card" data-slides-deck-id="deck-old">' +
          '<div>Old deck from a previous open</div><div>1 slide(s)</div></div>' +
      '</div></div>';

function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}

function readSuite(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function deferred() {
    var resolve;
    var promise = new Promise(function (done) { resolve = done; });
    return { promise: promise, resolve: resolve };
}

function jsonResponse(body, ok, status) {
    return {
        ok: ok !== false,
        status: status || (ok === false ? 500 : 200),
        json: function () { return Promise.resolve(body); }
    };
}

function deckResponse(html) {
    return {
        ok: true,
        status: 200,
        text: function () { return Promise.resolve(html); }
    };
}

/*
 * `closest('[id^="window-body-"]')` is a prefix selector the mini DOM does not
 * implement. Browsers do; answer it per node so the shipped code runs exactly
 * as it does in the desktop.
 */
function withWindowClosest(node, windowBody) {
    var base = node.closest.bind(node);
    node.closest = function (selector) {
        if (String(selector).indexOf('[id^="window-body-"]') >= 0) return windowBody;
        return base(selector);
    };
}

function createApp() {
    var doc = createDocument();
    var app = {
        document: doc,
        sandbox: null,
        instances: {},
        active: null,
        lists: [],
        saves: [],
        decks: [],
        tabStore: {}
    };

    var raw = {
        window: null,
        globalThis: null,
        document: doc,
        console: console,
        Promise: Promise,
        Date: Date,
        Math: Math,
        JSON: JSON,
        String: String,
        Object: Object,
        Array: Array,
        RegExp: RegExp,
        Map: Map,
        Error: Error,
        Number: Number,
        isFinite: isFinite,
        parseInt: parseInt,
        encodeURIComponent: encodeURIComponent,
        decodeURIComponent: decodeURIComponent,
        setTimeout: function (fn) { if (typeof fn === "function") fn(); return 0; },
        clearTimeout: function () {},
        localStorage: { getItem: function () { return null; }, setItem: function () {} },
        sessionStorage: {
            getItem: function (key) { return Object.prototype.hasOwnProperty.call(app.tabStore, key) ? app.tabStore[key] : null; },
            setItem: function (key, value) { app.tabStore[key] = String(value); }
        },
        SIDEBAR_TAB_KEY: "slides_sidebar_tab",
        location: { search: "" },
        __SHEET_DATA_MAP: {},
        __SHEET_URL_PARAMS: "",
        __SHEET_INSTANCES__: app.instances,
        gbT: function (key, fallback) { return fallback || key; }
    };
    raw.window = raw;
    raw.globalThis = raw;
    raw.SheetDefaults = {
        getSheetInstance: function (id) { return app.instances[id] || null; },
        getActiveSheetInstance: function () { return app.active; },
        setActiveSheetInstance: function (inst) {
            if (!inst) return null;
            app.active = inst;
            raw.__LOADED_SHEET = inst.loadedSheet || null;
            raw.__SHEET_INITIAL_ID = inst.sheetId || null;
            return inst;
        },
        bindSheet: function (target, sheetId, loadedSheet) {
            if (!target) return false;
            target.sheetId = String(sheetId == null ? "" : sheetId);
            if (loadedSheet !== undefined) target.loadedSheet = loadedSheet || null;
            return true;
        },
        clearSheetBinding: function (target) {
            if (!target) return;
            target.loadedSheet = null;
            target.sheetId = "";
        },
        dirtyRevisions: new Map(),
        SheetAPI: { flush: function () { return Promise.resolve(); } }
    };
    raw.fetch = function (url) {
        var address = String(url);
        if (address.indexOf("/api/sheet/list") === 0) {
            var list = deferred();
            app.lists.push(list);
            return list.promise;
        }
        if (address.indexOf("/suite/slides/fragments/presentation-list") === 0) {
            var deckRequest = deferred();
            app.decks.push(deckRequest);
            return deckRequest.promise;
        }
        if (address.indexOf("/api/sheet/save") === 0) {
            app.saves.push(arguments[1] && arguments[1].body ? JSON.parse(arguments[1].body) : {});
            return Promise.resolve(jsonResponse({
                id: WORKBOOK_ID,
                name: WORKBOOK_NAME,
                success: true,
                fidelity: "written",
                write_back: { state: "no_target" }
            }));
        }
        return Promise.resolve(jsonResponse({ error: "not found" }, false, 404));
    };
    raw.htmx = {
        process: function () {}
    };

    vm.createContext(raw);
    vm.runInContext(readSuite("sheet/sheet-inline/01_sidebar_a.js"), raw, { filename: "01_sidebar_a.js" });
    vm.runInContext(readSuite("sheet/sheet-inline/01_sidebar_b.js"), raw, { filename: "01_sidebar_b.js" });
    vm.runInContext(readSuite("slides/modules/04c_sidebar_files.js"), raw, { filename: "04c_sidebar_files.js" });
    app.sandbox = raw;

    var sheetBody = doc.createElement("div");
    sheetBody.id = "window-body-sheet";
    sheetBody.dataset.windowId = "sheet";
    doc.body.appendChild(sheetBody);
    sheetBody.innerHTML =
        '<aside id="sheet-sidebar" class="sheet-sidebar"><div class="sidebar-tabs">' +
          '<button class="sidebar-tab active" data-sidebar-tab="files">Files</button>' +
          '<button class="sidebar-tab" data-sidebar-tab="panels">Panels</button></div>' +
          '<div class="sidebar-content" id="sidebar-files" data-sidebar-content="files"></div>' +
          '<div class="sidebar-content" id="sidebar-panels" data-sidebar-content="panels"></div>' +
        '</aside><input id="sheetName" value="' + WORKBOOK_NAME + '" />' +
        '<div id="sheet-content"></div>';

    var sheetInst = {
        windowId: "sheet",
        body: sheetBody,
        sheetId: WORKBOOK_ID,
        loadedSheet: { id: WORKBOOK_ID, name: WORKBOOK_NAME, worksheets: [{ name: "Sheet1", data: {} }] },
        loadError: null,
        worksheetIndex: 0,
        grid: { cells: new Map(), editingCell: null }
    };
    app.instances.sheet = sheetInst;
    app.active = sheetInst;
    raw.__LOADED_SHEET = sheetInst.loadedSheet;
    raw.__SHEET_INITIAL_ID = WORKBOOK_ID;

    var slidesBody = doc.createElement("div");
    slidesBody.id = "window-body-slides";
    slidesBody.dataset.windowId = "slides";
    doc.body.appendChild(slidesBody);
    slidesBody.innerHTML =
        '<div id="slides-app" class="gb-app slides-app"><aside id="slides-sidebar" class="slides-sidebar">' +
          '<div class="sidebar-tabs">' +
            '<button class="sidebar-tab active" data-sidebar-tab="thumbs">Slides</button>' +
            '<button class="sidebar-tab" data-sidebar-tab="files">Files</button></div>' +
          '<div class="sidebar-content" id="sidebar-thumbs" data-sidebar-content="thumbs"></div>' +
          '<div class="sidebar-content" id="slides-sidebar-files" data-sidebar-content="files"></div>' +
        '</aside><input id="presTitle" value="Review deck" /><div id="slides-content"></div></div>';

    var sheetName = sheetBody.querySelector("#sheetName");
    var sheetFilesTab = sheetBody.querySelector('[data-sidebar-tab="files"]');
    var sheetPanelsTab = sheetBody.querySelector('[data-sidebar-tab="panels"]');
    var sheetFilesPanel = doc.getElementById("sidebar-files");
    var sheetPanelsPanel = sheetBody.querySelector("#sidebar-panels");
    var deckTitle = slidesBody.querySelector("#presTitle");
    var slidesThumbsTab = slidesBody.querySelector('[data-sidebar-tab="thumbs"]');
    var slidesFilesTab = slidesBody.querySelector('[data-sidebar-tab="files"]');
    var slidesThumbsPanel = doc.getElementById("sidebar-thumbs");
    var slidesFilesPanel = doc.getElementById("slides-sidebar-files");

    withWindowClosest(sheetName, sheetBody);
    withWindowClosest(deckTitle, slidesBody);

    app.sheet = {
        body: sheetBody,
        filesTab: sheetFilesTab,
        panelsTab: sheetPanelsTab,
        filesPanel: sheetFilesPanel,
        panelsPanel: sheetPanelsPanel,
        name: sheetName
    };
    app.slides = {
        body: slidesBody,
        thumbsTab: slidesThumbsTab,
        filesTab: slidesFilesTab,
        thumbsPanel: slidesThumbsPanel,
        filesPanel: slidesFilesPanel,
        title: deckTitle
    };
    app.loadSidebar = function () {
        raw.loadSidebar({ body: sheetBody, windowBody: sheetBody });
        return app.lists[app.lists.length - 1];
    };
    return app;
}

function deckIds(panel) {
    return panel.querySelectorAll("[data-slides-deck-id]").map(function (card) {
        return card.getAttribute("data-slides-deck-id");
    });
}

function sheetRows(panel) {
    return panel.querySelectorAll(".ss-sidebar, .ss-metadata-card, .ss-sidebar-header, .ss-empty-hint");
}

function pressCtrlS(target) {
    var event = {
        type: "keydown",
        key: "s",
        ctrlKey: true,
        metaKey: false,
        preventDefault: function () { this.defaultPrevented = true; },
        stopPropagation: function () { this._stopped = true; }
    };
    target.dispatchEvent(event);
    return event;
}

async function run() {
    var app = createApp();
    var sheet = app.sheet;
    var slides = app.slides;

    // A Sheet window is already active with its workbook catalogue rendered.
    var pendingList = app.loadSidebar();
    pendingList.resolve(jsonResponse([{
        id: WORKBOOK_ID,
        name: WORKBOOK_NAME,
        updated_at: "2026-12-10T09:00:00Z",
        worksheet_count: 2
    }]));
    await settle();
    check(sheet.filesPanel.querySelectorAll(".ss-metadata-card").length === 1, "the Sheet window starts with its own workbook row");
    check(sheet.filesPanel.textContent.indexOf("My Sheets") >= 0, "the Sheet catalogue carries its own header");

    // A deck list loaded before this round is on screen.
    slides.filesPanel.innerHTML = DECK_LIST_HTML;
    check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "the Slides Files panel starts with deck cards only");
    check(sheetRows(slides.filesPanel).length === 0, "no Sheet row is inside the Slides panel");

    // Ctrl+S while the deck title is focused belongs to Slides, not Sheet.
    var ctrlS = pressCtrlS(slides.title);
    await settle();
    check(app.saves.length === 0, "Ctrl+S in the Slides window does not save the workbook");
    check(ctrlS.defaultPrevented !== true, "Ctrl+S in the Slides window is left to Slides");
    check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "a Slides Ctrl+S leaves the deck list intact");
    check(sheetRows(slides.filesPanel).length === 0, "a Slides Ctrl+S paints no My Sheets row");

    // Switching thumbnail rail <-> Files refetches and keeps only decks.
    for (var round = 0; round < 3; round += 1) {
        var requestsBefore = app.decks.length;
        slides.thumbsTab.click();
        check(slides.thumbsPanel.style.display === "flex", "round " + round + ": the thumbnail rail is shown");
        check(slides.filesPanel.style.display === "none", "round " + round + ": the Files panel is hidden");
        slides.filesTab.click();
        check(slides.filesPanel.style.display === "flex", "round " + round + ": Files is shown again");
        check(slides.thumbsPanel.style.display === "none", "round " + round + ": the thumbnail rail is hidden");
        check(app.decks.length === requestsBefore + 1, "round " + round + ": opening Files requests the deck list");
        app.decks[app.decks.length - 1].resolve(deckResponse(DECK_LIST_HTML));
        await settle();
        check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "round " + round + ": only deck cards remain");
        check(sheetRows(slides.filesPanel).length === 0, "round " + round + ": no Sheet row leaks while switching");
        check(slides.filesPanel.textContent.indexOf("My Sheets") === -1, "round " + round + ": the Sheet header never appears");
        check(slides.filesPanel.textContent.indexOf("+ New") === -1, "round " + round + ": the New Sheet control never appears");
        check(slides.filesPanel.textContent.indexOf(WORKBOOK_NAME) === -1, "round " + round + ": the open workbook name never appears");
    }

    // A delayed reply from an earlier Files open must not replace the current list.
    slides.thumbsTab.click();
    slides.filesTab.click();
    var olderRequest = app.decks.length - 1;
    slides.thumbsTab.click();
    slides.filesTab.click();
    var newerRequest = app.decks.length - 1;
    check(newerRequest === olderRequest + 1, "two Files activations leave two pending deck requests");
    app.decks[newerRequest].resolve(deckResponse(DECK_LIST_HTML));
    await settle();
    app.decks[olderRequest].resolve(deckResponse(STALE_DECK_LIST_HTML));
    await settle();
    check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "the newest deck list wins over a delayed older reply");
    check(slides.filesPanel.textContent.indexOf("Old deck from a previous open") === -1, "a delayed reply cannot resurrect a previous deck list");
    check(sheetRows(slides.filesPanel).length === 0, "the delayed reply never injects Sheet rows");

    // Even if the panel is handed Sheet markup, Files clears it and reloads decks.
    slides.filesPanel.innerHTML = sheet.filesPanel.innerHTML;
    check(sheetRows(slides.filesPanel).length > 0, "the fixture can hand Sheet markup to the Slides panel");
    slides.thumbsTab.click();
    slides.filesTab.click();
    check(sheetRows(slides.filesPanel).length === 0, "opening Files clears foreign Sheet markup");
    app.decks[app.decks.length - 1].resolve(deckResponse(DECK_LIST_HTML));
    await settle();
    check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "opening Files restores the deck catalogue");
    check(slides.filesPanel.textContent.indexOf("Apresentações") >= 0, "the restored list carries deck metadata");

    // The Sheet tab belongs to the Sheet window: it must not refresh Slides.
    var decksBeforeSheetTab = app.decks.length;
    sheet.filesTab.click();
    check(app.decks.length === decksBeforeSheetTab, "the Sheet Files tab does not request the deck list");
    check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "the Sheet tab leaves the deck list alone");
    check(slides.filesPanel.style.display === "flex", "the Sheet tab does not hide the Slides Files panel");

    // Ctrl+S inside the Sheet window still saves that workbook.
    var sheetCtrlS = pressCtrlS(sheet.name);
    await settle();
    check(sheetCtrlS.defaultPrevented === true, "Ctrl+S in the Sheet window is claimed by Sheet");
    check(app.saves.length === 1, "Ctrl+S in the Sheet window saves once");
    check(app.saves[0].id === WORKBOOK_ID, "the save targets the workbook bound to the Sheet window");
    check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "the workbook save does not touch the deck list");

    // Restoring the saved Files tab must click this window's tab only.
    app.tabStore.slides_sidebar_tab = "files";
    var decksBeforeRestore = app.decks.length;
    app.sandbox.initSidebar();
    await settle();
    check(app.decks.length === decksBeforeRestore + 1, "restoring the Files tab requests the deck list once");
    app.decks[app.decks.length - 1].resolve(deckResponse(DECK_LIST_HTML));
    await settle();
    check(deckIds(slides.filesPanel).join(",") === "deck-review,deck-q3", "restoring the tab keeps only deck cards");

    // The desktop now has exactly one #sidebar-files, owned by Sheet.
    var globalFiles = app.document.querySelectorAll("#sidebar-files");
    check(globalFiles.length === 1, "only the Sheet window keeps the #sidebar-files id");
    check(globalFiles[0] === sheet.filesPanel, "the global #sidebar-files resolves to the Sheet panel");
    check(slides.filesPanel.id === "slides-sidebar-files", "the Slides panel has its own id");

    // The shipped markup keeps that id and loads the scoped module.
    var slidesHtml = fs.readFileSync(path.join(SUITE, "slides/slides.html"), "utf8");
    check(slidesHtml.indexOf('id="slides-sidebar-files"') >= 0, "slides.html declares the Slides-owned Files panel");
    check(slidesHtml.indexOf('id="sidebar-files"') === -1, "slides.html no longer declares the shared #sidebar-files id");
    check(slidesHtml.indexOf("04c_sidebar_files.js") >= 0, "slides.html loads the scoped Files module");
}

run().then(function () {
    process.stdout.write("issue_4133_slides_files_scope_offline: " + passed + " checks passed\n");
}).catch(function (error) {
    console.error(error && error.stack || error);
    process.exitCode = 1;
});
