#!/usr/bin/env node
"use strict";

/*
 * #3794 — Renaming a worksheet or adding a cell note opened an input and then
 * threw before the value could be used. GBModal.prompt returns a Promise; the
 * old handlers called .trim() on it, and the note adapter turned HTTP failures
 * into resolved values before updating the grid.
 *
 * Runs the shipped tab renderer, notes module and modal against the shared
 * mini-DOM:
 *   1. double-clicking a tab opens one prompt prefilled with the current name;
 *      cancel and Escape send nothing and change nothing;
 *   2. accepting a name writes exactly once to the captured workbook and the
 *      new tab label survives reopening the prompt;
 *   3. blank and duplicate names are rejected before any request;
 *   4. an HTTP failure keeps the old name, reports it and can be retried;
 *   5. Add note opens a populated "Note on A1" prompt and persists the note in
 *      both the grid and the worksheet data;
 *   6. HTTP 500 and offline note failures preserve the previous note;
 *   7. switching worksheet during entry sends nothing, and switching during
 *      save updates only the captured worksheet;
 *   8. the rename adapter distinguishes success, HTTP errors and offline.
 *
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3794_sheet_rename_note_dialogs_offline.js
 */

const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const TABS = "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js";
const NOTES = "botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js";
const MODAL = "botui/ui/suite/js/gb-modal.js";
const SHEET_API = "botui/ui/suite/sheet/js/constants/05_sheet_api.js";

let passed = 0;
let failed = 0;

function record(label, success, detail) {
    if (success) {
        passed += 1;
        console.log("PASS " + label);
    } else {
        failed += 1;
        console.error("FAIL " + label + (detail ? " — " + detail : ""));
    }
}

async function step(label, fn) {
    try {
        await fn();
        record(label, true);
    } catch (error) {
        record(label, false, error && (error.message || String(error)));
    }
}

