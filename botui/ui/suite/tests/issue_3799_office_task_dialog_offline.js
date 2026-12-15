#!/usr/bin/env node
"use strict";

/*
 * #3799 — Office task dialogs and the Docs and Sheet close contracts.
 * Covers explicit labels and danger primary,
 * focus on Cancel, Escape/Cancel restoring focus, aria-busy and duplicate-submit
 * protection, field validation, failure retaining values, file-aware copy, and
 * safe close decisions. No browser, server, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3799_office_task_dialog_offline.js
 */

const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const STYLE = "botui/ui/suite/js/office-task-dialog-style.js";
const FIELDS = "botui/ui/suite/js/office-task-dialog-fields.js";
const CORE = "botui/ui/suite/js/office-task-dialog.js";
const DOCS_SAVE = "botui/ui/suite/docs/modules/02_save.js";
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
        getItem(key) { return map.has(String(key)) ? String(map.get(key)) : null; },
        setItem(key, value) { map.set(String(key), String(value)); },
        removeItem(key) { map.delete(String(key)); },
        clear() { map.clear(); },
    };
}

function makeElement(doc, tag, id, parent) {
    const node = doc.createElement(tag || "div");
    if (id) node.id = id;
    (parent || doc.body).appendChild(node);
    return node;
}

function keyEvent(target, key, shiftKey) {
    const event = {
        type: "keydown",
        key: key,
        shiftKey: !!shiftKey,
        target: target,
        defaultPrevented: false,
        stopped: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this.stopped = true; },
    };
    target.dispatchEvent(event);
    return event;
}

function boot() {
    const doc = createDocument();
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
        document: doc,
        localStorage: memoryStorage(),
        sessionStorage: memoryStorage(),
        navigator: { language: "en" },
        gbT(key, fallback, params) {
            let text = String(fallback == null ? key : fallback);
            if (params && typeof params === "object") {
                Object.keys(params).forEach((name) => {
                    text = text.split("{" + name + "}").join(String(params[name]));
                    text = text.split("{ " + name + " }").join(String(params[name]));
                });
            }
            return text;
        },
        docsT(key, fallback, params) {
            return sandbox.gbT(key, fallback, params);
        },
        gbLogError() {},
        CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.removeEventListener = function () {};
    sandbox.dispatchEvent = function () {};
    vm.createContext(sandbox);

    sandbox.SAVE_ERR_COLOR = "#b91c1c";
    sandbox.SAVE_OK_COLOR = "#15803d";
    sandbox.SAVE_DEBOUNCE_MS = 0;

    const docsTitle = makeElement(doc, "input", "docTitle");
    docsTitle.value = "Q3 Report";
    const docsApp = makeElement(doc, "div");
    docsApp.setAttribute("data-gb-app", "docs");
    const article = makeElement(doc, "article", null, docsApp);
    article.setAttribute("data-doc-id", "doc-1");
    article.setAttribute("data-title", "Q3 Report");

    const sheetApp = makeElement(doc, "div");
    sheetApp.setAttribute("data-gb-app", "sheets");
    const sheetName = makeElement(doc, "input", "sheetName", sheetApp);
    sheetName.value = "Budget";

    const instance = { loadedSheet: { id: "wb-1", name: "Budget" }, worksheetIndex: 0 };
    sandbox.SheetDefaults = {
        parseCellRef() { return { row: 1, col: 1 }; },
        pendingWrites: new Map(),
        dirtyRevisions: new Map(),
        WORKSHEET_INDEX: 0,
        getActiveSheetInstance() { return instance; },
        getSheetInstance() { return instance; },
        currentSheetId() { return "wb-1"; },
    };
    sandbox.SheetDefaults.pendingWrites.set("wb-1", new Set());
    sandbox.saveSheet = function () { return Promise.resolve(false); };

    vm.runInContext(read("botui/ui/suite/js/gb-modal.js"), sandbox, { filename: "gb-modal.js" });

    vm.runInContext(read(STYLE), sandbox, { filename: path.basename(STYLE) });
    vm.runInContext(read(FIELDS), sandbox, { filename: path.basename(FIELDS) });
    vm.runInContext(read(CORE), sandbox, { filename: path.basename(CORE) });
    vm.runInContext(read(DOCS_SAVE), sandbox, { filename: path.basename(DOCS_SAVE) });
    vm.runInContext(read(SHEET_API), sandbox, { filename: path.basename(SHEET_API) });
    sandbox.bindDocsClose(article);

    return {
        sandbox,
        doc,
        docsApp,
        article,
        sheetApp,
        docId: "doc-1",
        sheetId: "wb-1",
        writes: sandbox.SheetDefaults.pendingWrites,
    };
}

