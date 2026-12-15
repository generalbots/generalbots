#!/usr/bin/env node
"use strict";

/*
 * #3788 — a pivot started on the second worksheet read the first worksheet.
 *
 * The workbook has the same headers on both tabs and different values: Plan
 * sums to 60, Actual to 600. This runs the shipped sh
 * `sheet/js/modules-sheet-advanced/22_panels.js` in a tiny DOM/VM and drives
 * the real dialog (`GBSheetPivotOpen` -> form submit -> fetch):
 *   1. opening Pivot on Actual (index 1) sends worksheet_index 1,
 *      worksheet_name "Actual" and sheet_id of the workbook, and the rendered
 *      total comes from Actual (600), not Plan (60);
 *   2. switching to Plan after the dialog opened cannot retarget the request
 *      or the in-flight response — it still reads Actual;
 *   3. a dialog opened while Plan is active binds index 0 (it is not stuck);
 *   4. submitting after the workbook was replaced refuses instead of pivoting
 *      a stale source (no request is issued);
 *   5. a worksheet removed/renamed under the dialog is refused as stale;
 *   6. without a window instance the active tab still comes from the sheet
 *      core index, never from a guessed worksheet 0;
 *   7. with no tab signal at all the dialog refuses instead of pivoting the
 *      first worksheet.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3788_pivot_sheet_binding_offline.js
 */

var assert = require("assert");
var path = require("path");

var mini = require("../../../tests/lib/mini_dom.js");
var MiniNode = mini.MiniNode;
var h = require("./shared_ui_harness");

var passed = 0;

function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 30); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function deferred() {
    var resolve;
    var promise = new Promise(function (done) { resolve = done; });
    return { promise: promise, resolve: resolve };
}

// `form.elements` is not part of the mini DOM; the shipped dialog reads
// `form.elements.source_range` by name, so expose named controls like a form.
if (!Object.getOwnPropertyDescriptor(MiniNode.prototype, "elements")) {
    Object.defineProperty(MiniNode.prototype, "elements", {
        configurable: true,
        get: function () {
            var elements = Object.create(null);
            (function walk(node) {
                node.children.forEach(function (child) {
                    if (child.nodeType !== 1) return;
                    var name = child.getAttribute("name");
                    if (name) elements[name] = child;
                    walk(child);
                });
            })(this);
            return elements;
        },
    });
}

function cells(rows) {
    var data = {};
    rows.forEach(function (row, r) {
        row.forEach(function (value, c) {
            data[r + "," + c] = { v: value };
        });
    });
    return data;
}

var PLAN = {
    name: "Plan",
    data: cells([
        ["Category", "Region", "Amount"],
        ["All", "East", 10],
        ["All", "East", 20],
        ["All", "East", 30],
    ]),
};

var ACTUAL = {
    name: "Actual",
    data: cells([
        ["Category", "Region", "Amount"],
        ["All", "East", 100],
        ["All", "East", 200],
        ["All", "East", 300],
    ]),
};

function makeBook(id, name, worksheets) {
    return { id: id, name: name, worksheets: worksheets };
}

var BOOK = makeBook("book-budget", "Budget", [PLAN, ACTUAL]);
var OTHER = makeBook("book-other", "Other", [
    { name: "Sheet1", data: cells([["Category", "Region", "Amount"], ["All", "East", 7]]) },
]);

// Mirrors handle_pivot's contract for this fixture: one group, SUM(Amount).
function pivotResult(book, worksheetIndex) {
    var worksheet = book && book.worksheets ? book.worksheets[worksheetIndex] : null;
    assert.ok(worksheet, "mock server has worksheet " + worksheetIndex);
    var total = 0;
    for (var r = 1; r <= 3; r += 1) {
        if (!worksheet.data[r + ",2"]) break;
        total += Number(worksheet.data[r + ",2"].v);
    }
    var cellsOut = {};
    cellsOut["All\u0000East\u00000"] = total;
    return {
        rowKeys: ["All"],
        colKeys: ["East"],
        cells: cellsOut,
        rowTotals: { All: total },
        colTotals: { East: total },
        grandTotal: total,
    };
}