function read(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function tick() {
    return new Promise((resolve) => setTimeout(resolve, 0));
}

async function settle(rounds) {
    for (let i = 0; i < (rounds || 6); i += 1) await tick();
}

function memoryStorage() {
    const map = new Map();
    return {
        getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
        setItem(key, value) { map.set(String(key), String(value)); },
        removeItem(key) { map.delete(String(key)); },
        clear() { map.clear(); },
    };
}

function noteResponse(ok, status, error) {
    return {
        ok: ok,
        status: status,
        json() { return Promise.resolve(error ? { error: error } : { success: true }); },
    };
}

function boot() {
    const document = createDocument();
    const native = { prompts: [], alerts: [], promptValue: null, promptAnswers: [] };
    const sandbox = {
        console,
        JSON,
        Date,
        Math,
        Object,
        Array,
        String,
        Number,
        Boolean,
        Error,
        RegExp,
        Promise,
        Map,
        Set,
        parseInt,
        parseFloat,
        isNaN,
        setTimeout,
        clearTimeout,
        document,
        localStorage: memoryStorage(),
        sessionStorage: memoryStorage(),
        gbT(key, fallback) { return fallback; },
        gbLogError() {},
        CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
        alert(message) { native.alerts.push(String(message)); },
        prompt(message, value) {
            native.prompts.push({ message: message, value: value });
            if (native.promptAnswers.length) return native.promptAnswers.shift();
            return native.promptValue;
        },
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.dispatchEvent = function () {};
    vm.createContext(sandbox);

    const state = {
        worksheets: [
            { name: "Alpha", data: { "1,1": { value: "keep" } } },
            { name: "Beta", data: {} },
        ],
    };
    const sheet = { id: "wb-3794", name: "QA", worksheets: state.worksheets };
    sandbox.__LOADED_SHEET = sheet;
    sandbox.__SHEET_INITIAL_ID = sheet.id;

    let activeIndex = 0;
    const tabBar = document.createElement("div");
    tabBar.className = "ss-tabs";
    document.body.appendChild(tabBar);

    const grid = {
        cells: new Map(),
        bodyInner: document.createElement("div"),
        lastRenderedRange: null,
        requestRange() {},
    };
    grid.bodyInner.className = "vg-body";
    document.body.appendChild(grid.bodyInner);

    const renames = [];
    let renameResolve = null;
    const api = {
        renameWorksheet(index, name, instance) {
            renames.push({ index: index, name: name, instance: instance });
            return new Promise((resolve) => { renameResolve = resolve; });
        },
        load(id) { return Promise.resolve({ id: id, name: "QA", worksheets: state.worksheets }); },
    };

    let renders = 0;
    sandbox.SheetCore = {
        getGrid() { return grid; },
        api() { return api; },
        currentSheetId() { return sheet.id; },
        wsIndex() { return activeIndex; },
        getTabBar() { return tabBar; },
        conditionalRender() { renders += 1; },
    };

    const noteRequests = [];
    const noteResolvers = [];
    sandbox.fetch = function (url, options) {
        noteRequests.push({ url: url, body: JSON.parse(options.body), options: options });
        return new Promise((resolve) => { noteResolvers.push(resolve); });
    };

    vm.runInContext(read(MODAL), sandbox, { filename: path.basename(MODAL) });
    vm.runInContext(read(TABS), sandbox, { filename: path.basename(TABS) });
    vm.runInContext(read(NOTES), sandbox, { filename: path.basename(NOTES) });
    sandbox.SheetTabs.render();
    // The module also wires itself on a timer; binding now keeps the test
    // deterministic (wire is idempotent through __notesBound).
    sandbox.SheetNotes.wire();

    function tabs() {
        return tabBar.children.filter((child) =>
            String(child.className).split(/\s+/).indexOf("ss-tab") !== -1);
    }

    function tabLabel(index) {
        const tab = tabs()[index];
        assert.ok(tab, "worksheet tab " + index + " was not rendered");
        const label = tab.children.filter((child) => child.tagName === "SPAN")[0];
        assert.ok(label, "worksheet tab " + index + " has no label");
        return label;
    }

    function openTab(index) {
        const label = tabLabel(index);
        label.dispatchEvent({ type: "dblclick", target: label, preventDefault() {}, stopPropagation() {} });
    }

    function dialog(kind) {
        return document.body.children.filter((child) =>
            child.getAttribute("data-gb-modal") === kind).slice(-1)[0] || null;
    }

    function input(kind) {
        const found = dialog(kind || "prompt");
        return found ? found.querySelector("[data-gb-modal-input]") : null;
    }

    function accept(kind) {
        const found = dialog(kind || "prompt");
        assert.ok(found, "no " + (kind || "prompt") + " dialog is open");
        found.querySelector("[data-gb-modal-accept]").click();
    }

    function cancelDialog() {
        const found = dialog("prompt");
        assert.ok(found, "no prompt dialog is open");
        found.querySelector("[data-gb-modal-cancel]").click();
    }

    function escape() {
        document.dispatchEvent({
            type: "keydown",
            key: "Escape",
            target: document,
            preventDefault() {},
            stopPropagation() {},
        });
    }

    function openCellMenu(row, col) {
        const cell = document.createElement("div");
        cell.className = "vg-cell";
        cell.dataset.row = String(row);
        cell.dataset.col = String(col);
        grid.bodyInner.appendChild(cell);
        let prevented = false;
        grid.bodyInner.dispatchEvent({
            type: "contextmenu",
            target: cell,
            clientX: 20,
            clientY: 20,
            preventDefault() { prevented = true; },
            stopPropagation() {},
        });
        assert.equal(prevented, true, "the context menu did not claim the gesture");
        const menu = document.body.children.filter((child) =>
            String(child.className).indexOf("ss-cell-menu") !== -1).slice(-1)[0];
        assert.ok(menu, "the cell context menu did not open");
        return menu.children.filter((child) => child.tagName === "BUTTON");
    }

    function noteButton(row, col, label) {
        const buttons = openCellMenu(row, col);
        const found = buttons.filter((button) => button.textContent === label)[0];
        assert.ok(found, "the cell menu has no \"" + label + "\" entry");
        return found;
    }

    return {
        document,
        sandbox,
        sheet,
        state,
        tabBar,
        grid,
        api,
        renames,
        noteRequests,
        native,
        markSessions: { renders: () => renders },
        tabs,
        tabLabel,
        openTab,
        dialog,
        input,
        accept,
        cancelDialog,
        escape,
        noteButton,
        setActive(index) { activeIndex = index; },
        resolveRename(result) {
            assert.ok(renameResolve, "no rename request is pending");
            const resolve = renameResolve;
            renameResolve = null;
            resolve(result);
        },
        renamePending() { return !!renameResolve; },
        resolveNote(result) {
            assert.ok(noteResolvers.length, "no note request is pending");
            noteResolvers.shift()(result);
        },
    };
}

(async function run() {
    await step("rename opens once, prefilled, and applies exactly once", async () => {
        const env = boot();
        env.openTab(0);
        await settle();
        const open = env.dialog("prompt");
        assert.ok(open, "double-clicking the tab opened no prompt");
        assert.equal(env.input().value, "Alpha", "the prompt was not prefilled with the current name");
        assert.match(open.textContent, /Rename worksheet/, "the prompt has no rename title");
        assert.equal(env.renames.length, 0, "opening the prompt sent a rename");
        env.accept();
        await settle();
        assert.equal(env.renames.length, 0, "accepting the unchanged name sent a rename");
        // GBModal returns the trimmed value; an unchanged name is a no-op.
        env.openTab(0);
        await settle();
        env.input().value = " Gamma ";
        env.accept();
        await settle();
        assert.equal(env.renames.length, 1, "accepting a new name did not send exactly one rename");
        assert.equal(env.renames[0].index, 0, "the rename targeted the wrong worksheet");
        assert.equal(env.renames[0].name, "Gamma", "the entered name was not trimmed");
        assert.equal(env.renames[0].instance, env.sheet, "the rename did not capture the originating workbook");
        assert.equal(env.state.worksheets[0].name, "Alpha", "the tab changed before the response");
        env.resolveRename({ ok: true, status: 200 });
        await settle();
        assert.equal(env.state.worksheets[0].name, "Gamma", "the successful rename was not applied");
        assert.equal(env.tabLabel(0).textContent, "Gamma", "the tab label was not refreshed");
        env.openTab(0);
        await settle();
        assert.equal(env.input().value, "Gamma", "the reopened prompt did not show the new name");
        env.cancelDialog();
        await settle();
        assert.equal(env.renames.length, 1, "Cancel sent another rename");
    });

    await step("rename cancel and Escape leave the name and request count untouched", async () => {
        const env = boot();
        env.openTab(0);
        await settle();
        env.cancelDialog();
        await settle();
        assert.equal(env.renames.length, 0, "Cancel sent a rename");
        assert.equal(env.state.worksheets[0].name, "Alpha", "Cancel changed the name");
        env.openTab(0);
        await settle();
        env.escape();
        await settle();
        assert.equal(env.renames.length, 0, "Escape sent a rename");
        assert.equal(env.state.worksheets[0].name, "Alpha", "Escape changed the name");
        assert.equal(env.dialog("prompt"), null, "Escape left the prompt open");
    });

    await step("blank and duplicate names are rejected before any request", async () => {
        const env = boot();
        env.openTab(0);
        await settle();
        env.input().value = "   ";
        env.accept();
        await settle();
        assert.equal(env.renames.length, 0, "a blank name sent a rename");
        assert.equal(env.state.worksheets[0].name, "Alpha", "a blank name changed the worksheet");
        // GBModal resolves null for a blank field, which the handler treats as
        // a cancelled dialog; nothing is written either way.
        assert.equal(env.dialog("prompt"), null, "the blank prompt stayed open");
        env.openTab(0);
        await settle();
        env.input().value = "Beta";
        env.accept();
        await settle();
        assert.equal(env.renames.length, 0, "a duplicate name sent a rename");
        const alert = env.dialog("alert");
        assert.ok(alert, "a duplicate name was rejected without a message");
        assert.match(alert.textContent, /already exists/, "the duplicate message does not name the conflict");
        env.accept("alert");
        await settle();
        assert.equal(env.state.worksheets[0].name, "Alpha", "a rejected name changed the worksheet");

        // Native fallback still works and is validated the same way.
        env.sandbox.GBModal = null;
        env.native.promptAnswers = ["", "Delta"];
        env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        assert.equal(env.renames.length, 0, "the native fallback wrote a blank name");
        assert.ok(env.native.alerts.length, "the native fallback rejected a blank name silently");
        const nativePending = env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        assert.equal(env.renames.length, 1, "the native fallback did not apply the valid name");
        assert.equal(env.renames[0].name, "Delta", "the native fallback wrote the wrong name");
        assert.equal(env.native.prompts.length, 2, "the native prompt did not receive both answers");
        env.resolveRename({ ok: true, status: 200 });
        await nativePending;
        await settle();
    });

    await step("an HTTP failure keeps the old name and a retry succeeds", async () => {
        const env = boot();
        env.openTab(0);
        await settle();
        env.input().value = "Gamma";
        env.accept();
        await settle();
        assert.equal(env.renames.length, 1, "accept sent no rename");
        env.resolveRename({ ok: false, status: 500, error: "rename failed" });
        await settle();
        assert.equal(env.state.worksheets[0].name, "Alpha", "a failed rename changed the name");
        assert.equal(env.tabLabel(0).textContent, "Alpha", "a failed rename refreshed the label");
        const alert = env.dialog("alert");
        assert.ok(alert, "a failed rename reported nothing");
        assert.match(alert.textContent, /could not be renamed/, "the failure message does not explain the state");
        env.accept("alert");
        await settle();

        env.openTab(0);
        await settle();
        env.input().value = "Gamma";
        env.accept();
        await settle();
        assert.equal(env.renames.length, 2, "the retry sent no rename");
        env.resolveRename({ ok: true, status: 200 });
        await settle();
        assert.equal(env.state.worksheets[0].name, "Gamma", "the retry did not apply");
    });

    await step("Add note opens populated and persists to grid and worksheet data", async () => {
        const env = boot();
        const cell = { value: "x" };
        env.grid.cells.set("0,0", cell);
        env.state.worksheets[0].data["0,0"] = { value: "x" };
        env.noteButton(0, 0, "Add note…").click();
        await settle();
        const open = env.dialog("prompt");
        assert.ok(open, "Add note opened no prompt");
        assert.equal(env.input().value, "", "the note prompt was not populated from the empty cell");
        assert.match(open.textContent, /Note on A1/, "the note prompt does not name the cell");
        assert.equal(env.noteRequests.length, 0, "opening the note prompt sent a request");
        env.input().value = " Note ";
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 1, "accepting the note did not send exactly one request");
        const sent = env.noteRequests[0].body;
        assert.equal(sent.sheet_id, "wb-3794", "the note used the wrong workbook");
        assert.equal(sent.worksheet_index, 0, "the note used the wrong worksheet");
        assert.equal(sent.row, 0, "the note used the wrong row");
        assert.equal(sent.col, 0, "the note used the wrong column");
        assert.equal(sent.note, "Note", "the note was not trimmed");
        assert.equal(env.grid.cells.get("0,0").note, undefined, "the note appeared before the write succeeded");
        env.resolveNote(noteResponse(true, 200));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Note", "the successful note was not applied to A1");
        assert.equal(env.grid.cells.get("0,0").has_comment, true, "A1 has no comment marker");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Note", "the note was not kept on the worksheet");
        assert.equal(env.markSessions.renders() > 0, true, "the grid was not re-rendered");

        env.noteButton(0, 0, "Edit note…").click();
        await settle();
        assert.equal(env.input().value, "Note", "the note prompt was not populated from the saved note");
        env.cancelDialog();
        await settle();
        assert.equal(env.noteRequests.length, 1, "Cancel sent another note");
    });

    await step("HTTP 500 and offline note writes preserve the previous note", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x", note: "Old", has_comment: true });
        env.state.worksheets[0].data["0,0"] = { value: "x", note: "Old", has_comment: true };
        env.noteButton(0, 0, "Edit note…").click();
        await settle();
        env.input().value = "Draft";
        env.accept();
        await settle();
        env.resolveNote(noteResponse(false, 500, "note write failed"));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Old", "an HTTP failure overwrote the local note");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Old", "an HTTP failure overwrote the worksheet note");
        assert.ok(env.dialog("alert"), "an HTTP note failure reported nothing");
        env.accept("alert");
        await settle();

        env.noteButton(0, 0, "Edit note…").click();
        await settle();
        env.input().value = "Draft";
        env.accept();
        await settle();
        env.resolveNote(Promise.reject(new Error("offline")));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Old", "an offline note overwrote the local note");
        const alert = env.dialog("alert");
        assert.ok(alert, "an offline note failure reported nothing");
        assert.match(alert.textContent, /offline/i, "the offline message was not specific");
        env.accept("alert");
        await settle();

        env.noteButton(0, 0, "Clear note").click();
        await settle();
        assert.equal(env.noteRequests.length, 3, "Clear note did not send one request");
        env.resolveNote(noteResponse(false, 500, "clear failed"));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Old", "a failed clear removed the local note");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Old", "a failed clear removed the worksheet note");
        env.accept("alert");
        await settle();
    });

    await step("blank note is rejected and worksheet switches cannot cross windows", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x" });
        env.noteButton(0, 0, "Add note…").click();
        await settle();
        env.input().value = "   ";
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 0, "a blank note sent a request");
        assert.equal(env.grid.cells.get("0,0").note, undefined, "a blank note changed the cell");

        env.noteButton(0, 0, "Add note…").click();
        await settle();
        env.input().value = "Entry";
        env.setActive(1);
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 0, "switching during entry still wrote to the old worksheet");
        assert.equal(env.grid.cells.get("0,0").note, undefined, "switching during entry changed the grid");

        env.setActive(0);
        env.noteButton(0, 0, "Add note…").click();
        await settle();
        env.input().value = "Cross";
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 1, "the note was not sent");
        assert.equal(env.noteRequests[0].body.worksheet_index, 0, "the note captured the wrong worksheet index");
        env.setActive(1);
        env.resolveNote(noteResponse(true, 200));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, undefined, "a switched-away save changed the visible grid");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Cross", "the save did not reach the captured worksheet");
        assert.equal(env.state.worksheets[1].data["0,0"], undefined, "the save crossed into the other worksheet");
    });

    await step("the rename adapter distinguishes success, HTTP errors and offline", async () => {
        const document = createDocument();
        let response = {
            ok: false,
            status: 503,
            text() { return Promise.resolve('{"error":"storage unavailable"}'); },
        };
        const sandbox = {
            console,
            JSON,
            Promise,
            String,
            Object,
            Array,
            Error,
            RegExp,
            parseInt,
            isNaN,
            document,
            sessionStorage: memoryStorage(),
            fetch() { return Promise.resolve(response); },
            gbLogError() {},
        };
        sandbox.window = sandbox;
        sandbox.globalThis = sandbox;
        sandbox.addEventListener = function () {};
        sandbox.SheetDefaults = {
            parseCellRef() { return null; },
            getActiveSheetInstance() { return null; },
            getSheetInstance() { return null; },
            currentSheetId() { return "wb-3794"; },
            WORKSHEET_INDEX: 0,
            SheetAPI: null,
        };
        vm.createContext(sandbox);
        vm.runInContext(read(SHEET_API), sandbox, { filename: path.basename(SHEET_API) });
        const api = sandbox.SheetDefaults.SheetAPI;

        const failure = await api.renameWorksheet(0, "Gamma", { sheetId: "wb-3794" });
        assert.equal(failure.ok, false, "an HTTP error resolved as success");
        assert.equal(failure.status, 503, "the HTTP status was lost");
        assert.equal(failure.error, "storage unavailable", "the server reason was lost");

        response = {
            ok: true,
            status: 200,
            text() { return Promise.resolve('{"success":true}'); },
        };
        const success = await api.renameWorksheet(0, "Gamma", { sheetId: "wb-3794" });
        assert.equal(success.ok, true, "a successful rename was not reported as success");
        assert.equal(success.name, "Gamma", "the successful name was lost");

        sandbox.fetch = function () { return Promise.reject(new Error("offline")); };
        const offline = await api.renameWorksheet(0, "Gamma", { sheetId: "wb-3794" });
        assert.equal(offline.ok, false, "an offline rename resolved as success");
        assert.equal(offline.offline, true, "the offline state was lost");
    });

    console.log("\n" + passed + " passed, " + failed + " failed");
    process.exit(failed ? 1 : 0);
})();
