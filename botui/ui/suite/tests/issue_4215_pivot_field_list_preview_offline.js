#!/usr/bin/env node
"use strict";

/*
 * #4215 — field-list pivot dialog, filters and bounded live preview.
 * Offline only: no server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4215_pivot_field_list_preview_offline.js
 */

var assert = require("assert");
var mini = require("../../../tests/lib/mini_dom.js");
var h = require("./shared_ui_harness");

var passed = 0;
function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}
function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 30); i += 1) promise = promise.then(function () {});
    return promise;
}
function cells(rows) {
    var data = {};
    rows.forEach(function (row, r) {
        row.forEach(function (value, c) { data[r + "," + c] = { value: value }; });
    });
    return data;
}
function loadPivot(sandbox) {
    [
        "22a_pivot_fields.js",
        "22a2_pivot_estimate.js",
        "22b_pivot_engine.js",
        "22c_pivot_shell.js",
        "22c2_pivot_preview.js",
        "22c_pivot_dialog.js",
        "22d_pivot_saved.js",
        "22d2_pivot_commit.js",
        "22e_pivot_saved_ui.js",
    ].forEach(function (name) {
        h.load("sheet/js/modules-sheet-advanced/" + name, sandbox);
    });
}
function sharedRows() {
    return [
        ["Region", "Sales", "Cost", "OrderID"],
        ["East", -40, 5, "X1"],
        ["West", 80, 12, "X2"],
        ["East", 50, 4, "X3"],
    ];
}
function boot(ws, selection) {
    var doc = mini.createDocument();
    var sandbox = h.makeSandbox(doc);
    var raw = sandbox.raw;
    var book = { id: "book-4215", name: "Book", version: 4, worksheets: [ws] };
    var state = { requests: [], notices: [], book: book, selection: selection || null };
    raw.__LOADED_SHEET = book;
    raw.__SHEET_INITIAL_ID = book.id;
    raw.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
    raw.SheetDefaults = {
        WORKSHEET_INDEX: 0,
        getActiveSheetInstance: function () {
            return { loadedSheet: book, sheetId: book.id, worksheetIndex: 0 };
        },
    };
    raw.SheetAdvanced = { getSelection: function () { return state.selection; } };
    raw.sheetNotify = function (message, error) { state.notices.push({ message: String(message), error: !!error }); };
    var store = {};
    raw.localStorage = {
        getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
        setItem: function (key, value) { store[key] = String(value); },
        removeItem: function (key) { delete store[key]; },
    };
    raw.fetch = function (url, options) {
        state.requests.push({ url: String(url), body: options && options.body ? JSON.parse(options.body) : null });
        return Promise.resolve({
            ok: true, status: 200,
            json: function () { return Promise.resolve({ result: {} }); },
        });
    };
    loadPivot(sandbox);
    return { doc: doc, raw: raw, state: state, book: book };
}
function moveField(app, modal, name, area) {
    var ws = app.raw.__LOADED_SHEET.worksheets[0];
    var bounds = app.raw.SheetPivotFields.parseRange("A1:D4");
    var fields = app.raw.SheetPivotFields.extractFields(ws, bounds);
    var id = null;
    fields.forEach(function (item) { if (item.name === name) id = item.id; });
    var sel = modal.querySelector('[data-pivot-move-field="' + id + '"]');
    assert.ok(sel, "move menu for " + name + " exists");
    sel.value = area;
    sel.dispatchEvent({ type: "change", target: sel });
    return settle();
}
function assignByName(app, modal, field, area) {
    var ws = app.raw.__LOADED_SHEET.worksheets[0];
    var bounds = app.raw.SheetPivotFields.parseRange("A1:D4");
    var fields = app.raw.SheetPivotFields.extractFields(ws, bounds);
    var id = null;
    fields.forEach(function (item) { if (item.name === field) id = item.id; });
    var sel = modal.querySelector('[data-pivot-move-field="' + id + '"]');
    assert.ok(sel, "field " + field + " exists in the list");
    sel.value = area;
    sel.dispatchEvent({ type: "change", target: sel });
    return settle();
}

