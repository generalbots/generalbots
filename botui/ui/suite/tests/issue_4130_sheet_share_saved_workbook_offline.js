#!/usr/bin/env node
"use strict";

/*
 * #4130 — Share must post the workbook the window is showing.
 *
 * The toolbar used to send the literal {id:"current", name:"Spreadsheet"}.
 * With two saved workbooks open, the server resolved "current" through the
 * catalogue instead of the active window and the share/load path could name a
 * different (or stale) file. This loads the shipped sheet-inline module in a
 * Node vm and pins the client contract:
 *   1. the Share button asks JS for its values instead of hardcoding them;
 *   2. the active window's saved id and real title are sent;
 *   3. switching windows changes the target, never another workbook;
 *   4. an unsaved draft still falls back to the server's "current" placeholder.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4130_sheet_share_saved_workbook_offline.js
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

function makeApp() {
    var doc = createDocument();
    var app = { document: doc, instances: {}, active: null };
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
        sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
        htmx: {},
        __SHEET_INSTANCES__: app.instances
    };
    raw.window = raw;
    raw.globalThis = raw;
    raw.SheetDefaults = {
        getSheetInstance: function (windowId) { return app.instances[windowId] || null; },
        getActiveSheetInstance: function () { return app.active; },
        setActiveSheetInstance: function (inst) { if (inst) app.active = inst; },
        bindSheet: function (target, sheetId, loadedSheet) {
            if (!target) return false;
            target.sheetId = String(sheetId == null ? "" : sheetId);
            if (loadedSheet !== undefined) target.loadedSheet = loadedSheet || null;
            return true;
        },
        isRealSheetId: function (id) {
            var value = String(id == null ? "" : id).trim();
            return value !== "" && value !== "current" && value !== "loading";
        }
    };
    raw.fetch = function () { return Promise.resolve({ ok: true, json: function () { return Promise.resolve({}); } }); };
    vm.createContext(raw);
    vm.runInContext(readSuite("sheet/sheet-inline/01_sidebar_a.js"), raw, { filename: "01_sidebar_a.js" });
    vm.runInContext(readSuite("sheet/sheet-inline/01e_share_target.js"), raw, { filename: "01e_share_target.js" });
    app.sandbox = raw;

    app.addWindow = function (windowId, sheetId, name) {
        var body = doc.createElement("div");
        body.id = "window-body-" + windowId;
        doc.body.appendChild(body);
        var input = doc.createElement("input");
        input.id = "sheetName";
        input.value = name;
        body.appendChild(input);
        var inst = {
            windowId: windowId,
            body: body,
            sheetId: sheetId,
            loadedSheet: sheetId ? { id: sheetId, name: name } : null
        };
        app.instances[windowId] = inst;
        return inst;
    };
    return app;
}

var app = makeApp();
var budget = app.addWindow("w1", "sheet-650", "Budget 2026");
var review = app.addWindow("w2", "sheet-651", "Review copy");

app.sandbox.SheetDefaults.setActiveSheetInstance(budget);
var first = app.sandbox.gbSheetShareValues();
check(first.id === "sheet-650", "the saved active id is sent, not 'current'");
check(first.name === "Budget 2026", "the modal title names the active workbook");

app.sandbox.SheetDefaults.setActiveSheetInstance(review);
var second = app.sandbox.gbSheetShareValues();
check(second.id === "sheet-651", "switching windows switches the share target");
check(second.name === "Review copy", "the second workbook keeps its own title");

var draft = app.addWindow("w3", null, "Unsaved draft");
app.sandbox.SheetDefaults.setActiveSheetInstance(draft);
var third = app.sandbox.gbSheetShareValues();
check(third.id === "current", "an unsaved draft keeps the server placeholder");
check(third.name === "Unsaved draft", "the draft title still travels");

var html = readSuite("sheet/sheet.html");
check(
    html.indexOf('hx-vals=\'js:window.gbSheetShareValues()\'') >= 0,
    "the Share button asks JS for the active workbook"
);
check(
    html.indexOf('{"id":"current","name":"Spreadsheet"}') < 0,
    "the hardcoded Share payload is gone"
);

console.log("issue_4130_sheet_share_saved_workbook_offline: " + passed + " checks passed");