function dialogOf(doc) {
    return doc.querySelector("dialog.office-task");
}

async function openShell(sandbox, options) {
    const promise = sandbox.GBOfficeTaskDialog.open(options);
    await settle();
    return { promise, dialog: dialogOf(sandbox.document) };
}

(async function main() {
    const env = boot();
    const { sandbox, doc } = env;
    await step("task shell exposes a name, description, danger primary and explicit actions", async () => {
        const trigger = makeElement(doc, "button", "docs-close-trigger");
        trigger.textContent = "close";
        trigger.focus();
        const opened = await openShell(sandbox, {
            id: "docs-close-doc-1",
            title: "Close document?",
            description: "Q3 Report — Changes were not saved. Closing now discards them.",
            confirmLabel: "Close without saving",
            cancelLabel: "Keep editing",
            destructive: true,
        });
        const dlg = opened.dialog;
        assert(dlg, "dialog was not rendered");
        assert.equal(dlg.getAttribute("role"), "dialog");
        assert.equal(dlg.getAttribute("aria-modal"), "true");
        const title = doc.getElementById(dlg.getAttribute("aria-labelledby"));
        assert.equal(title.textContent, "Close document?");
        const description = doc.getElementById(dlg.getAttribute("aria-describedby"));
        assert(description.textContent.indexOf("Q3 Report") >= 0);
        const closeBtn = dlg.querySelector(".office-task__close");
        assert.equal(closeBtn.getAttribute("aria-label"), "Close");
        const primary = dlg.querySelector(".office-task__primary");
        const cancel = dlg.querySelector(".office-task__cancel");
        assert.equal(primary.textContent, "Close without saving");
        assert(primary.classList.contains("office-task__primary--danger"));
        assert.equal(cancel.textContent, "Keep editing");
        assert.equal(doc.activeElement, cancel, "destructive task must start on Cancel");
        keyEvent(closeBtn, "Tab", true);
        assert.equal(doc.activeElement, primary, "Shift+Tab from the first control wraps");
        keyEvent(primary, "Tab", false);
        assert.equal(doc.activeElement, closeBtn, "Tab from the last control wraps");
        cancel.click();
        assert.equal(await opened.promise, null);
        assert.equal(dialogOf(doc), null);
        assert.equal(doc.activeElement, trigger, "focus must return to the trigger");
    });
    await step("Escape dismisses without confirming and restores focus", async () => {
        const trigger = makeElement(doc, "button", "escape-trigger");
        trigger.focus();
        const opened = await openShell(sandbox, {
            title: "Close spreadsheet?",
            description: "Budget — Changes could not be saved.",
            confirmLabel: "Close without saving",
            destructive: true,
        });
        keyEvent(opened.dialog, "Escape");
        await settle();
        assert.equal(await opened.promise, null);
        assert.equal(dialogOf(doc), null);
        assert.equal(doc.activeElement, trigger);
    });
    await step("async confirm marks aria-busy, blocks a second submit and resolves the values", async () => {
        let resolveConfirm = null;
        let calls = 0;
        const opened = await openShell(sandbox, {
            title: "Save document",
            confirmLabel: "Save",
            onConfirm(values) {
                calls += 1;
                assert.equal(values.name, "Draft");
                return new Promise((resolve) => { resolveConfirm = resolve; });
            },
            fields: [{ name: "name", label: "File name", value: "Draft" }],
        });
        const dlg = opened.dialog;
        const primary = dlg.querySelector(".office-task__primary");
        const cancel = dlg.querySelector(".office-task__cancel");
        primary.click();
        await settle();
        assert.equal(calls, 1);
        assert.equal(dlg.getAttribute("aria-busy"), "true");
        assert.equal(primary.disabled, true);
        assert.equal(cancel.disabled, true);
        assert.equal(primary.textContent, "Working…");
        primary.click();
        primary.click();
        await settle();
        assert.equal(calls, 1, "duplicate submits must be ignored");
        resolveConfirm(true);
        await settle();
        const result = await opened.promise;
        assert(result && result.confirmed === true);
        assert.equal(result.values.name, "Draft");
        assert.equal(dialogOf(doc), null);
        assert.equal(dlg.getAttribute("aria-busy"), "true", "busy state is reported until removal");
    });
    await step("validation is announced next to the field and blocks onConfirm", async () => {
        let confirmations = 0;
        const opened = await openShell(sandbox, {
            title: "Insert link",
            confirmLabel: "Insert link",
            fields: [{
                name: "url",
                label: "Link address",
                placeholder: "https://",
                hint: "Full address, including https://",
            }],
            validate(values) {
                if (!values.url) return "Enter a valid URL.";
                return null;
            },
            onConfirm() {
                confirmations += 1;
                return true;
            },
        });
        const dlg = opened.dialog;
        const input = dlg.querySelector("input");
        const primary = dlg.querySelector(".office-task__primary");
        primary.click();
        await settle();
        assert.equal(confirmations, 0);
        const status = dlg.querySelector(".office-task__status");
        assert.equal(status.hidden, false);
        assert.equal(status.textContent, "Enter a valid URL.");
        assert.equal(input.getAttribute("aria-invalid"), "true");
        assert.equal(input.getAttribute("aria-describedby").indexOf("-error") >= 0, true);
        const fieldError = dlg.querySelector(".office-task__field-error");
        assert.equal(fieldError.hidden, false);
        assert.equal(fieldError.textContent, "Enter a valid URL.");
        input.value = "https://example.com/report";
        input.dispatchEvent({ type: "input", target: input });
        assert.equal(input.getAttribute("aria-invalid"), "false");
        primary.click();
        await settle();
        assert.equal(confirmations, 1);
        const result = await opened.promise;
        assert.equal(result.values.url, "https://example.com/report");
    });
    await step("a rejected confirm keeps entered values and avoids raw HTTP text", async () => {
        const opened = await openShell(sandbox, {
            title: "Save document",
            confirmLabel: "Save",
            fields: [{ name: "name", label: "File name", value: "Draft" }],
            onConfirm() {
                return Promise.reject(new Error("HTTP 500 from /api/docs/save"));
            },
        });
        const dlg = opened.dialog;
        const input = dlg.querySelector("input");
        const primary = dlg.querySelector(".office-task__primary");
        primary.click();
        await settle();
        assert(dialogOf(doc), "dialog must stay open after a failure");
        assert.equal(input.value, "Draft");
        const status = dlg.querySelector(".office-task__status");
        assert.equal(status.hidden, false);
        assert.equal(status.textContent, "An unexpected error occurred. Please try again.");
        assert.equal(primary.disabled, false);
        assert.equal(primary.textContent, "Save");
        dlg.querySelector(".office-task__cancel").click();
        assert.equal(await opened.promise, null);
    });
    await step("Docs names the document and Cancel keeps the pending write", async () => {
        sandbox.docsWrites.set(env.docId, { failed: true, sourceUnchanged: false });
        const closing = env.docsApp.gbBeforeClose();
        await settle();
        const dlg = doc.querySelector(".gb-modal");
        assert(dlg, "Docs did not open the save-and-close dialog");
        assert.equal(doc.getElementById(dlg.getAttribute("aria-labelledby")).textContent, "Close document?");
        const description = doc.getElementById(dlg.getAttribute("aria-describedby")).textContent;
        assert(description.indexOf("Q3 Report") >= 0);
        assert(description.indexOf("Changes were not saved") >= 0);
        assert.equal(dlg.querySelector("[data-gb-modal-accept]").textContent, "Close without saving");
        assert.equal(dlg.querySelector("[data-gb-modal-cancel]").textContent, "Keep editing");
        dlg.querySelector("[data-gb-modal-cancel]").click();
        assert.equal(await closing, false);
        assert.equal(sandbox.docsWrites.has(env.docId), true);
    });
    await step("Docs confirm closes once and clears the pending write", async () => {
        const closing = env.docsApp.gbBeforeClose();
        await settle();
        const dlg = doc.querySelector(".gb-modal");
        assert(dlg, "Docs did not reopen the save-and-close dialog");
        dlg.querySelector("[data-gb-modal-accept]").click();
        assert.equal(await closing, true);
        assert.equal(sandbox.docsWrites.has(env.docId), false);
    });
    await step("Docs degraded save says the original file was not updated", async () => {
        sandbox.docsWrites.set(env.docId, { failed: false, sourceUnchanged: true });
        const closing = env.docsApp.gbBeforeClose();
        await settle();
        const dlg = doc.querySelector(".gb-modal");
        const description = doc.getElementById(dlg.getAttribute("aria-describedby")).textContent;
        assert(description.indexOf("original file was not updated") >= 0);
        dlg.querySelector("[data-gb-modal-cancel]").click();
        assert.equal(await closing, false);
        assert.equal(sandbox.docsWrites.has(env.docId), true);
        sandbox.docsWrites.delete(env.docId);
    });
    await step("Sheets names the spreadsheet, shows the failed save and Cancel keeps the write", async () => {
        const closing = env.sheetApp.gbBeforeClose();
        await settle();
        const dlg = doc.querySelector(".gb-modal");
        assert(dlg, "Sheets did not open the save-and-close dialog");
        assert.equal(doc.getElementById(dlg.getAttribute("aria-labelledby")).textContent, "Close spreadsheet?");
        const description = doc.getElementById(dlg.getAttribute("aria-describedby")).textContent;
        assert(description.indexOf("Budget") >= 0);
        assert(description.indexOf("could not be saved") >= 0);
        assert.equal(dlg.querySelector("[data-gb-modal-accept]").textContent, "Close without saving");
        assert.equal(dlg.querySelector("[data-gb-modal-cancel]").textContent, "Keep editing");
        dlg.querySelector("[data-gb-modal-cancel]").click();
        assert.equal(await closing, false);
        assert.equal(env.writes.has(env.sheetId), true);
    });
    await step("Sheets confirm closes and a successful save skips the dialog", async () => {
        let closing = env.sheetApp.gbBeforeClose();
        await settle();
        const confirmDlg = doc.querySelector(".gb-modal");
        confirmDlg.querySelector("[data-gb-modal-accept]").click();
        assert.equal(await closing, true);
        assert.equal(doc.querySelector(".gb-modal"), null);

        env.sandbox.saveSheet = function () { return Promise.resolve(true); };
        env.writes.delete(env.sheetId);
        closing = env.sheetApp.gbBeforeClose();
        await settle();
        assert.equal(await closing, true);
        assert.equal(doc.querySelector(".gb-modal"), null);
    });
    await step("Sheets discloses a throwing save instead of closing silently", async () => {
        env.writes.set(env.sheetId, new Set());
        env.sandbox.saveSheet = function () { throw new Error("offline"); };
        const closing = env.sheetApp.gbBeforeClose();
        await settle();
        const dlg = doc.querySelector(".gb-modal");
        assert(dlg, "a throwing save must still ask before discarding");
        assert(doc.getElementById(dlg.getAttribute("aria-describedby")).textContent.indexOf("could not be saved") >= 0);
        dlg.querySelector("[data-gb-modal-cancel]").click();
        assert.equal(await closing, false);
        assert.equal(env.writes.has(env.sheetId), true);
    });
    await step("Sheet Retry awaits another save before closing", async () => {
        let attempts = 0;
        env.sandbox.saveSheet = async function () {
            attempts += 1;
            if (attempts === 1) return false;
            env.writes.delete(env.sheetId);
            return true;
        };
        const closing = env.sheetApp.gbBeforeClose();
        await settle();
        const dlg = doc.querySelector(".gb-modal");
        assert.equal(doc.activeElement, dlg.querySelector("[data-gb-modal-cancel]"));
        dlg.querySelector("[data-gb-modal-retry]").click();
        assert.equal(await closing, true);
        assert.equal(attempts, 2);
    });

    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
})();