h.test("duplicate, comma, empty and localized headers keep stable distinct IDs", function () {
    var ws = {
        name: "Headers",
        data: cells([
            ["City, State", "Montant", "Montant", ""],
            ["Paris, FR", 10, 20, "x"],
            ["Lyon, FR", 30, 40, "y"],
        ]),
    };
    var app = boot(ws);
    var range = app.raw.SheetPivotFields.parseRange("A1:D3");
    var fields = app.raw.SheetPivotFields.extractFields(ws, range);
    check(fields.length === 4, "one field per column");
    check(fields[0].name === "City, State", "commas inside a header are not split");
    check(fields[0].id === "col:0" && fields[1].id === "col:1", "IDs are stable column tokens");
    check(fields[1].name === "Montant" && fields[2].name === "Montant" &&
        fields[1].displayName !== fields[2].displayName, "duplicate headers stay distinct in the UI");
    check(fields[0].type === "text" && fields[1].type === "number", "type indicators are inferred");
    check(fields[3].blankHeader && fields[3].id === "col:3", "empty header still has a stable ID");
    var def = app.raw.SheetPivotModel.normalizeDefinition({
        rows: ["City, State"],
        values: [{ field: "Montant", agg: "SUM" }],
    }, fields);
    check(def.rows[0].field === "City, State" && def.rows[0].fieldId === "col:0",
        "string definitions resolve to stable field IDs");
});

h.test("adjacent data region and named tables are inferred instead of A1:C10", function () {
    var ws = {
        name: "Data",
        data: cells([
            ["Region", "Sales"],
            ["East", 10],
            ["West", 20],
        ]),
    };
    var app = boot(ws, { startRow: 18, startCol: 6, endRow: 18, endCol: 6 });
    var inferred = app.raw.SheetPivotFields.inferRange(ws);
    check(inferred.range === "A1:B3", "single empty-cell selection infers the surrounding region; got " + inferred.range);
    ws.tables = [{ name: "SalesTable", start_row: 0, start_col: 0, end_row: 2, end_col: 1 }];
    var table = app.raw.SheetPivotFields.inferRange(ws, { startRow: 0, startCol: 0, endRow: 0, endCol: 0 });
    check(table.kind === "table" && table.name === "SalesTable" && table.range === "A1:B3",
        "named table is inferred and named");
});

h.test("changing the source range preserves valid fields and explains invalidated fields", function () {
    var ws = { name: "Data", data: cells(sharedRows()) };
    var app = boot(ws);
    var fields = app.raw.SheetPivotFields.extractFields(ws, app.raw.SheetPivotFields.parseRange("A1:D4"));
    var rec = app.raw.SheetPivotFields.reconcile({
        rows: [{ field: "Region" }],
        values: [{ field: "Sales", agg: "SUM" }, { field: "Cost", agg: "AVG" }],
        filters: [{ field: "OrderID", operator: "include", values: ["X1"] }],
    }, fields);
    check(rec.definition.rows[0].fieldId === "col:0", "valid row field keeps its stable ID");
    check(rec.definition.values[0].fieldId === "col:1", "valid value field becomes a stable ref");
    check(rec.definition.values.length === 2, "both values remain when both headers exist");
    check(rec.definition.filters[0].fieldId === "col:3", "filter field resolves to a stable ID");
    var trimmed = app.raw.SheetPivotFields.extractFields(ws, app.raw.SheetPivotFields.parseRange("A1:B4"));
    var recTrim = app.raw.SheetPivotFields.reconcile(rec.definition, trimmed);
    check(recTrim.definition.rows.length === 1 && recTrim.definition.values.length === 1,
        "still-valid fields survive a narrower range");
    check(recTrim.invalidated.length === 2, "removed fields are reported as invalidated");
    check(recTrim.invalidated.some(function (item) { return item.label === "Cost" && /no longer/.test(item.reason); }),
        "invalidated field names the reason");
});

