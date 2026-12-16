"use strict";

/*
 * #3799 — shared fixture for the Sheets task-dialog regressions.
 *
 * Loads the shared Office task shell (#3799), the shipped tab renderer and the
 * notes module over the mini-DOM, with one workbook ("Alpha", "Beta"). The
 * shell is what production pages load; the GBModal fallback is covered by
 * issue_3794, which does not load this fixture.
 *
 * Exposes the dialog surfaces (field/primary/cancel/status/heading/description),
 * Escape, the deferred rename and note replies, and the active index.
 */
const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const { createDocument } = require(path.join(ROOT, "botui/tests/lib/mini_dom.js"));
const SRC = {
    style: "botui/ui/suite/js/office-task-dialog-style.js",
    fields: "botui/ui/suite/js/office-task-dialog-fields.js",
    core: "botui/ui/suite/js/office-task-dialog.js",
    tabs: "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js",
    notes: "botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js",
};

const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const settle = async (rounds = 6) => {
    for (let i = 0; i < rounds; i += 1) await tick();
};

function memoryStorage() {
    const map = new Map();
    return {
        getItem: (key) => (map.has(String(key)) ? map.get(String(key)) : null),
        setItem: (key, value) => map.set(String(key), String(value)),
        removeItem: (key) => map.delete(String(key)),
        clear: () => map.clear(),
    };
}

const response = (ok, status, error) => ({
    ok: ok,
    status: status,
    json: () => Promise.resolve(error ? { error: error } : { success: true }),
});

function boot() {
    const document = createDocument();
    const effects = { prompts: 0, confirms: 0, alerts: 0 };
    const sandbox = {
        console, JSON, Date, Math, Object, Array, String, Number, Boolean, Error, RegExp,
        Promise, Map, Set, parseInt, parseFloat, isNaN, setTimeout, clearTimeout, document,
        localStorage: memoryStorage(), sessionStorage: memoryStorage(),
        gbT(key, fallback, params) {
            let text = String(fallback == null ? key : fallback);
            Object.keys(params || {}).forEach((name) => {
                const value = String(params[name]);
                text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), value);
                text = text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), value);
            });
            return text;
        },
        gbLogError() {},
        CustomEvent: function (type, init) { this.type = type; this.detail = init && init.detail; },
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.dispatchEvent = function () {};
    sandbox.GBModal = {
        prompt() { effects.prompts += 1; return Promise.resolve(null); },
        confirm() { effects.confirms += 1; return Promise.resolve(false); },
        alert() { effects.alerts += 1; return Promise.resolve(true); },
    };
    vm.createContext(sandbox);

    const worksheets = [
        { name: "Alpha", data: { "1,1": { value: "keep" } } },
        { name: "Beta", data: {} },
    ];
    const sheet = { id: "wb-3799", name: "Budget", worksheets: worksheets };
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
        load: (id) => Promise.resolve({ id: id, name: "Budget", worksheets: worksheets }),
    };

    let renders = 0;
    sandbox.SheetCore = {
        getGrid: () => grid,
        api: () => api,
        currentSheetId: () => sheet.id,
        wsIndex: () => activeIndex,
        getTabBar: () => tabBar,
        conditionalRender: () => { renders += 1; },
    };

    const noteRequests = [];
    const noteResolvers = [];
    sandbox.fetch = (url, options) => {
        noteRequests.push({ url: url, body: JSON.parse(options.body), options: options });
        return new Promise((resolve, reject) => { noteResolvers.push({ resolve: resolve, reject: reject }); });
    };

    vm.runInContext(read(SRC.style), sandbox, { filename: "office-task-dialog-style.js" });
    vm.runInContext(read(SRC.fields), sandbox, { filename: "office-task-dialog-fields.js" });
    vm.runInContext(read(SRC.core), sandbox, { filename: "office-task-dialog.js" });
    vm.runInContext(read(SRC.tabs), sandbox, { filename: "06_tabs.js" });
    vm.runInContext(read(SRC.notes), sandbox, { filename: "19_notes.js" });
    sandbox.SheetTabs.render();

    const dialog = () => document.querySelector("dialog.office-task");
    const field = () => {
        const found = dialog();
        const wrap = found && found.querySelector(".office-task__field");
        if (!wrap) return null;
        return {
            input: wrap.querySelector("input") || wrap.querySelector("textarea"),
            error: wrap.querySelector(".office-task__field-error"),
            label: wrap.querySelector("label"),
        };
    };
    const primary = () => {
        const found = dialog();
        return found && found.querySelector(".office-task__primary");
    };
    const cancel = () => {
        const found = dialog();
        return found && found.querySelector(".office-task__cancel");
    };
    const status = () => {
        const found = dialog();
        return found && found.querySelector(".office-task__status");
    };
    const heading = () => {
        const found = dialog();
        const id = found && found.getAttribute("aria-labelledby");
        const node = id ? document.getElementById(id) : null;
        return node ? node.textContent : "";
    };
    const description = () => {
        const found = dialog();
        const id = found && found.getAttribute("aria-describedby");
        const node = id ? document.getElementById(id) : null;
        return node ? node.textContent : "";
    };
    const escape = () => {
        const found = dialog();
        assert.ok(found, "no task dialog is open");
        found.dispatchEvent({
            type: "keydown", key: "Escape", target: found,
            preventDefault() {}, stopPropagation() {},
        });
    };
    const tabLabels = () => tabBar.children
        .filter((child) => String(child.className).split(/\s+/).includes("ss-tab"))
        .map((tab) => tab.children.find((child) => child.tagName === "SPAN"))
        .filter(Boolean)
        .map((label) => label.textContent);

    return {
        sandbox, document, sheet, state: { worksheets: worksheets }, grid, tabBar,
        renames, noteRequests, effects, tabLabels,
        dialog, field, primary, cancel, status, heading, description, escape,
        renders: () => renders,
        setActive(index) { activeIndex = index; },
        resolveRename(result) {
            assert.ok(renameResolve, "no rename request is pending");
            const resolve = renameResolve;
            renameResolve = null;
            resolve(result);
        },
        resolveNote(result) {
            assert.ok(noteResolvers.length, "no note request is pending");
            noteResolvers.shift().resolve(result);
        },
        rejectNote(reason) {
            assert.ok(noteResolvers.length, "no note request is pending");
            noteResolvers.shift().reject(reason);
        },
    };
}

module.exports = { boot, settle, response, memoryStorage };
