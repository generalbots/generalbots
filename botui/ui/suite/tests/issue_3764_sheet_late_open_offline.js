#!/usr/bin/env node
"use strict";

/*
 * #3764 — a late failure opening workbook A replaced the successfully opened
 * workbook B. The successful open already checked its request token, but the
 * failure handler rolled the window back to whatever was bound when A started,
 * repainted that grid and showed A's Retry over B.
 *
 * This runs the shipped sheet open path in a tiny DOM/VM with deferred
 * /api/sheet/load responses:
 *   1. after B succeeds, A's older 503 is ignored: B keeps its id, binding,
 *      rendered cells and save target, and no error/Retry replaces it;
 *   2. while B is still pending, A's older failure has no side effect;
 *   3. an older success is ignored for the same reason;
 *   4. if the newest open genuinely fails, the last successfully loaded
 *      workbook (not the failed optimistic target) is restored and Retry
 *      targets only the failed request.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3764_sheet_late_open_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var PREVIOUS = {
    id: "prev-id",
    name: "Budget",
    worksheets: [{ name: "Sheet1", data: { A1: { v: "keep me" } } }],
};

var SHEET_A = {
    id: "a-id",
    name: "A",
    worksheets: [{ name: "Sheet1", data: { A1: { v: "A-only" } } }],
};

var SHEET_B = {
    id: "b-id",
    name: "B",
    worksheets: [{ name: "Sheet1", data: { A1: { v: "B-only" } } }],
};

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 50); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function deferred() {
    var resolve;
    var promise = new Promise(function (done) { resolve = done; });
    return { promise: promise, resolve: resolve };
}

function successResponse(sheet) {
    return {
        ok: true,
        status: 200,
        json: function () { return Promise.resolve(sheet); },
    };
}

function failureResponse() {
    return {
        ok: false,
        status: 503,
        json: function () {
            return Promise.resolve({
                error: "The workbook could not be read from storage. Nothing was changed — retry.",
                code: "sheet_storage_unavailable",
                retryable: true,
            });
        },
    };
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    // Use the shipped binding/open-generation helpers, not a test stub.
    load("sheet/js/constants/01_constants.js", sandbox);

    var body = doc.createElement("div");
    body.id = "window-body-sheet-1";
    body.dataset.windowId = "sheet-1";
    body.isConnected = true;
    doc.body.appendChild(body);

    var host = doc.createElement("div");
    host.id = "sheet-content";
    body.appendChild(host);
    body._map["#sheet-content"] = host;
    doc.activeElement = body;

    var grid = {
        cells: new Map(),
        pool: [],
        usedCount: 0,
        requestSeq: 0,
        totalRows: 0,
        init: function () {},
        render: function () {},
    };
    var inst = {
        windowId: "sheet-1",
        body: body,
        sheetId: PREVIOUS.id,
        loadedSheet: PREVIOUS,
        worksheetIndex: 0,
        grid: grid,
    };
    ctx.__SHEET_INSTANCES__["sheet-1"] = inst;
    ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";
    ctx.__LOADED_SHEET = PREVIOUS;
    ctx.__SHEET_INITIAL_ID = PREVIOUS.id;

    var pending = {};
    var calls = [];
    ctx.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
    ctx.encodeURIComponent = encodeURIComponent;
    ctx.decodeURIComponent = decodeURIComponent;
    ctx.fetch = function (url) {
        var address = String(url);
        calls.push(address);
        var id = decodeURIComponent((address.split("id=")[1] || "").split("&")[0]);
        var wait = deferred();
        pending[id] = pending[id] || [];
        pending[id].push(wait);
        return wait.promise;
    };

    load("sheet/sheet-inline/01_sidebar_a.js", sandbox);

    return {
        ctx: ctx,
        doc: doc,
        host: host,
        grid: grid,
        calls: calls,
        inst: function () { return inst; },
        open: function (id) {
            ctx.loadSheet(id);
            assert(pending[id] && pending[id].length > 0, "expected a deferred read for " + id);
        },
        reply: function (id, outcome, sheet) {
            var queue = pending[id] || [];
            assert(queue.length > 0, "no pending read for " + id);
            var wait = queue.shift();
            wait.resolve(outcome === "failure" ? failureResponse() : successResponse(sheet));
        },
        loadB: function () { ctx.loadSheet("B"); },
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

function assertB(app) {
    var inst = app.inst();
    assert(inst.loadedSheet && inst.loadedSheet.id === SHEET_B.id, "B stays the loaded workbook; got " + (inst.loadedSheet && inst.loadedSheet.id));
    assert(inst.sheetId === SHEET_B.id, "B stays the bound id; got " + inst.sheetId);
    assert(app.ctx.__LOADED_SHEET && app.ctx.__LOADED_SHEET.id === SHEET_B.id, "B stays the window document");
    assert(app.ctx.__SHEET_INITIAL_ID === SHEET_B.id, "B stays the save target; got " + app.ctx.__SHEET_INITIAL_ID);
    assert(inst.loadError === null, "B is not marked as a failed load");
    assert(app.ctx.__SHEET_LOAD_ERROR === null, "no stale error is published for A");
    assert(app.grid.cells.get("A1") && app.grid.cells.get("A1").v === "B-only", "B's cell is still rendered");
    assert(errorBox(app.host) === null, "no error/Retry replaces B");
}

test("a late failure for A cannot replace the successfully opened B", function () {
    var app = boot();
    app.open("A");
    app.open("B");
    app.reply("B", "success", SHEET_B);
    return settle().then(function () {
        assertB(app);
        app.reply("A", "failure");
        return settle();
    }).then(function () {
        assertB(app);
        assert(app.calls.length === 2, "only A and B were read; calls=" + app.calls.length);
    });
});

test("a failure while B is pending has no side effect", function () {
    var app = boot();
    app.open("A");
    app.open("B");
    app.reply("A", "failure");
    return settle().then(function () {
        var inst = app.inst();
        assert(inst.openPending === true, "B is still pending");
        assert(inst.openTarget === "B", "B still owns the open generation; got " + inst.openTarget);
        assert(errorBox(app.host) === null, "A cannot surface an error while B is pending");
        assert(String(app.host._html).indexOf("Loading") >= 0, "B's loading state is preserved");
        app.reply("B", "success", SHEET_B);
        return settle();
    }).then(function () {
        assertB(app);
    });
});

test("a late success for A cannot replace B either", function () {
    var app = boot();
    app.open("A");
    app.open("B");
    app.reply("B", "success", SHEET_B);
    return settle().then(function () {
        assertB(app);
        app.reply("A", "success", SHEET_A);
        return settle();
    }).then(function () {
        assertB(app);
    });
});

test("if the newest open fails, the last good workbook is restored and Retry targets it", function () {
    var app = boot();
    app.open("A");
    app.open("B");
    app.reply("A", "failure");
    return settle().then(function () {
        app.reply("B", "failure");
        return settle();
    }).then(function () {
        var inst = app.inst();
        assert(inst.loadedSheet && inst.loadedSheet.id === PREVIOUS.id, "Budget is restored, not the failed A; got " + (inst.loadedSheet && inst.loadedSheet.id));
        assert(inst.sheetId === PREVIOUS.id, "Budget is the save target; got " + inst.sheetId);
        assert(app.ctx.__LOADED_SHEET && app.ctx.__LOADED_SHEET.id === PREVIOUS.id, "Budget stays the window document");
        assert(app.grid.cells.get("A1") && app.grid.cells.get("A1").v === "keep me", "Budget's cell is rendered");
        var box = errorBox(app.host);
        assert(box, "B's genuine failure is visible");
        assert(box.getAttribute("role") === "alert", "the failure is announced");
        var retry = buttonIn(box);
        assert(retry, "B's failure offers a Retry button");
        retry.click();
        assert(app.calls.length === 3, "Retry issued one read; calls=" + app.calls.length);
        assert(app.calls[2].indexOf("id=B") >= 0, "Retry targets B, the request that failed; got " + app.calls[2]);
    });
});

h.finish();
