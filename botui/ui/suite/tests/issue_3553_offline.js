#!/usr/bin/env node
"use strict";

/*
 * #3553 — campaign editing must never open a blocking browser dialog, and the
 * guard must fail on new executable alert/confirm/prompt calls.
 *
 * The list actions run against a tiny DOM with the real inline script from
 * campaigns.html; the guard runs against the real repository and a synthetic
 * fixture. Offline only: no server, browser, network or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3553_offline.js
 */

const fs = require("fs");
const os = require("os");
const path = require("path");
const vm = require("vm");
const { spawnSync } = require("child_process");
const h = require("./shared_ui_harness");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.resolve(__dirname, "..");
const GUARD = path.join(ROOT, "scripts/check_native_dialogs.py");
const CAMPAIGN_FILES = [
    "js/campaigns/05_actions.js",
    "js/campaigns/06_ai.js",
    "js/campaigns/07_media.js",
    "js/campaigns/99_init.js",
];

function read(rel) { return fs.readFileSync(path.join(SUITE, rel), "utf8"); }

function inlineScript() {
    const html = read("campaigns/campaigns.html");
    const blocks = html.match(/<script>([\s\S]*?)<\/script>/g) || [];
    const block = blocks.filter((item) => item.indexOf("function saveList") !== -1)[0];
    h.assert(block, "campaigns.html keeps the list actions inline");
    return block.replace(/^<script>/, "").replace(/<\/script>$/, "");
}

function element(id) {
    const node = {
        id: id, value: "", _text: "", _html: "", hidden: false, disabled: false,
        style: {}, _attrs: {}, focused: false, children: [], _listeners: {},
        setAttribute(name, value) { this._attrs[name] = String(value); },
        getAttribute(name) {
            return Object.prototype.hasOwnProperty.call(this._attrs, name) ? this._attrs[name] : null;
        },
        removeAttribute(name) { delete this._attrs[name]; },
        classList: { toggle() {}, add() {}, remove() {} },
        addEventListener(type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); },
        focus() { this.focused = true; },
        reset() { this.value = ""; },
        querySelector() { return null; },
        appendChild(child) { this.children.push(child); return child; },
    };
    Object.defineProperty(node, "textContent", {
        get() { return this._text; },
        set(value) { this._text = String(value); },
    });
    Object.defineProperty(node, "innerHTML", {
        get() { return this._html; },
        set(value) { this._html = String(value); },
    });
    return node;
}

function escapeElement() {
    const node = { _text: "" };
    Object.defineProperty(node, "textContent", { set(value) { node._text = String(value); } });
    Object.defineProperty(node, "innerHTML", {
        get() {
            return node._text.replace(/&/g, "&amp;").replace(/</g, "&lt;")
                .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
        },
    });
    return node;
}

function boot() {
    const ids = {};
    ["list-modal", "list-modal-title", "list-form", "list-modal-status", "list-name",
        "list-type", "list-query", "lists-status", "listsList", "list-save-btn"]
        .forEach((id) => { ids[id] = element(id); });
    ids["list-type"].value = "static";
    ids["list-modal"].style.display = "flex";
    const newList = element("new-list");
    const calls = [];
    const dialogs = [];
    let confirmAnswer = false;
    let apiHandler = () => Promise.resolve([]);
    const document = {
        readyState: "loading",
        getElementById(id) { return ids[id] || null; },
        createElement() { return escapeElement(); },
        querySelector(selector) { return selector === "#lists-view .btn-primary" ? newList : null; },
        addEventListener() {},
    };
    const sandbox = {
        document: document, console: { log() {}, warn() {}, error() {} },
        JSON: JSON, Date: Date, Promise: Promise, String: String, Object: Object,
        Array: Array, encodeURIComponent: encodeURIComponent,
        setTimeout: setTimeout, clearTimeout: clearTimeout,
        setInterval: setInterval, clearInterval: clearInterval,
        alert() { throw new Error("native alert opened"); },
        confirm() { throw new Error("native confirm opened"); },
        prompt() { throw new Error("native prompt opened"); },
        gbT(key, fallback, params) {
            let text = fallback == null ? key : String(fallback);
            Object.keys(params || {}).forEach((name) => {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        },
        GBModal: {
            confirm(message, options) {
                dialogs.push({ message: message, options: options });
                return Promise.resolve(confirmAnswer);
            },
        },
        GBToasts: { show() {} },
        apiFetch(pathname, options) {
            calls.push({ path: pathname, options: options || {} });
            return apiHandler(pathname, options || {});
        },
    };
    sandbox.window = sandbox;
    vm.runInNewContext(inlineScript(), sandbox, { filename: "campaigns.html" });
    return {
        ids: ids, newList: newList, calls: calls, dialogs: dialogs, sandbox: sandbox,
        setConfirm(value) { confirmAnswer = value; },
        setApi(handler) { apiHandler = handler; },
    };
}

function trigger() {
    const card = {
        querySelector(selector) {
            if (selector === ".campaign-card-title") return { textContent: "Newsletter" };
            if (selector === ".campaign-card-meta") return { textContent: "12 members" };
            return null;
        },
    };
    return { closest(selector) { return selector === ".campaign-card" ? card : null; } };
}

function count(calls, method) {
    return calls.filter((call) => call.options.method === method).length;
}

h.test("the guard passes on the campaign tree and catches a deliberately inserted dialog", () => {
    const selfTest = spawnSync("python3", [GUARD, "--self-test"], { cwd: ROOT, encoding: "utf8" });
    h.assert(selfTest.status === 0, selfTest.stdout + selfTest.stderr);
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "issue3553-"));
    const suite = path.join(tmp, "botui", "ui", "suite");
    const copied = ["campaigns/campaigns.html"].concat(CAMPAIGN_FILES);
    copied.forEach((file) => {
        const dest = path.join(suite, file);
        fs.mkdirSync(path.dirname(dest), { recursive: true });
        fs.copyFileSync(path.join(SUITE, file), dest);
    });
    const fixture = path.join(suite, "fixture.js");
    fs.writeFileSync(fixture, 'GBModal.alert("themed");\n', "utf8");
    const clean = spawnSync("python3", [GUARD, "--check", "--root", tmp], { encoding: "utf8" });
    h.assert(clean.status === 0, clean.stdout + clean.stderr);
    fs.writeFileSync(fixture, 'window.alert("synthetic");\n', "utf8");
    const caught = spawnSync("python3", [GUARD, "--check", "--root", tmp], { encoding: "utf8" });
    h.assert(caught.status === 1, "the guard missed a synthetic window.alert");
    h.assert(caught.stdout.indexOf("fixture.js:1") !== -1, caught.stdout);
});