h.test("a filter affects SUM and COUNT including every displayed total", function () {
    var ws = { name: "Data", data: cells(sharedRows()) };
    var app = boot(ws);
    var range = app.raw.SheetPivotFields.parseRange("A1:D4");
    var result = app.raw.SheetPivotModel.computeSync(ws, range, {
        rows: [{ field: "Region" }],
        values: [
            { field: "Sales", agg: "SUM" },
            { field: "OrderID", agg: "COUNT" },
        ],
        filters: [{ field: "Region", operator: "exclude", values: ["West"] }],
    });
    check(result.ok, "filtered preview computes");
    check(JSON.stringify(result.rowKeys) === JSON.stringify(["East"]), "West filtered out");
    check(result.rowTotalValues.East[0] === 10, "East SUM is 10 after filter; got " + result.rowTotalValues.East[0]);
    check(result.rowTotalValues.East[1] === 2, "East COUNT keeps text IDs; got " + result.rowTotalValues.East[1]);
    check(result.colTotalValues[""][0] === 10 && result.colTotalValues[""][1] === 2,
        "column totals also use the filter");
    check(result.grandValues[0] === 10 && result.grandValues[1] === 2,
        "grand totals also use the filter");
});

h.test("500-record diagonal stays sparse, warns, and previews with complete totals", function () {
    var rows = [["Row", "Col", "Amount"]];
    for (var i = 0; i < 500; i += 1) rows.push(["K" + i, "C" + i, i + 1]);
    var ws = { name: "Large", data: cells(rows) };
    var app = boot(ws, { startRow: 0, startCol: 0, endRow: 500, endCol: 2 });
    var range = app.raw.SheetPivotFields.parseRange("A1:C501");
    var result = app.raw.SheetPivotModel.computeSync(ws, range, {
        rows: [{ field: "Row" }],
        cols: [{ field: "Col" }],
        values: [{ field: "Amount", agg: "SUM" }],
    });
    check(result.ok, "500x500 diagonal preview computes");
    check(result.estimate && result.estimate.level === "warn", "large matrix is estimated and warns");
    check(result.estimate.possibleCells === 250000, "estimate reports 250,000 possible cells");
    check(result.rowKeys.length === 500 && result.colKeys.length === 500, "500 row and column keys");
    check(Object.keys(result.cells).length === 500, "only the 500 occupied cells are stored");
    check(result.grandValues[0] === 125250, "complete grand total covers all 500 records");
    return settle().then(function () {});
});

