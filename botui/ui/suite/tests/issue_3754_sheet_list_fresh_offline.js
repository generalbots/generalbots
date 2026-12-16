#!/usr/bin/env node
"use strict";

/*
 * #3754 — My Sheets kept showing the catalogue read at boot, so a workbook
 * saved in this window stayed invisible until the app was closed and reopened.
 *
 * Runs the shipped sheet/sheet-inline/01_sidebar_a.js + 01_sidebar_b.js in a
 * Node vm over the mini DOM, with two app windows and deferred /api/sheet/list
 * responses. It pins the client contract:
 *   1. an acknowledged save inserts the workbook once in the originating
 *      window (newest first), and not in the other window;
 *   2. a later list refetch keeps exactly one row with the confirmed name;
 *   3. a list response that was already in flight before the save cannot drop
 *      the new row;
 *   4. rename updates the same card in place (no old title, no duplicate), and
 *      a rejected rename changes nothing;
 *   5. a save that reports fidelity "not_written" is not listed.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3754_sheet_list_fresh_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var passed = 0;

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

function listResponse(items) {
    return {
        ok: true,
        status: 200,
        json: function () { return Promise.resolve(items); }
    };
}

function errorResponse(status, body) {
    return {
        ok: false,
        status: status || 500,
        json: function () { return Promise.resolve(body || {}); }
    };
}

function makeApp() {
    var doc = createDocument();
    var app = {
        document: doc,
        sandbox: null,
        instances: {},
        active: null,
        lists: [],
        saves: [],
        saveResponse: null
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
        encodeURIComponent: encodeURIComponent,
        decodeURIComponent: decodeURIComponent,
        setTimeout: function (fn) { (raw.__timers = raw.__timers || []).push(fn); return 0; },
        clearTimeout: function () {},
        localStorage: { getItem: function () { return null; }, setItem: function () {} },
        sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
        // Keep 01_sidebar_b.js from appending a real htmx script.
        htmx: {}
    };
    raw.window = raw;
    raw.globalThis = raw;
    raw.__SHEET_INSTANCES__ = app.instances;
    raw.SheetDefaults = {
        getSheetInstance: function (windowId) { return app.instances[windowId] || null; },
        getActiveSheetInstance: function () { return app.active; },
        setActiveSheetInstance: function (inst) { if (inst) app.active = inst; },
        bindSheet: function (target, sheetId, loadedSheet) {
            if (!target) return false;
            var next = String(sheetId == null ? "" : sheetId);
            target.sheetId = next;
            if (loadedSheet !== undefined) target.loadedSheet = loadedSheet || null;
            return true;
        },
        boundSheetId: function (target) {
            return String((target && target.loadedSheet && target.loadedSheet.id) || (target && target.sheetId) || "");
        },
        isRealSheetId: function (id) {
            var value = String(id == null ? "" : id).trim();
            return value !== "" && value !== "current" && value !== "loading";
        },
        clearSheetBinding: function (target) {
            if (!target) return;
            target.loadedSheet = null;
            target.sheetId = "";
        },
        dirtyRevisions: new Map(),
        SheetAPI: { flush: function () { return Promise.resolve(); } }
    };
    raw.fetch = function (url, options) {
        var address = String(url);
        if (address.indexOf("/api/sheet/list") === 0) {
            var pending = deferred();
            app.lists.push(pending);
            return pending.promise;
        }
        if (address.indexOf("/api/sheet/save") === 0) {
            app.saves.push(options && options.body ? JSON.parse(options.body) : {});
            var reply = app.saveResponse;
            if (!reply) reply = { ok: true, body: { success: true, id: "saved-id" } };
            return Promise.resolve(reply.ok === false
                ? errorResponse(reply.status, reply.body)
                : {
                    ok: true,
                    status: 200,
                    json: function () { return Promise.resolve(reply.body || {}); }
                });
        }
        return Promise.resolve(errorResponse(404, { error: "not found" }));
    };

    vm.createContext(raw);
    vm.runInContext(readSuite("sheet/sheet-inline/01_sidebar_a.js"), raw, { filename: "01_sidebar_a.js" });
    vm.runInContext(readSuite("sheet/sheet-inline/01_sidebar_b.js"), raw, { filename: "01_sidebar_b.js" });
    app.sandbox = raw;

    app.addWindow = function (windowId, sheetId, name) {
        var body = doc.createElement("div");
        body.id = "window-body-" + windowId;
        doc.body.appendChild(body);

        var sidebar = doc.createElement("div");
        sidebar.id = "sidebar-files";
        body.appendChild(sidebar);

        var nameInput = doc.createElement("input");
        nameInput.id = "sheetName";
        nameInput.value = name;
        body.appendChild(nameInput);

        var content = doc.createElement("div");
        content.id = "sheet-content";
        body.appendChild(content);

        var inst = {
            windowId: windowId,
            body: body,
            sheetId: sheetId,
            loadedSheet: {
                id: sheetId,
                name: name,
                worksheets: [{ name: "Sheet1", data: { A1: { v: 12 }, B1: { v: 30 }, C1: { v: 42, f: "=A1+B1" } } }]
            },
            loadError: null,
            worksheetIndex: 0,
            grid: { cells: new Map(), editingCell: null }
        };
        app.instances[windowId] = inst;
        if (!app.active) app.active = inst;
        return { body: body, inst: inst, sidebar: sidebar, nameInput: nameInput };
    };
    app.loadSidebar = function (win) {
        raw.loadSidebar({ body: win.body });
        return app.lists[app.lists.length - 1];
    };
    app.respond = function (index, items) {
        app.lists[index].resolve(listResponse(items));
    };
    app.respondError = function (index, status, body) {
        app.lists[index].resolve(errorResponse(status, body));
    };
    app.cards = function (win) {
        return win.sidebar.querySelectorAll(".ss-metadata-card");
    };
    app.cardIds = function (win) {
        return app.cards(win).map(function (card) { return card.getAttribute("data-sheet-id"); });
    };
    app.cardNames = function (win) {
        return app.cards(win).map(function (card) {
            var title = card.querySelector(".ss-card-name");
            return title ? title.textContent : "";
        });
    };
    return app;
}

function seed(item) {
    return {
        id: item.id,
        name: item.name,
        updated_at: item.updated_at,
        worksheet_count: item.worksheet_count == null ? 1 : item.worksheet_count
    };
}

async function saveAppearsFreshInTheOriginatingWindow() {
    var app = makeApp();
    var sheetsA = app.addWindow("sheet-a", "draft-3754", "Synthetic 3754");
    var sheetsB = app.addWindow("sheet-b", "old-b", "Another workbook");

    app.loadSidebar(sheetsA);
    app.loadSidebar(sheetsB);
    app.respond(0, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    app.respond(1, [seed({ id: "old-b", name: "Another workbook", updated_at: "2026-01-02T00:00:00Z" })]);
    await settle();

    check(app.cardIds(sheetsA).join(",") === "old-a", "window A starts with its own catalogue");
    check(app.cardIds(sheetsB).join(",") === "old-b", "window B starts with its own catalogue");

    app.saveResponse = {
        ok: true,
        body: {
            id: "new-3754",
            success: true,
            model_saved: true,
            message: "Saved",
            write_back: { state: "no_target" }
        }
    };
    var saved = await app.sandbox.saveSheet({ body: sheetsA.body });
    await settle();

    check(saved === true, "the first save is acknowledged");
    check(app.cardIds(sheetsA)[0] === "new-3754", "the saved workbook is the newest card immediately");
    check(app.cardIds(sheetsA).filter(function (id) { return id === "new-3754"; }).length === 1,
        "the saved workbook appears exactly once after the save");
    check(app.cardNames(sheetsA)[0] === "Synthetic 3754", "the card carries the confirmed display name");
    check(app.cardIds(sheetsB).indexOf("new-3754") === -1,
        "the other window's My Sheets is not changed");

    // A list fetch after the save must preserve the row, not duplicate it.
    app.loadSidebar(sheetsA);
    check(app.cardIds(sheetsA)[0] === "new-3754",
        "the optimistic row stays visible while the refetch is pending");
    app.respond(2, [
        seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" }),
        seed({ id: "new-3754", name: "Synthetic 3754", updated_at: "2026-12-14T10:00:00Z" })
    ]);
    await settle();

    check(app.cardIds(sheetsA)[0] === "new-3754", "the refetched list keeps the newest row first");
    check(app.cardIds(sheetsA).filter(function (id) { return id === "new-3754"; }).length === 1,
        "a list refetch does not duplicate the saved workbook");
    check(app.cardNames(sheetsA)[0] === "Synthetic 3754", "the refetched card keeps the confirmed name");
}

async function aStaleListResponseCannotDropTheSavedRow() {
    var app = makeApp();
    var sheets = app.addWindow("sheet-a", "draft-3754", "Synthetic 3754");

    app.loadSidebar(sheets);
    app.respond(0, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    await settle();

    // This list request starts before the save and answers with the pre-save
    // catalogue. It must lose against the acknowledged save.
    app.loadSidebar(sheets);
    app.saveResponse = {
        ok: true,
        body: {
            id: "new-3754",
            success: true,
            message: "Saved",
            write_back: { state: "no_target" }
        }
    };
    var saved = await app.sandbox.saveSheet({ body: sheets.body });
    await settle();
    check(saved === true, "the save completes while the old list is in flight");
    check(app.cardIds(sheets).indexOf("new-3754") >= 0, "the save inserts the row before the stale list answers");

    app.respond(1, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    await settle();

    check(app.cardIds(sheets)[0] === "new-3754", "the stale list cannot displace the saved row");
    check(app.cardIds(sheets).filter(function (id) { return id === "new-3754"; }).length === 1,
        "the stale list cannot duplicate the saved row either");
    check(app.cardIds(sheets).indexOf("old-a") >= 0, "the rest of the catalogue remains available");
}

async function aListFailureKeepsTheSavedRowAndRetriesOnlyTheList() {
    var app = makeApp();
    var sheets = app.addWindow("sheet-a", "draft-3754", "Synthetic 3754");
    app.loadSidebar(sheets);
    app.respond(0, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    await settle();

    app.saveResponse = {
        ok: true,
        body: { id: "new-3754", success: true, message: "Saved", write_back: { state: "no_target" } }
    };
    await app.sandbox.saveSheet({ body: sheets.body });
    await settle();
    var savesAfterSave = app.saves.length;

    app.loadSidebar(sheets);
    app.respondError(1, 503, { error: "catalogue unavailable" });
    await settle();

    check(app.cardIds(sheets).filter(function (id) { return id === "new-3754"; }).length === 1,
        "a failed list keeps the already-saved card visible");
    var error = sheets.sidebar.querySelector(".ss-list-error");
    check(!!error, "a failed list is shown separately from the save result");
    var retry = sheets.sidebar.querySelector(".ss-list-retry");
    check(!!retry, "the list failure offers a Retry control");
    check(app.saves.length === savesAfterSave, "retrying the list must not resubmit the save");

    retry.click();
    check(app.lists.length === 3, "Retry issues a new list read");
    check(app.saves.length === savesAfterSave, "Retry does not touch /api/sheet/save");
    app.respond(2, [
        seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" }),
        seed({ id: "new-3754", name: "Synthetic 3754", updated_at: "2026-12-14T10:00:00Z" })
    ]);
    await settle();
    check(!sheets.sidebar.querySelector(".ss-list-error"), "a successful list clears the error");
    check(app.cardIds(sheets)[0] === "new-3754", "the recovered list still has the saved row first");
}

async function renameUpdatesTheSameCard() {
    var app = makeApp();
    var sheets = app.addWindow("sheet-a", "old-a", "Budget");
    app.loadSidebar(sheets);
    app.respond(0, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    await settle();

    sheets.nameInput.value = "Budget 2027";
    app.saveResponse = { ok: true, body: { id: "old-a", success: true, message: "Sheet renamed" } };
    await app.sandbox.renameSheet({ body: sheets.body });
    await settle();

    check(app.cardIds(sheets).filter(function (id) { return id === "old-a"; }).length === 1,
        "a successful rename keeps one card for the workbook");
    check(app.cardNames(sheets)[0] === "Budget 2027", "the card shows the new title");
    check(app.cardNames(sheets).indexOf("Budget") === -1, "the old title is gone");

    app.saveResponse = { ok: false, status: 409, body: { error: "rename rejected" } };
    sheets.nameInput.value = "Rejected title";
    await app.sandbox.renameSheet({ body: sheets.body });
    await settle();

    check(app.cardNames(sheets)[0] === "Budget 2027", "a rejected rename is not listed as persisted");
    check(app.cardIds(sheets).length === 1, "a rejected rename does not add a duplicate card");
}

async function notWrittenIsNotListed() {
    var app = makeApp();
    var sheets = app.addWindow("sheet-a", "draft-3754", "Not on disk");
    app.loadSidebar(sheets);
    app.respond(0, []);
    await settle();
    check(app.cardIds(sheets).length === 0, "an empty account starts without cards");
    check(sheets.sidebar.querySelector(".ss-sidebar-header") !== null,
        "an empty account still shows the + New header");

    app.saveResponse = {
        ok: true,
        body: { id: "draft-3754", success: true, fidelity: "not_written", message: "Not written" }
    };
    var saved = await app.sandbox.saveSheet({ body: sheets.body });
    await settle();

    check(saved === false, "a not_written save is not reported as persisted");
    check(app.cardIds(sheets).length === 0, "a not_written save must not add a My Sheets row");
}

(async function main() {
    await saveAppearsFreshInTheOriginatingWindow();
    console.log("[PASS] save response -> list refetch/insert -> row present once");
    await aStaleListResponseCannotDropTheSavedRow();
    console.log("[PASS] stale list response cannot drop the saved row");
    await aListFailureKeepsTheSavedRowAndRetriesOnlyTheList();
    console.log("[PASS] list failure keeps the row and Retry only refetches the list");
    await renameUpdatesTheSameCard();
    console.log("[PASS] rename updates in place; rejected rename is ignored");
    await notWrittenIsNotListed();
    console.log("[PASS] not_written save is not listed; empty list keeps + New");
    console.log("\n" + passed + " checks passed, 0 failed");
})().catch(function (error) {
    console.error("[FAIL] " + (error && error.stack ? error.stack : error));
    process.exitCode = 1;
});
