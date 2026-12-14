#!/usr/bin/env node
"use strict";

/*
 * #3731 — opening a workbook after a storage read failure replaced the
 * existing one with a blank document. The client bound the requested id before
 * the read answered, so the failed open left the window pointing at a workbook
 * it never loaded; the next save/flush persisted an empty model over it.
 *
 * This runs the shipped `sheet/sheet-inline/01_sidebar_a.js` in a tiny DOM/VM.
 * When `/api/sheet/load` fails:
 *   1. the previously bound workbook and its cells stay in place;
 *   2. the failed id does not become the window's document;
 *   3. a retryable error is shown, and its Retry button re-issues the load.
 *
 * A second case starts from the unsaved "current" scratch workbook: a failed
 * open must clear that binding (never leave the failed id active) and show the
 * same error. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3731_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

var PREVIOUS = {
    id: "prev-id",
    name: "Budget",
    worksheets: [{ name: "Sheet1", data: { A1: { v: "keep me" } } }],
};

function boot(options) {
    options = options || {};
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var calls = [];
    var inst = {
        windowId: "sheet-1",
        body: null,
        sheetId: options.locked ? "current" : (options.previous ? PREVIOUS.id : "current"),
        loadedSheet: options.previous ? PREVIOUS : null,
        loadError: null,
        worksheetIndex: 0,
    };
    var host = doc.createElement("div");
    host.id = "sheet-content";
    doc.body.appendChild(host);
    inst.body = doc.body;
    inst.body._map["#sheet-content"] = host;
    doc.activeElement = doc.body;

    var grid = {
        cells: new Map(),
        pool: [],
        usedCount: 0,
        requestSeq: 0,
        totalRows: 0,
        init: function () {},
        render: function () {},
    };
    inst.grid = grid;

    ctx.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
    ctx.encodeURIComponent = encodeURIComponent;
    ctx.fetch = function (url) {
        calls.push(String(url));
        return Promise.resolve({
            ok: false,
            status: 503,
            json: function () {
                return Promise.resolve({
                    error: "The workbook could not be read from storage. Nothing was changed — retry.",
                    code: "sheet_storage_unavailable",
                    retryable: true,
                });
            },
        });
    };

    function bindSheet(target, sheetId, loadedSheet) {
        var nextId = String(sheetId == null ? "" : sheetId).trim();
        var currentId = String((target.loadedSheet && target.loadedSheet.id) || target.sheetId || "").trim();
        if (!isRealSheetId(nextId) && isRealSheetId(currentId)) return false;
        target.sheetId = nextId;
        if (loadedSheet !== undefined) target.loadedSheet = loadedSheet || null;
        return true;
    }
    function isRealSheetId(id) {
        var value = String(id == null ? "" : id).trim();
        return value !== "" && value !== "current" && value !== "loading";
    }
    function clearSheetBinding(target) {
        target.loadedSheet = null;
        target.sheetId = "";
    }
    ctx.SheetDefaults = {        bindSheet: bindSheet,
        boundSheetId: function (target) {
            return String((target.loadedSheet && target.loadedSheet.id) || target.sheetId || "").trim();
        },
        clearSheetBinding: clearSheetBinding,
        isRealSheetId: isRealSheetId,
        beginSheetOpen: function (target, requestedId) {
            if (!target) return null;
            target.openSeq = (target.openSeq || 0) + 1;
            target.openPending = true;
            target.openTarget = String(requestedId == null ? "" : requestedId);
            return target.openSeq;
        },
        isSheetOpenCurrent: function (target, token) {
            if (!target || token == null) return true;
            return target.openSeq === token && target.openPending === true;
        },
        endSheetOpen: function (target, token) {
            if (!target || token == null || target.openSeq !== token) return;
            target.openPending = false;
            target.openTarget = "";
        },
        getActiveSheetInstance: function () { return inst; },
        setActiveSheetInstance: function (target) { inst = target; },
    };

    load("sheet/sheet-inline/01_sidebar_a.js", sandbox);

    return {
        ctx: ctx,
        doc: doc,
        inst: function () { return inst; },
        host: host,
        grid: grid,
        calls: calls,
        loadSheet: function (id) { ctx.loadSheet(id); return settle(); },
    };
}

function errorBox(host) {
    var box = null;
    host.children.forEach(function (child) {
        if (String(child.className || "").indexOf("gb-sheet-load-error") >= 0) box = child;
    });
    return box;
}

function buttonIn(box) {
    var found = null;
    (box ? box.children : []).forEach(function (child) {
        if (String(child.tagName) === "BUTTON") found = child;
    });
    return found;
}

test("a failed read keeps the previous workbook and shows a retry", function () {
    var app = boot({ previous: true });
    return app.loadSheet("target-id").then(function () {
        var inst = app.inst();
        assert(inst.sheetId === PREVIOUS.id, "the failed id must not stay bound; got " + inst.sheetId);
        assert(inst.loadedSheet && inst.loadedSheet.id === PREVIOUS.id, "the previous workbook stays loaded");
        assert(inst.loadError === null, "the previous workbook is still a valid document");
        assert(app.ctx.__LOADED_SHEET && app.ctx.__LOADED_SHEET.id === PREVIOUS.id, "the previous workbook stays current");
        assert(app.grid.cells.get("A1") && app.grid.cells.get("A1").v === "keep me", "the previous cell content is rendered");
        var box = errorBox(app.host);
        assert(box, "the load failure is rendered inside the window");
        assert(box.getAttribute("role") === "alert", "the failure is announced");
        assert(buttonIn(box), "the error offers a Retry button");
        assert(app.calls.length === 1 && app.calls[0].indexOf("target-id") >= 0, "only the requested workbook was read");
    });
});

test("retry re-issues the same load", function () {
    var app = boot({ previous: true });
    return app.loadSheet("target-id").then(function () {
        var box = errorBox(app.host);
        var retry = buttonIn(box);
        assert(retry, "the retry control exists");
        retry.click();
        return settle(80).then(function () {
            assert(app.calls.length === 2, "Retry reads the workbook again; calls=" + app.calls.length);
            assert(app.calls[1].indexOf("target-id") >= 0, "Retry targets the file that failed");
            assert(app.inst().sheetId === PREVIOUS.id, "a failed retry still keeps the previous workbook");
        });
    });
});

test("a failed first open on the scratch workbook never binds the failed id", function () {
    var app = boot({ previous: false });
    return app.loadSheet("target-id").then(function () {
        var inst = app.inst();
        assert(inst.sheetId !== "target-id", "the failed id must not become the document");
        assert(inst.loadedSheet === null, "no workbook was opened");
        assert(inst.loadError && inst.loadError.requestedId === "target-id", "the window records the failure");
        assert(app.ctx.__SHEET_INITIAL_ID !== "target-id", "the failed id is not left as the window's document");
        var box = errorBox(app.host);
        assert(box, "the failure is visible");
        assert(buttonIn(box), "the error offers a Retry button");
        assert(app.grid.cells.size === 0, "no blank grid is bound to the existing workbook");
    });
});

test("the boot path records the error instead of opening a blank scratch workbook", function () {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    doc.querySelector = function () { return null; };
    ctx.URLSearchParams = URLSearchParams;
    ctx.__SHEET_URL_PARAMS = "?bucket=gb&path=Budget.xlsx";
    ctx.fetch = function () {
        return Promise.resolve({
            ok: false,
            status: 503,
            json: function () {
                return Promise.resolve({
                    error: "The workbook could not be read from storage. Nothing was changed — retry.",
                    code: "sheet_storage_unavailable",
                    retryable: true,
                });
            },
        });
    };

    load("sheet/sheet-inline/02_boot.js", sandbox);
    return settle(40).then(function () {
        assert(ctx.__SHEET_LOAD_ERROR, "the boot failure is surfaced");
        assert(
            String(ctx.__SHEET_LOAD_ERROR.message).indexOf("could not be read") >= 0,
            "the error carries the storage failure message"
        );
        assert(
            ctx.__SHEET_INITIAL_ID !== "current",
            "the reader must not fall back to the scratch workbook after a failed read"
        );
        assert(ctx.__SHEET_INITIAL_ID === null, "no workbook id is bound after a failed open");
    });
});

h.finish();