h.test("dialog uses a field list, search, collapse, drag/drop and non-destructive preview", function () {
    var ws = { name: "Data", data: cells(sharedRows()) };
    var app = boot(ws, { startRow: 0, startCol: 0, endRow: 3, endCol: 3 });
    var modal = app.raw.GBSheetPivotOpen();
    check(!!modal, "dialog opens");
    check(!!modal.querySelector("#pivot-field-list"), "field list exists");
    check(!modal.querySelector('input[name="rows"]') && !modal.querySelector('input[name="value_field"]'),
        "typed comma header inputs were replaced");
    check(modal.querySelector('[name="source_range"]').value === "A1:D4",
        "selected range is carried into the dialog");
    var listItems = modal.querySelectorAll("[data-pivot-field-id]");
    check(listItems.length === 4, "four fields are listed");
    check(modal.querySelector('[data-pivot-zone="rows"]') && modal.querySelector('[data-pivot-zone="cols"]') &&
        modal.querySelector('[data-pivot-zone="values"]') && modal.querySelector('[data-pivot-zone="filters"]'),
        "Rows, Columns, Values and Filters areas exist");
    var search = modal.querySelector("[data-pivot-search]");
    search.value = "sal";
    search.dispatchEvent({ type: "input", target: search });
    check(modal.querySelectorAll("[data-pivot-field-id]").length === 1, "field search filters the list");
    search.value = "";
    search.dispatchEvent({ type: "input", target: search });
    var toggle = modal.querySelector("[data-pivot-fields-toggle]");
    toggle.click();
    check(modal.querySelector("#pivot-field-list").hasAttribute("hidden"), "field list collapses");
    toggle = modal.querySelector("[data-pivot-fields-toggle]");
    toggle.click();
    check(!modal.querySelector("#pivot-field-list").hasAttribute("hidden"), "field list expands");
    return modal.__pivotPreviewPromise.then(function () {
        return assignByName(app, modal, "Region", "rows");
    }).then(function () {
        return assignByName(app, modal, "Sales", "values");
    }).then(function () {
        check(app.state.requests.length === 0, "preview issues no network request");
        var table = modal.querySelector("#pivot-result table");
        check(!!table, "live preview table renders");
        var text = modal.querySelector("#pivot-result").textContent;
        check(text.indexOf("East") >= 0 && text.indexOf("90") >= 0, "preview shows East and total 90");
        var drag = modal.querySelector('[data-pivot-field-id^="col:"]');
        var zone = modal.querySelector('[data-pivot-zone="filters"]');
        modal.dispatchEvent({
            type: "dragstart", target: modal.querySelector('[data-pivot-field-id="col:0"]'),
            dataTransfer: { setData: function () {} },
        });
        zone.dispatchEvent({
            type: "drop", target: zone, preventDefault: function () {},
            dataTransfer: { getData: function () { return "col:0"; } },
        });
        return settle();
    }).then(function () {
        var filterInput = modal.querySelector("[data-pivot-filter-values]");
        check(!!filterInput, "filter field lands in the Filters area");
        filterInput.value = "East";
        filterInput.dispatchEvent({ type: "input", target: filterInput });
        return settle();
    }).then(function () {
        var text = modal.querySelector("#pivot-result").textContent;
        check(text.indexOf("West") < 0, "live preview reacts to filter immediately");
        check(modal.querySelector("[data-pivot-applied-filters]").textContent.indexOf("East") >= 0,
            "applied filter is visible");
        var form = modal.querySelector("#pivot-form");
        form.dispatchEvent({ type: "submit", preventDefault: function () {}, stopPropagation: function () {} });
        return settle();
    }).then(function () {
        form = modal.querySelector("#pivot-form");
        form.dispatchEvent({ type: "submit", preventDefault: function () {}, stopPropagation: function () {} });
        return settle();
    }).then(function () {
        check(app.state.requests.length === 0, "two previews create no request and no worksheet");
        check(app.state.book.worksheets.length === 1, "preview leaves the workbook untouched");
        check(app.state.book.worksheets[0].data["0,0"].value === "Region", "source data intact");
    });
});

h.test("multiple measures keep individual aggregation and range changes explain invalidated fields", function () {
    var ws = { name: "Data", data: cells(sharedRows()) };
    var app = boot(ws, { startRow: 0, startCol: 0, endRow: 3, endCol: 3 });
    var modal = app.raw.GBSheetPivotOpen();
    return modal.__pivotPreviewPromise.then(function () {
        return assignByName(app, modal, "Region", "rows");
    }).then(function () {
        return assignByName(app, modal, "Sales", "values");
    }).then(function () {
        return assignByName(app, modal, "Cost", "values");
    }).then(function () {
        var valueRows = modal.querySelectorAll("[data-pivot-value-row]");
        check(valueRows.length === 2, "two measures are configured");
        var countSelect = modal.querySelector('[data-pivot-value-agg="1"]');
        countSelect.value = "COUNT";
        countSelect.dispatchEvent({ type: "change", target: countSelect });
        return settle();
    }).then(function () {
        var text = modal.querySelector("#pivot-result").textContent;
        check(text.indexOf("SUM(Sales)") >= 0 && text.indexOf("COUNT(Cost)") >= 0,
            "both measures render with their own aggregation");
        var source = modal.querySelector('[name="source_range"]');
        source.value = "A1:B4";
        source.dispatchEvent({ type: "change", target: source });
        return settle();
    }).then(function () {
        var invalid = modal.querySelector("#pivot-invalidated").textContent;
        check(invalid.indexOf("Cost") >= 0 && /no longer/.test(invalid),
            "removed Cost measure is explained: " + invalid);
        check(modal.querySelectorAll("[data-pivot-chip]").length >= 1, "Region measure survives range change");
        var estimate = modal.querySelector("#pivot-estimate").textContent;
        check(estimate.indexOf("Source rows: 3") >= 0, "estimate is shown before/with preview");
    });
});

h.finish();