function boot() {
    var doc = mini.createDocument();
    var sandbox = h.makeSandbox(doc);
    var raw = sandbox.raw;

    var state = {
        requests: [],
        pending: [],
        notices: [],
        books: {},
        instance: null,
    };
    state.books[BOOK.id] = BOOK;
    state.books[OTHER.id] = OTHER;

    state.instance = {
        windowId: "sheet-1",
        loadedSheet: BOOK,
        sheetId: BOOK.id,
        worksheetIndex: 1,
    };

    raw.__LOADED_SHEET = BOOK;
    raw.__SHEET_INITIAL_ID = BOOK.id;
    raw.sessionStorage = {
        getItem: function () {
            return null;
        },
        setItem: function () {},
    };
    raw.SheetDefaults = {
        WORKSHEET_INDEX: 1,
        getActiveSheetInstance: function () {
            return state.instance;
        },
    };
    raw.sheetNotify = function (message) {
        state.notices.push(message);
    };
    raw.i18n = {
        formatNumber: function (value) {
            return String(value);
        },
    };
    raw.fetch = function (url, options) {
        var body = JSON.parse(options.body || "{}");
        state.requests.push({ url: String(url), body: body });
        var wait = deferred();
        state.pending.push({
            body: body,
            resolve: function () {
                var book = state.books[body.sheet_id];
                var worksheet = book && book.worksheets ? book.worksheets[body.worksheet_index] : null;
                assert.ok(worksheet, "the request targets an existing worksheet");
                if (body.worksheet_name) {
                    assert.strictEqual(body.worksheet_name, worksheet.name, "source name matches its index");
                }
                var result = pivotResult(book, body.worksheet_index);
                wait.resolve({
                    ok: true,
                    status: 200,
                    json: function () {
                        return Promise.resolve({ result: result });
                    },
                });
            },
        });
        return wait.promise;
    };

    h.load("sheet/js/modules-sheet-advanced/22_panels.js", sandbox);

    function setActive(index) {
        state.instance.worksheetIndex = index;
        raw.SheetDefaults.WORKSHEET_INDEX = index;
    }

    function setWorkbook(book, index) {
        state.instance.loadedSheet = book;
        state.instance.sheetId = book.id;
        raw.__LOADED_SHEET = book;
        raw.__SHEET_INITIAL_ID = book.id;
        setActive(index || 0);
    }

    function open() {
        raw.GBSheetPivotOpen();
        var modal = doc.getElementById("pivot-modal");
        assert.ok(modal, "pivot dialog opened");
        var form = modal.querySelector("#pivot-form");
        assert.ok(form, "pivot form exists");
        form.elements.source_range.value = "A1:C4";
        form.elements.rows.value = "Category";
        form.elements.cols.value = "Region";
        form.elements.value_field.value = "Amount";
        form.elements.agg.value = "SUM";
        return modal;
    }

    function submit(modal) {
        var form = modal.querySelector("#pivot-form");
        form.dispatchEvent({
            type: "submit",
            preventDefault: function () {},
            stopPropagation: function () {},
        });
    }

    function resolveNext() {
        var next = state.pending.shift();
        assert.ok(next, "a pivot request is pending");
        next.resolve();
        return settle();
    }

    function resultText(modal) {
        var box = modal.querySelector("#pivot-result");
        return box ? String(box.textContent) : "";
    }

    return {
        doc: doc,
        raw: raw,
        state: state,
        open: open,
        submit: submit,
        setActive: setActive,
        setWorkbook: setWorkbook,
        resolveNext: resolveNext,
        resultText: resultText,
        setInstance: function (instance) {
            raw.SheetDefaults.getActiveSheetInstance = function () { return instance; };
        },
        sourceLabel: function (modal) {
            var node = modal.querySelector("#pivot-source");
            return node ? String(node.textContent) : "";
        },
    };
}

function without(value, keep) {
    return String(value).split(keep).join("");
}

