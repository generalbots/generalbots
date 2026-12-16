#!/usr/bin/env node
"use strict";

/*
 * #3789 (P0) — pivot totals added subgroup averages, minima and maxima.
 *
 * The seven rows from the issue form four groups. Only SUM and COUNT are
 * additive; AVG, MIN and MAX must be recomputed from the source rows because
 * the groups have different sizes. This runs the shipped pivot dialog
 * (`sheet/js/modules-sheet-advanced/22_panels.js`) in a tiny DOM/VM against a
 * row-based oracle and asserts, for every aggregation:
 *   - the oracle's seven-row totals (cell, row A/B, East/West, grand);
 *   - the row, column and grand total the dialog actually renders;
 *   - the handler feeds every observation to the new accumulator module
 *     instead of adding finalized cells.
 *
 * The Rust side is not compiled here (no cargo/rustc): the source contract
 * fails if the handler returns to adding finalized cells, while the numeric
 * checks drive the shipped dialog and an independent row-based oracle.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3789_pivot_totals_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");

var mini = require("../../../tests/lib/mini_dom.js");
var MiniNode = mini.MiniNode;
var h = require("./shared_ui_harness");

var ROOT = path.resolve(__dirname, "../../../..");
var passed = 0;

function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}

function close(actual, expected, label) {
    check(
        typeof actual === "number" && Math.abs(actual - expected) < 1e-9,
        label + ": expected " + expected + ", got " + actual
    );
}

function deepEqual(actual, expected, label) {
    check(
        JSON.stringify(actual) === JSON.stringify(expected),
        label + ": " + JSON.stringify(actual)
    );
}

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

// `form.elements` is not part of the mini DOM; the shipped dialog reads its
// controls by name, so expose named controls like a browser form.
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

/* The seven-row fixture from #3789. */
var ROWS = [
    { category: "A", region: "East", amount: 10 },
    { category: "A", region: "East", amount: 20 },
    { category: "A", region: "West", amount: 90 },
    { category: "B", region: "East", amount: 50 },
    { category: "B", region: "West", amount: 100 },
    { category: "B", region: "West", amount: 200 },
    { category: "B", region: "West", amount: 300 },
];

var EXPECTED = {
    SUM: { rowA: 120, rowB: 650, east: 80, west: 690, grand: 770, cells: [30, 90, 50, 600] },
    COUNT: { rowA: 3, rowB: 4, east: 3, west: 4, grand: 7, cells: [2, 1, 1, 3] },
    AVG: { rowA: 40, rowB: 162.5, east: 80 / 3, west: 172.5, grand: 110, cells: [15, 90, 50, 200] },
    MIN: { rowA: 10, rowB: 50, east: 10, west: 90, grand: 10, cells: [10, 90, 50, 100] },
    MAX: { rowA: 90, rowB: 300, east: 50, west: 300, grand: 300, cells: [20, 90, 50, 300] },
};

function aggregate(numbers, agg) {
    if (agg === "SUM") return numbers.reduce(function (a, b) { return a + b; }, 0);
    if (agg === "COUNT") return numbers.length;
    if (agg === "AVG" || agg === "AVERAGE" || agg === "MEAN") {
        return numbers.reduce(function (a, b) { return a + b; }, 0) / numbers.length;
    }
    if (agg === "MIN") return Math.min.apply(null, numbers);
    if (agg === "MAX") return Math.max.apply(null, numbers);
    throw new Error("unsupported aggregation " + agg);
}

/*
 * Independent row-based oracle: every source row contributes once to its cell,
 * row, column and grand bucket, exactly what the server must do. This is not
 * derived from finalized cell values.
 */
