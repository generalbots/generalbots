#!/usr/bin/env node
"use strict";

/*
 * #4216 — pivot preview is non-destructive; insertion is explicit, reconciled
 * with tabs, and saved pivots expose Edit/Refresh/Rename/Delete/Undo.
 * Offline only: no server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4216_pivot_preview_insert_offline.js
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
    for (var i = 0; i < (rounds || 60); i += 1) promise = promise.then(function () {});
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
function sourceWorksheet() {
    return {
        name: "Sheet1",
        data: cells([
            ["Region", "Sales", "Cost", "OrderID"],
            ["East", -40, 5, "X1"],
            ["West", 80, 12, "X2"],
            ["East", 50, 4, "X3"],
        ]),
    };
}
function boot() {
    var doc = mini.createDocument();
    var sandbox = h.makeSandbox(doc);
    var raw = sandbox.raw;
    var book = { id: "book-4216", name: "QA Workbook", version: 7, worksheets: [sourceWorksheet()] };
    var state = {
        book: book, requests: [], notices: [], activeIndex: 0, renderCount: 0,
        failNext: false, failStatus: 500, failBody: { error: "disk full" },
        deferNext: false, deferred: [],
    };
    raw.__LOADED_SHEET = book;
    raw.__SHEET_INITIAL_ID = book.id;
    raw.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
    raw.SheetDefaults = {
        WORKSHEET_INDEX: 0,
        getActiveSheetInstance: function () {
            return { loadedSheet: state.book, sheetId: state.book.id, worksheetIndex: state.activeIndex };
        },
    };
    raw.SheetAdvanced = { getSelection: function () { return { startRow: 0, startCol: 0, endRow: 3, endCol: 3 }; } };
    raw.sheetNotify = function (message, error) { state.notices.push({ message: String(message), error: !!error }); };
    raw.SheetTabs = {
        render: function () { state.renderCount += 1; },
        switchWorksheet: function (index) { state.activeIndex = index; },
    };
    var store = {};
    raw.localStorage = {
        getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
        setItem: function (key, value) { store[key] = String(value); },
        removeItem: function (key) { delete store[key]; },
    };
    raw.fetch = function (url, options) {
        var requested = String(url);
        var method = (options && options.method) || "GET";
        if (requested.indexOf("/api/sheet/load") === 0) {
            return Promise.resolve({
                ok: true, status: 200,
                json: function () { return Promise.resolve(state.book); },
            });
        }
        var body = JSON.parse((options && options.body) || "{}");
        state.requests.push({ url: requested, method: method, body: body });
        if (state.failNext) {
            state.failNext = false;
            var status = state.failStatus, failBody = state.failBody;
            return Promise.resolve({
                ok: false, status: status,
                json: function () { return Promise.resolve(failBody); },
            });
        }
        var makeResponse = function () {
            var dest = body.destination || {};
            var name = body.name || dest.worksheet_name || "Pivot";
            if (body.mode === "delete") {
                if (typeof dest.worksheet_index === "number" && state.book.worksheets.length > 1) {
                    state.book.worksheets.splice(dest.worksheet_index, 1);
                }
                return { ok: true, status: 200, json: function () { return Promise.resolve({ result: {}, deleted: true }); } };
            }
            var index = typeof dest.worksheet_index === "number" ? dest.worksheet_index : null;
            if (body.mode === "insert" && dest.type === "new") {
                if (!name || name === "Pivot") name = "Pivot";
                state.book.worksheets.push({ name: name, data: cells([["Region", "Sales"], ["East", 20], ["West", 80]]) });
                index = state.book.worksheets.length - 1;
            }
            if (index === null || !state.book.worksheets[index]) index = 0;
            if (body.mode === "update" && body.name) state.book.worksheets[index].name = body.name;
            return {
                ok: true, status: 200,
                json: function () {
                    return Promise.resolve({
                        result: {}, pivot_id: body.pivot_id || ("pivot-" + index),
                        worksheet_index: index, worksheet_name: state.book.worksheets[index].name,
                        save_outcome: "saved",
                    });
                },
            };
        };
        if (state.deferNext) {
            state.deferNext = false;
            return new Promise(function (resolve) { state.deferred.push(function () { resolve(makeResponse()); }); });
        }
        return Promise.resolve(makeResponse());
    };
    loadPivot(sandbox);
    return { doc: doc, raw: raw, state: state, book: book };
}
function assignByName(app, modal, field, area) {
    var ws = app.state.book.worksheets[0];
    var bounds = app.raw.SheetPivotFields.parseRange("A1:D4");
    var fields = app.raw.SheetPivotFields.extractFields(ws, bounds);
    var id = null;
    fields.forEach(function (item) { if (item.name === field) id = item.id; });
    var sel = modal.querySelector('[data-pivot-move-field="' + id + '"]');
    assert.ok(sel, "field " + field + " exists");
    sel.value = area;
    sel.dispatchEvent({ type: "change", target: sel });
    return settle();
}
function openConfigured(app, name) {
    var modal = app.raw.GBSheetPivotOpen();
    assert.ok(modal, "pivot dialog opened");
    return modal.__pivotPreviewPromise.then(function () {
        return assignByName(app, modal, "Region", "rows");
    }).then(function () {
        return assignByName(app, modal, "Sales", "values");
    }).then(function () {
        if (name) {
            var input = modal.querySelector("[data-pivot-name]");
            input.value = name;
            input.dispatchEvent({ type: "change", target: input });
        }
        return settle().then(function () { return modal; });
    });
}
function savedEntries(app) {
    return app.raw.SheetPivotSaved.listEntries(app.state.book, app.state.book.id);
}

h.test("previews are read-only and create no sheets or requests", function () {
    var app = boot();
    return openConfigured(app).then(function (modal) {
        return app.raw.SheetPivotDialog.runPreview(modal).then(function () {
            return app.raw.SheetPivotDialog.runPreview(modal);
        }).then(function () {
            check(app.state.requests.length === 0, "two previews issue no save request");
            check(app.state.book.worksheets.length === 1, "previews create no worksheet");
            check(!!modal.querySelector("[data-pivot-insert]"), "explicit Insert control exists");
            check(modal.querySelector("#pivot-saved").textContent.indexOf("No saved pivots") >= 0,
                "saved list is empty before insertion");
        });
    });
});

h.test("one explicit insert creates one sheet, reloads tabs and exposes saved actions", function () {
    var app = boot();
    return openConfigured(app, "By Region").then(function (modal) {
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        check(app.state.requests.length === 1, "one insert request issued");
        var body = app.state.requests[0].body;
        check(app.state.requests[0].url === "/api/sheet/pivot", "posts to the pivot endpoint");
        check(body.mode === "insert" && body.preview === false && body.commit === true,
            "request is explicit insert, not preview");
        check(body.destination && body.destination.type === "new", "destination is a new sheet");
        check(body.rows[0] === "Region" && body.values[0].field === "Sales" && body.values[0].agg === "SUM",
            "definition carries row and value fields");
        check(body.row_fields[0].field_id === "col:0", "stable field ID is sent");
        check(body.source_version === 7, "source version is sent with the insert");
        check(app.state.book.worksheets.length === 2, "workbook now has two sheets");
        check(app.state.activeIndex === 1 && app.state.renderCount > 0,
            "tab bar updates and opens the inserted sheet");
        var saved = app.doc.getElementById("pivot-saved");
        check(saved.textContent.indexOf("By Region") >= 0, "saved pivot appears immediately");
        check(saved.textContent.indexOf("Static copy") >= 0, "static snapshot is labelled explicitly");
        check(!!saved.querySelector("[data-pivot-edit]") && !!saved.querySelector("[data-pivot-refresh]") &&
            !!saved.querySelector("[data-pivot-rename]") && !!saved.querySelector("[data-pivot-delete]"),
            "Edit, Refresh, Rename and Delete are accessible");
        check(app.doc.getElementById("pivot-status").textContent.indexOf("2") >= 0,
            "success message states the updated sheet count");
        check(savedEntries(app).length === 1, "definition is stored for edit/refresh");
    });
});

h.test("existing-sheet insert requires overwrite confirmation at the target cell", function () {
    var app = boot();
    var modal;
    return openConfigured(app, "Existing Pivot").then(function (opened) {
        modal = opened;
        var dest = modal.querySelector("[data-pivot-destination]");
        dest.value = "existing";
        dest.dispatchEvent({ type: "change", target: dest });
        return settle();
    }).then(function () {
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        check(app.state.requests.length === 0, "overwriting data is blocked without confirmation");
        check(app.doc.getElementById("pivot-destination-summary").getAttribute("data-state") === "error",
            "destination explains the overwrite requirement");
        var overwrite = modal.querySelector("[data-pivot-overwrite]");
        overwrite.checked = true;
        overwrite.dispatchEvent({ type: "change", target: overwrite });
        return settle();
    }).then(function () {
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        check(app.state.requests.length === 1, "confirmed existing-sheet insert sends one request");
        var body = app.state.requests[0].body;
        check(body.destination.type === "existing" && body.destination.worksheet_index === 0 &&
            body.destination.start_cell === "A1", "existing destination and location are sent");
        check(body.destination.overwrite === true && body.preserve_formatting === true,
            "overwrite and formatting preservation are explicit");
        check(app.state.book.worksheets.length === 1, "existing-sheet insert creates no extra tab");
    });
});

h.test("saved pivot marks stale data, refreshes in place and recomputes East 20 / total 100", function () {
    var app = boot();
    var modal;
    return openConfigured(app, "Sales by Region").then(function (opened) {
        modal = opened;
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        check(app.state.book.worksheets.length === 2, "insert created the pivot tab");
        app.state.book.worksheets[0].data["3,1"].value = 60;
        var entries = savedEntries(app);
        check(entries[0].stale === true, "changed source marks the saved pivot stale");
        app.raw.SheetPivotSavedUI.renderSaved(modal);
        check(app.doc.getElementById("pivot-saved").textContent.indexOf("Source data changed") >= 0,
            "stale badge is visible");
        var before = app.state.requests.length;
        modal.querySelector("[data-pivot-refresh]").click();
        return settle().then(function () {
            check(app.state.requests.length === before + 1, "refresh issues one request");
            var body = app.state.requests[app.state.requests.length - 1].body;
            check(body.mode === "refresh" && body.preserve_formatting === true,
                "refresh updates in place preserving formatting");
            check(body.destination.type === "existing" && body.destination.worksheet_index === 1,
                "refresh targets the saved destination");
            check(app.state.book.worksheets.length === 2, "refresh creates no duplicate tab");
            check(savedEntries(app)[0].stale === false, "refresh clears stale state");
            var entry = savedEntries(app)[0];
            var bounds = app.raw.SheetPivotFields.parseRange(entry.source.range);
            var result = app.raw.SheetPivotModel.computeSync(app.state.book.worksheets[0], bounds, entry.definition);
            check(result.grandValues[0] === 100, "refreshed grand total is 100");
            check(result.rowTotalValues.East[0] === 20, "refreshed East total is 20");
            check(result.rowTotalValues.West[0] === 80, "West stays 80");
        });
    });
});

h.test("selecting Edit reopens the field list and Update saves in place", function () {
    var app = boot();
    var modal;
    return openConfigured(app, "By Region").then(function (opened) {
        modal = opened;
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        modal.querySelector("[data-pivot-edit]").click();
        return settle();
    }).then(function () {
        modal = app.doc.getElementById("pivot-modal");
        var state = modal.__pivotState;
        check(!!state.editingEntry, "edit dialog is bound to the saved definition");
        check(modal.querySelector('[name="source_range"]').value === "A1:D4", "source range reopens");
        check(modal.querySelector('[data-pivot-zone="rows"]').textContent.indexOf("Region") >= 0,
            "saved rows reopen in the field list zones");
        check(modal.querySelector('[data-pivot-zone="values"]').textContent.indexOf("Sales") >= 0,
            "saved value reopens");
        check(modal.querySelector("[data-pivot-insert]").textContent.indexOf("Update") >= 0,
            "save action is explicit Update");
        var name = modal.querySelector("[data-pivot-name]");
        name.value = "By Region Revised";
        name.dispatchEvent({ type: "change", target: name });
        var before = app.state.requests.length;
        modal.querySelector("[data-pivot-insert]").click();
        return settle().then(function () {
            check(app.state.requests.length === before + 1, "update issues one request");
            var body = app.state.requests[app.state.requests.length - 1].body;
            check(body.mode === "update" && body.pivot_id, "request updates the stored pivot id");
            check(body.destination.type === "existing", "update targets the existing pivot tab");
            check(app.state.book.worksheets.length === 2, "update creates no duplicate tab");
            check(app.doc.getElementById("pivot-saved").textContent.indexOf("By Region Revised") >= 0,
                "rename is reflected in the saved list");
        });
    });
});

h.test("save failure and rapid retries create no phantom tabs or duplicates", function () {
    var app = boot();
    var modal;
    return openConfigured(app, "Retry Pivot").then(function (opened) {
        modal = opened;
        app.state.failNext = true;
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        check(app.state.requests.length === 1, "one failed request issued");
        check(app.state.book.worksheets.length === 1, "failed save adds no phantom tab");
        check(savedEntries(app).length === 0, "failed save stores no fake definition");
        check(app.doc.getElementById("pivot-status").getAttribute("data-state") === "error",
            "failure is announced");
        app.state.deferNext = true;
        modal.querySelector("[data-pivot-insert]").click();
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        check(app.state.requests.length === 2, "rapid second click is ignored while saving");
        check(app.state.deferred.length === 1, "one request is pending");
        app.state.deferred.shift()();
        return settle();
    }).then(function () {
        check(app.state.book.worksheets.length === 2, "successful retry creates exactly one tab");
        check(savedEntries(app).length === 1, "one definition is stored");
        check(app.doc.getElementById("pivot-status").getAttribute("data-state") === "ok",
            "success is announced after persistence");
    });
});

h.test("delete removes the tab and Undo restores the saved pivot", function () {
    var app = boot();
    var modal;
    return openConfigured(app, "Deletable").then(function (opened) {
        modal = opened;
        modal.querySelector("[data-pivot-insert]").click();
        return settle();
    }).then(function () {
        check(app.state.book.worksheets.length === 2, "pivot tab exists before delete");
        modal.querySelector("[data-pivot-delete]").click();
        return settle();
    }).then(function () {
        var body = app.state.requests[app.state.requests.length - 1].body;
        check(body.mode === "delete", "delete is explicit");
        check(app.state.book.worksheets.length === 1, "delete removes the pivot tab");
        check(savedEntries(app).length === 0, "deleted pivot leaves the saved list");
        check(!!app.doc.getElementById("pivot-undo").querySelector("[data-pivot-undo]"), "Undo is offered");
        app.doc.getElementById("pivot-undo").querySelector("[data-pivot-undo]").click();
        return settle();
    }).then(function () {
        check(app.state.book.worksheets.length === 2, "Undo restores the pivot tab");
        check(savedEntries(app).length === 1, "Undo restores the saved definition");
    });
});

h.finish();