h.test("a pivot opened on Actual reads Actual, not the first worksheet", function () {
    var app = boot();
    var modal = app.open();
    check(app.sourceLabel(modal).indexOf("Actual") >= 0, "source label names Actual");
    app.submit(modal);
    check(app.state.requests.length === 1, "one pivot request was issued");
    var body = app.state.requests[0].body;
    check(app.state.requests[0].url === "/api/sheet/pivot", "posts to the pivot endpoint");
    check(body.sheet_id === BOOK.id, "request carries the workbook id; got " + body.sheet_id);
    check(body.worksheet_index === 1, "request carries worksheet_index 1; got " + body.worksheet_index);
    check(body.worksheet_name === "Actual", "request carries the source name; got " + body.worksheet_name);
    check(body.source_range === "A1:C4", "request keeps the typed range");
    return app.resolveNext().then(function () {
        var text = app.resultText(modal);
        check(text.indexOf("600") >= 0, "renders Actual's 600; got " + text);
        check(without(text, "600").indexOf("60") < 0, "does not render Plan's 60; got " + text);
    });
});

h.test("switching back to Plan cannot retarget an in-flight pivot", function () {
    var app = boot();
    var modal = app.open();
    app.submit(modal);
    // The user clicks the Plan tab while the Actual request is still in flight.
    app.setActive(0);
    return app.resolveNext().then(function () {
        var text = app.resultText(modal);
        check(app.state.requests.length === 1, "still one request");
        check(app.state.requests[0].body.worksheet_index === 1, "request stayed on Actual");
        check(text.indexOf("600") >= 0, "in-flight result still shows Actual's 600; got " + text);
        check(without(text, "600").indexOf("60") < 0, "Plan's 60 did not leak in; got " + text);
    });
});

h.test("a dialog opened on Plan binds worksheet_index 0", function () {
    var app = boot();
    app.setActive(0);
    var modal = app.open();
    check(app.sourceLabel(modal).indexOf("Plan") >= 0, "source label names Plan");
    app.submit(modal);
    check(app.state.requests[0].body.worksheet_index === 0, "binds index 0 when Plan is active");
    return app.resolveNext().then(function () {
        var text = app.resultText(modal);
        check(text.indexOf("60") >= 0, "renders Plan's 60; got " + text);
        check(text.indexOf("600") < 0, "Actual's 600 is not shown; got " + text);
    });
});

h.test("a stale dialog cannot run after the workbook was replaced", function () {
    var app = boot();
    var modal = app.open();
    app.setWorkbook(OTHER, 0);
    app.submit(modal);
    check(app.state.requests.length === 0, "stale dialog issues no pivot request");
    var text = app.resultText(modal);
    check(text.indexOf("another worksheet") >= 0, "explains the source changed; got " + text);
});

h.test("a removed or renamed source worksheet is refused", function () {
    var app = boot();
    var modal = app.open();
    // Rename the tab under the open dialog: the index still resolves, but it
    // is no longer the worksheet the user chose.
    BOOK.worksheets[1].name = "Actual revised";
    try {
        app.submit(modal);
        check(app.state.requests.length === 0, "renamed source issues no pivot request");
        check(
            app.resultText(modal).indexOf("another worksheet") >= 0,
            "renamed source is reported as stale"
        );
    } finally {
        BOOK.worksheets[1].name = "Actual";
    }
});

h.test("without a window instance the sheet core index selects the tab", function () {
    var app = boot();
    app.setInstance(null);
    app.raw.SheetCore = {
        wsIndex: function () {
            return 1;
        },
    };
    var modal = app.open();
    check(app.sourceLabel(modal).indexOf("Actual") >= 0, "source label names Actual");
    app.submit(modal);
    check(app.state.requests.length === 1, "one pivot request was issued");
    check(app.state.requests[0].body.worksheet_index === 1, "core index 1 is bound, not worksheet 0");
    check(app.state.requests[0].body.worksheet_name === "Actual", "request names Actual");
    return app.resolveNext().then(function () {
        check(app.resultText(modal).indexOf("600") >= 0, "renders Actual's 600");
    });
});

h.test("no tab signal refuses instead of pivoting the first worksheet", function () {
    var app = boot();
    app.setInstance(null);
    app.raw.SheetCore = null;
    app.raw.GBSheetPivotOpen();
    check(!app.doc.getElementById("pivot-modal"), "no dialog is opened without a source");
    check(app.state.requests.length === 0, "no pivot request was issued");
    check(
        app.state.notices.some(function (text) { return String(text).indexOf("spreadsheet") >= 0; }),
        "the refusal explains that a spreadsheet is not loaded"
    );
});

h.finish();