function pivotResult(agg) {
    var cells = {};
    var rows = {};
    var cols = {};
    var all = [];
    var rowKeys = [];
    var colKeys = [];

    ROWS.forEach(function (row) {
        if (rowKeys.indexOf(row.category) < 0) rowKeys.push(row.category);
        if (colKeys.indexOf(row.region) < 0) colKeys.push(row.region);
        var cellKey = row.category + "\u0000" + row.region;
        (cells[cellKey] = cells[cellKey] || []).push(row.amount);
        (rows[row.category] = rows[row.category] || []).push(row.amount);
        (cols[row.region] = cols[row.region] || []).push(row.amount);
        all.push(row.amount);
    });

    rowKeys.sort();
    colKeys.sort();
    var outCells = {};
    Object.keys(cells).forEach(function (key) {
        outCells[key + "\u00000"] = aggregate(cells[key], agg);
    });
    var outRows = {};
    rowKeys.forEach(function (key) { outRows[key] = aggregate(rows[key], agg); });
    var outCols = {};
    colKeys.forEach(function (key) { outCols[key] = aggregate(cols[key], agg); });

    return {
        rowKeys: rowKeys,
        colKeys: colKeys,
        cells: outCells,
        rowTotals: outRows,
        colTotals: outCols,
        grandTotal: aggregate(all, agg),
    };
}

function book() {
    var data = {};
    [["Category", "Region", "Amount"]].concat(
        ROWS.map(function (row) { return [row.category, row.region, row.amount]; })
    ).forEach(function (row, r) {
        row.forEach(function (value, c) {
            data[r + "," + c] = { v: value };
        });
    });
    return { id: "book-3789", name: "Seven rows", worksheets: [{ name: "Data", data: data }] };
}

function boot() {
    var document = mini.createDocument();
    var sandbox = h.makeSandbox(document);
    var raw = sandbox.raw;
    var state = { requests: [], books: {}, instance: null, result: null };
    var sheet = book();
    state.books[sheet.id] = sheet;

    state.instance = {
        windowId: "sheet-3789",
        loadedSheet: sheet,
        sheetId: sheet.id,
        worksheetIndex: 0,
    };
    raw.__LOADED_SHEET = sheet;
    raw.__SHEET_INITIAL_ID = sheet.id;
    raw.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
    raw.SheetDefaults = {
        WORKSHEET_INDEX: 0,
        getActiveSheetInstance: function () { return state.instance; },
    };
    raw.i18n = { formatNumber: function (value) { return String(value); } };
    raw.sheetNotify = function () {};
    raw.fetch = function (url, options) {
        var body = JSON.parse((options && options.body) || "{}");
        state.requests.push({ url: String(url), body: body });
        var agg = (body.values && body.values[0] && body.values[0].agg) || "SUM";
        var result = state.result || pivotResult(agg);
        return Promise.resolve({
            ok: true,
            status: 200,
            json: function () { return Promise.resolve({ result: result }); },
        });
    };

    h.load("sheet/js/modules-sheet-advanced/22_panels.js", sandbox);

    function modal() {
        raw.GBSheetPivotOpen();
        var element = document.getElementById("pivot-modal");
        check(!!element, "pivot dialog opened");
        var form = element.querySelector("#pivot-form");
        check(!!form, "pivot form exists");
        form.elements.source_range.value = "A1:C8";
        form.elements.rows.value = "Category";
        form.elements.cols.value = "Region";
        form.elements.value_field.value = "Amount";
        return element;
    }

    function run(element, agg) {
        var form = element.querySelector("#pivot-form");
        form.elements.agg.value = agg;
        form.dispatchEvent({
            type: "submit",
            preventDefault: function () {},
            stopPropagation: function () {},
        });
        return settle().then(function () { return settle(); });
    }

    function totals(element) {
        var box = element.querySelector("#pivot-result");
        check(!!box, "pivot result region exists");
        var table = box.querySelector("table");
        check(!!table, "pivot table rendered");
        var rows = table.children.filter(function (node) {
            return node.nodeType === 1 && node.tagName === "TR";
        });
        check(rows.length === 4, "header, A, B and total rows rendered; got " + rows.length);
        var header = rows[0].children.filter(function (node) { return node.nodeType === 1; });
        var rowA = rows[1].children.filter(function (node) { return node.nodeType === 1; });
        var rowB = rows[2].children.filter(function (node) { return node.nodeType === 1; });
        var total = rows[3].children.filter(function (node) { return node.nodeType === 1; });
        deepEqual(
            header.map(function (cell) { return cell.textContent; }),
            ["Amount", "East", "West", "Total"],
            "header"
        );
        return {
            cells: [
                Number(rowA[1].textContent),
                Number(rowA[2].textContent),
                Number(rowB[1].textContent),
                Number(rowB[2].textContent),
            ],
            rowA: Number(rowA[3].textContent),
            rowB: Number(rowB[3].textContent),
            east: Number(total[1].textContent),
            west: Number(total[2].textContent),
            grand: Number(total[3].textContent),
        };
    }

    return { modal: modal, run: run, totals: totals, state: state };
}