h.test("campaign editing has no native-alert call sites or informational alerts", () => {
    CAMPAIGN_FILES.forEach((file) => {
        const text = read(file);
        ["alert(", "confirm(", "prompt("].forEach((call) => {
            h.assert(text.indexOf("window." + call) === -1, file + " calls window." + call);
            h.assert(text.indexOf("globalThis." + call) === -1, file + " calls globalThis." + call);
        });
        h.assert(text.indexOf("GBModal.alert(") === -1, file + " still uses a blocking alert");
    });
    const actions = read("js/campaigns/05_actions.js");
    h.assert(actions.indexOf("campaignsNotify(summary)") !== -1, "publish reports through the inline status");
});

h.test("an empty list name focuses the field and keeps the modal open", () => {
    const app = boot();
    app.ids["list-modal-status"].hidden = true;
    return app.sandbox.saveList().then(() => {
        h.assert(app.calls.length === 0, "no request is sent");
        h.assert(app.ids["list-name"].focused, "the invalid field is focused");
        h.assert(app.ids["list-modal-status"].hidden === false, "validation stays visible");
        h.assert(/required/i.test(app.ids["list-modal-status"].textContent), "the error names the field");
    });
});

h.test("a failed list save keeps the draft and re-enables retry", () => {
    const app = boot();
    app.ids["list-name"].value = "Newsletter";
    app.setApi(() => Promise.reject(new Error("offline")));
    return app.sandbox.saveList().then(() => {
        h.assert(count(app.calls, "POST") === 1, "one save attempt");
        h.assert(app.ids["list-modal"].style.display === "flex", "the draft stays open");
        h.assert(app.ids["list-save-btn"].disabled === false, "retry is available");
        h.assert(app.ids["list-modal-status"].hidden === false, "the failure is persistent");
    });
});

h.test("a successful list save announces once and reloads the rows", () => {
    const app = boot();
    app.ids["list-name"].value = "Newsletter";
    app.setApi((pathname, options) => Promise.resolve(options.method === "POST" ? {} : []));
    return app.sandbox.saveList().then(() => {
        h.assert(count(app.calls, "POST") === 1, "one save mutation");
        h.assert(app.calls.filter((call) => call.path === "/api/xrm/lists" && !call.options.method).length === 1,
            "the list reloads: " + JSON.stringify(app.calls));
        h.assert(app.ids["list-modal"].style.display === "none", "the modal closes");
        h.assert(/created/i.test(app.ids["lists-status"].textContent), "the result is announced");
    });
});

h.test("cancelling list deletion sends no request", () => {
    const app = boot();
    app.setConfirm(false);
    return app.sandbox.deleteList("list-1", trigger()).then(() => {
        h.assert(app.dialogs.length === 1, "the suite dialog is used");
        h.assert(/Newsletter/.test(app.dialogs[0].message), "the item is named");
        h.assert(/12 members/.test(app.dialogs[0].message), "the impact is shown");
        h.assert(app.calls.length === 0, "cancel sends nothing");
    });
});

h.test("a double confirmation produces at most one mutation", () => {
    const app = boot();
    app.setConfirm(true);
    app.setApi((pathname, options) => Promise.resolve(options.method === "DELETE" ? {} : []));
    const first = app.sandbox.deleteList("list-1", trigger());
    const second = app.sandbox.deleteList("list-1", trigger());
    return Promise.all([first, second]).then(() => {
        h.assert(app.dialogs.length === 1, "one dialog");
        h.assert(count(app.calls, "DELETE") === 1, "one mutation");
    });
});

h.test("a failed deletion keeps the row and announces the error", () => {
    const app = boot();
    app.setConfirm(true);
    app.ids["listsList"].innerHTML = "existing row";
    app.setApi(() => Promise.reject(new Error("offline")));
    return app.sandbox.deleteList("list-1", trigger()).then(() => {
        h.assert(app.ids["listsList"].innerHTML === "existing row", "the row is preserved");
        h.assert(app.ids["lists-status"].hidden === false, "the error stays visible");
        h.assert(/failed/i.test(app.ids["lists-status"].textContent), "the failure is named");
        h.assert(count(app.calls, "GET") === 0, "no success reload");
    });
});

h.test("a successful deletion announces once and restores focus", () => {
    const app = boot();
    app.setConfirm(true);
    app.setApi((pathname, options) => Promise.resolve(options.method === "DELETE" ? {} : []));
    return app.sandbox.deleteList("list-1", trigger()).then(() => {
        h.assert(count(app.calls, "DELETE") === 1, "one mutation");
        h.assert(/deleted/i.test(app.ids["lists-status"].textContent), "the result is announced");
        h.assert(app.newList.focused, "focus moves to the surviving action");
    });
});

h.finish();
