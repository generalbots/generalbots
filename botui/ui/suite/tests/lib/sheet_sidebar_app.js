"use strict";

/*
 * Shared Node harness for the #3754 My Sheets tests.
 *
 * Loads the shipped sheet/sheet-inline/01_sidebar_a.js + 01_sidebar_b.js (and,
 * on demand, 02_boot.js) into a vm over the mini DOM, with deferred
 * /api/sheet/new, /api/sheet/list and /api/sheet/save answers. It mirrors the
 * per-window catalogue state, the binding helpers from
 * sheet/js/constants/01_constants.js and the boot contract of the real page.
 *
 * No server, browser, database or cargo.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const createDocument = require("../../../../tests/lib/mini_dom.js").createDocument;

const SUITE = path.resolve(__dirname, "..", "..");
const BOOT = "sheet/sheet-inline/02_boot.js";

function readSuite(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function settle(rounds) {
    let promise = Promise.resolve();
    for (let i = 0; i < (rounds || 40); i += 1) {
        promise = promise.then(() => {});
    }
    return promise;
}

function deferred() {
    let resolve;
    const promise = new Promise((done) => { resolve = done; });
    return { promise, resolve };
}

function jsonResponse(body, ok, status) {
    return {
        ok: ok !== false,
        status: status || (ok === false ? 500 : 200),
        json: () => Promise.resolve(body)
    };
}

function seed(item) {
    return {
        id: item.id,
        name: item.name,
        updated_at: item.updated_at,
        worksheet_count: item.worksheet_count == null ? 1 : item.worksheet_count
    };
}

function createApp() {
    const doc = createDocument();
    const app = {
        document: doc,
        sandbox: null,
        instances: {},
        active: null,
        drafts: [],
        lists: [],
        saves: [],
        saveResponse: null,
        dataMap: {}
    };

    function isReal(id) {
        const value = String(id == null ? "" : id).trim();
        return value !== "" && value !== "current" && value !== "loading";
    }

    function bindSheet(target, sheetId, loadedSheet) {
        if (!target) return false;
        const next = String(sheetId == null ? "" : sheetId).trim();
        const current = String((target.loadedSheet && target.loadedSheet.id) || target.sheetId || "").trim();
        if (!isReal(next) && isReal(current)) return false;
        target.sheetId = next;
        if (loadedSheet !== undefined) target.loadedSheet = loadedSheet || null;
        return true;
    }

    const raw = {
        window: null,
        globalThis: null,
        document: doc,
        console,
        Promise,
        Date,
        Math,
        JSON,
        String,
        Object,
        Array,
        RegExp,
        Map,
        Error,
        Number,
        URLSearchParams,
        encodeURIComponent,
        decodeURIComponent,
        // The sidebar's boot call is deferred by 100 ms in the real page; run
        // it inline so the list/cache assertions see a settled window.
        setTimeout: (fn) => { if (typeof fn === "function") fn(); return 0; },
        clearTimeout: () => {},
        localStorage: { getItem: () => null, setItem: () => {} },
        sessionStorage: { getItem: () => null, setItem: () => {} },
        htmx: {},
        location: { search: "" },
        __SHEET_DATA_MAP: app.dataMap,
        __SHEET_URL_PARAMS: "",
        __SHEET_INSTANCES__: app.instances
    };
    raw.window = raw;
    raw.globalThis = raw;
    raw.SheetDefaults = {
        getSheetInstance: (id) => app.instances[id] || null,
        getActiveSheetInstance: () => app.active,
        setActiveSheetInstance: (inst) => {
            if (!inst) return null;
            app.active = inst;
            raw.__LOADED_SHEET = inst.loadedSheet || null;
            raw.__SHEET_INITIAL_ID = inst.sheetId || null;
            return inst;
        },
        ensureSheetInstance: (id) => app.instances[id] || null,
        bindSheet,
        boundSheetId: (target) => String((target && target.loadedSheet && target.loadedSheet.id) || (target && target.sheetId) || ""),
        isRealSheetId: isReal,
        clearSheetBinding: (target) => {
            if (!target) return;
            target.loadedSheet = null;
            target.lastLoadedSheet = null;
            target.sheetId = "";
        },
        beginSheetOpen: (inst, requestedId) => {
            if (!inst) return null;
            inst.openSeq = (inst.openSeq || 0) + 1;
            inst.openPending = true;
            inst.openTarget = String(requestedId == null ? "" : requestedId);
            return inst.openSeq;
        },
        isSheetOpenCurrent: (inst, token, requestedId) => {
            if (!inst || token == null) return true;
            if (inst.openSeq !== token || inst.openPending !== true) return false;
            if (requestedId !== undefined && String(inst.openTarget || "") !== String(requestedId == null ? "" : requestedId)) {
                return false;
            }
            return true;
        },
        endSheetOpen: (inst, token) => {
            if (!inst || token == null || inst.openSeq !== token) return;
            inst.openPending = false;
            inst.openTarget = "";
        },
        dirtyRevisions: new Map(),
        SheetAPI: { flush: () => Promise.resolve() }
    };
    raw.fetch = (url, options) => {
        const address = String(url);
        if (address.indexOf("/api/sheet/new") === 0) {
            const draft = deferred();
            app.drafts.push(draft);
            return draft.promise;
        }
        if (address.indexOf("/api/sheet/list") === 0) {
            const list = deferred();
            app.lists.push(list);
            return list.promise;
        }
        if (address.indexOf("/api/sheet/save") === 0) {
            const body = options && options.body ? JSON.parse(options.body) : {};
            app.saves.push(body);
            let reply = app.saveResponse;
            if (!reply) {
                reply = { ok: true, body: { id: body.id, success: true, model_saved: true, message: "Saved", write_back: { state: "no_target" } } };
            }
            if (reply.ok === false) return Promise.resolve(jsonResponse(reply.body || {}, false, reply.status));
            return Promise.resolve(jsonResponse(reply.body || {}));
        }
        if (address.indexOf("/api/sheet/load") === 0) {
            return Promise.resolve(jsonResponse(app.loadSheet || {}));
        }
        return Promise.resolve(jsonResponse({ error: "not found" }, false, 404));
    };

    vm.createContext(raw);
    vm.runInContext(readSuite("sheet/sheet-inline/01_sidebar_a.js"), raw, { filename: "01_sidebar_a.js" });
    vm.runInContext(readSuite("sheet/sheet-inline/01_sidebar_b.js"), raw, { filename: "01_sidebar_b.js" });
    app.sandbox = raw;

    app.addWindow = function (windowId, sheetId, name) {
        const body = doc.createElement("div");
        body.id = "window-body-" + windowId;
        // The mini DOM matches attributes by equality only; the shipped boot
        // finds its window with `closest('[id^="window-body-"]')`, which a real
        // browser supports. Answer that one selector locally.
        const baseClosest = body.closest.bind(body);
        body.closest = (selector) => (String(selector).indexOf('[id^="window-body-"]') >= 0 ? body : baseClosest(selector));
        doc.body.appendChild(body);

        const sidebar = doc.createElement("div");
        sidebar.id = "sidebar-files";
        body.appendChild(sidebar);

        const nameInput = doc.createElement("input");
        nameInput.id = "sheetName";
        nameInput.value = name;
        body.appendChild(nameInput);

        const content = doc.createElement("div");
        content.id = "sheet-content";
        body.appendChild(content);

        const inst = {
            windowId,
            body,
            sheetId,
            loadedSheet: sheetId ? { id: sheetId, name, worksheets: [{ name: "Sheet1", data: {} }] } : null,
            loadError: null,
            worksheetIndex: 0,
            grid: { cells: new Map(), editingCell: null }
        };
        app.instances[windowId] = inst;
        if (!app.active) app.active = inst;
        return { body, inst, sidebar, nameInput };
    };
    // Runs the shipped boot for this window, as the page does on window open.
    app.boot = function (win) {
        doc.currentScript = win.body;
        const before = app.drafts.length;
        vm.runInContext(readSuite(BOOT), raw, { filename: "02_boot.js" });
        doc.currentScript = null;
        return app.drafts.length > before ? app.drafts[app.drafts.length - 1] : null;
    };
    app.respondDraft = function (index, id, name) {
        app.drafts[index].resolve(jsonResponse({
            id,
            name: name || "Untitled Spreadsheet",
            worksheets: [{ name: "Sheet1", data: {} }]
        }));
    };
    app.failDraft = function (index) {
        app.drafts[index].resolve(jsonResponse({ error: "draft unavailable" }, false, 503));
    };
    app.respond = function (index, items) {
        app.lists[index].resolve(jsonResponse(items));
    };
    app.respondError = function (index, status, body) {
        app.lists[index].resolve(jsonResponse(body || {}, false, status));
    };
    app.cards = function (win) {
        return win.sidebar.querySelectorAll(".ss-metadata-card");
    };
    app.cardIds = function (win) {
        return app.cards(win).map((card) => card.getAttribute("data-sheet-id"));
    };
    app.cardNames = function (win) {
        return app.cards(win).map((card) => {
            const title = card.querySelector(".ss-card-name");
            return title ? title.textContent : "";
        });
    };
    return app;
}

module.exports = { createApp, settle, deferred, seed };