function verifyOracle() {
    Object.keys(EXPECTED).forEach(function (agg) {
        var result = pivotResult(agg);
        var expected = EXPECTED[agg];
        close(result.grandTotal, expected.grand, agg + " oracle grand");
        close(result.rowTotals.A, expected.rowA, agg + " oracle row A");
        close(result.rowTotals.B, expected.rowB, agg + " oracle row B");
        close(result.colTotals.East, expected.east, agg + " oracle East");
        close(result.colTotals.West, expected.west, agg + " oracle West");
        deepEqual(
            [
                result.cells["A\u0000East\u00000"],
                result.cells["A\u0000West\u00000"],
                result.cells["B\u0000East\u00000"],
                result.cells["B\u0000West\u00000"],
            ].map(function (value) { return Math.round(value * 1e9) / 1e9; }),
            expected.cells.map(function (value) { return Math.round(value * 1e9) / 1e9; }),
            agg + " oracle cells"
        );
    });
}

function verifyDialog(agg) {
    var app = boot();
    var element = app.modal();
    return app.run(element, agg).then(function () {
        check(app.state.requests.length === 1, agg + ": one pivot request");
        var body = app.state.requests[0].body;
        check(body.values[0].agg === agg, agg + ": request keeps the aggregation");
        check(body.source_range === "A1:C8", agg + ": request keeps the seven-row range");
        var actual = app.totals(element);
        var expected = EXPECTED[agg];
        close(actual.rowA, expected.rowA, agg + " rendered row A total");
        close(actual.rowB, expected.rowB, agg + " rendered row B total");
        close(actual.east, expected.east, agg + " rendered East total");
        close(actual.west, expected.west, agg + " rendered West total");
        close(actual.grand, expected.grand, agg + " rendered grand total");
        expected.cells.forEach(function (value, index) {
            close(actual.cells[index], value, agg + " rendered cell " + index);
        });
    });
}

h.test("the seven-row oracle matches every metric in the issue", function () {
    verifyOracle();
});

h.test("SUM renders additive row, column and grand totals", function () {
    return verifyDialog("SUM");
});

h.test("COUNT renders additive row, column and grand totals", function () {
    return verifyDialog("COUNT");
});

h.test("AVG recomputes from source rows instead of adding cell averages", function () {
    return verifyDialog("AVG");
});

h.test("MIN recomputes from source rows instead of adding cell minima", function () {
    return verifyDialog("MIN");
});

h.test("MAX recomputes from source rows instead of adding cell maxima", function () {
    return verifyDialog("MAX");
});

h.test("the handler feeds observations to the accumulator, not finalized cells", function () {
    var handler = fs.readFileSync(
        path.join(ROOT, "botserver/crates/botsheet/src/handlers/pivot/mod.rs"),
        "utf8"
    );
    var aggregateSource = fs.readFileSync(
        path.join(ROOT, "botserver/crates/botsheet/src/handlers/pivot/aggregate.rs"),
        "utf8"
    );
    check(handler.indexOf("aggregator.observe(") >= 0, "handler observes each source row");
    check(handler.indexOf("aggregator.finish(") >= 0, "handler finalizes per level");
    check(handler.indexOf("grand_total +=") < 0, "handler no longer adds finalized totals");
    check(
        aggregateSource.indexOf("Aggregation::Average => Some(self.sum / self.count as f64)") >= 0,
        "AVG divides the source sum by the source count"
    );
    check(
        aggregateSource.indexOf("Aggregation::Min => Some(self.min)") >= 0,
        "MIN comes from the source rows"
    );
    check(
        aggregateSource.indexOf("Aggregation::Max => Some(self.max)") >= 0,
        "MAX comes from the source rows"
    );
});

h.test("#4213 row-only pivot preview uses the row field and counts text IDs once", function () {
    var app = boot();
    var element = app.modal();
    app.state.result = {
        rowKeys: ["East", "West"],
        colKeys: [],
        rowFields: ["Region"],
        colFields: [],
        rowLabel: "Region",
        values: [{ field: "OrderID", agg: "COUNT" }],
        cells: {
            "East\u0000\u00000": 2,
            "West\u0000\u00000": 1,
        },
        rowTotals: { East: 2, West: 1 },
        colTotals: {},
        grandTotal: 3,
    };
    return app.run(element, "COUNT").then(function () {
        var box = element.querySelector("#pivot-result");
        var table = box.querySelector("table");
        check(!!table, "row-only pivot table rendered");
        var rows = table.children.filter(function (node) {
            return node.nodeType === 1 && node.tagName === "TR";
        });
        check(rows.length === 4, "header, East, West and total rows rendered; got " + rows.length);
        var cellsOf = function (index) {
            return rows[index].children.filter(function (node) { return node.nodeType === 1; });
        };
        deepEqual(
            cellsOf(0).map(function (cell) { return cell.textContent; }),
            ["Region", "OrderID (COUNT)"],
            "row-only header has one labelled measure column and no blank duplicate"
        );
        deepEqual(
            cellsOf(1).map(function (cell) { return cell.textContent; }),
            ["East", "2"],
            "East count"
        );
        deepEqual(
            cellsOf(2).map(function (cell) { return cell.textContent; }),
            ["West", "1"],
            "West count"
        );
        deepEqual(
            cellsOf(3).map(function (cell) { return cell.textContent; }),
            ["Total", "3"],
            "grand count"
        );
        check(box.innerHTML.indexOf("(blank)") < 0, "unassigned column axis has no blank member");
    });
});

h.test("a measured zero renders 0 and an empty numeric group renders blank", function () {
    var app = boot();
    var element = app.modal();
    // Rows with no numeric value must not be shown as a measured zero.
    app.state.result = {
        rowKeys: ["A", "B"],
        colKeys: ["East", "West"],
        cells: {
            "A\u0000East\u00000": 0,
            "A\u0000West\u00000": null,
        },
        rowTotals: { A: null, B: 0 },
        colTotals: { East: null, West: 0 },
        grandTotal: null,
    };
    return app.run(element, "SUM").then(function () {
        var box = element.querySelector("#pivot-result");
        var table = box.querySelector("table");
        check(!!table, "empty-group table rendered");
        var rows = table.children.filter(function (node) {
            return node.nodeType === 1 && node.tagName === "TR";
        });
        var cellsOf = function (index) {
            return rows[index].children.filter(function (node) { return node.nodeType === 1; });
        };
        check(cellsOf(1)[1].textContent === "0", "measured zero cell renders 0");
        check(cellsOf(1)[2].textContent === "", "empty numeric cell renders blank");
        check(cellsOf(1)[3].textContent === "", "empty row total renders blank, not 0");
        check(cellsOf(2)[3].textContent === "0", "measured zero row total renders 0");
        check(cellsOf(3)[1].textContent === "", "empty column total renders blank, not 0");
        check(cellsOf(3)[2].textContent === "0", "measured zero column total renders 0");
        check(cellsOf(3)[3].textContent === "", "empty grand total renders blank, not 0");
    });
});

h.finish();
