#!/usr/bin/env node
"use strict";

/*
 * #3493 — offline contract for reviewing one remembered item before saving.
 *
 * Covers the acceptance checks that can be exercised without a browser:
 *   1. Cancel restores the saved text; a failed save keeps the draft.
 *   2. Forget waits for the service before removing the row; a failed load is
 *      never rendered as an empty list.
 *   3. Reopening the window re-runs the modules without losing the selection.
 *   4. The Chat reference is re-checked through the single-item route.
 *   5. The narrow floating-window layout and locale keys are wired.
 *
 * Run: node botui/ui/suite/tests/issue_3493_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function escapeHtml(value) {
    return String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}

function classList() {
    const values = new Set();
    return {
        add(name) { values.add(name); },
        remove(name) { values.delete(name); },
        toggle(name, on) { if (on === undefined) on = !values.has(name); if (on) values.add(name); else values.delete(name); },
        contains(name) { return values.has(name); }
    };
}

class El {
    constructor(id) {
        this.id = id || "";
        this.attributes = {};
        this.children = [];
        this.listeners = {};
        this.dataset = {};
        this.hidden = false;
        this.disabled = false;
        this.value = "";
        this.checked = false;
        this.isConnected = true;
        this.classList = classList();
        this._html = "";
        this._text = "";
        this._parts = {};
    }
    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "id") this.id = String(value);
        if (name.indexOf("data-") === 0) {
            this.dataset[name.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = String(value);
        }
    }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name); }
    removeAttribute(name) { delete this.attributes[name]; }
    addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
    appendChild(child) { this.children.push(child); return child; }
    remove() { this.isConnected = false; }
    focus() { document.activeElement = this; }
    contains() { return true; }
    click() {}
    closest() { return null; }
    get textContent() { return this._text; }
    set textContent(value) { this._text = String(value == null ? "" : value); this._html = escapeHtml(value); }
    get innerHTML() { return this._html; }
    set innerHTML(value) {
        this._html = String(value == null ? "" : value);
        this._parts = {};
        const names = ["data-mem-before", "data-mem-after", "data-mem-forget-box", "data-mem-save",
            "data-mem-cancel", "data-mem-forget", "data-mem-forget-confirm", "data-mem-forget-cancel"];
        for (const name of names) {
            if (this._html.indexOf(name) === -1) continue;
            const part = new El();
            part.setAttribute(name, "1");
            this._parts["[" + name + "]"] = part;
        }
        const text = /<textarea[^>]*id="mem-detail-text"[^>]*>([\s\S]*?)<\/textarea>/.exec(this._html);
        if (text) {
            const textarea = new El("mem-detail-text");
            textarea.value = text[1].replace(/&lt;/g, "<").replace(/&gt;/g, ">")
                .replace(/&quot;/g, '"').replace(/&amp;/g, "&");
            this._parts["#mem-detail-text"] = textarea;
        }
        const compare = /<div class="mem-compare" id="mem-compare"/.test(this._html);
        if (compare) {
            const box = new El("mem-compare");
            box.hidden = /id="mem-compare" hidden/.test(this._html);
            box._parts = this._parts;
            box.querySelector = function (selector) { return this._parts[selector] || null; };
            this._parts["#mem-compare"] = box;
        }
    }
    querySelector(selector) {
        if (selector === ".gb-assist-panel") return null;
        if (this._parts[selector]) return this._parts[selector];
        if (selector.indexOf("[data-mem-pin=") === 0) return null;
        return null;
    }
    querySelectorAll(selector) {
        if (selector === "[data-mem-icon]") return [];
        if (selector === "[data-mem-row]") {
            return (this._html.match(/data-mem-row="[^"]*"/g) || []).map((raw) => {
                const row = new El();
                row.setAttribute("data-mem-row", raw.slice(14, -1));
                return row;
            });
        }
        if (selector === ".mem-modal.open") return this.classList.contains("open") ? [this] : [];
        return [];
    }
}

function memoryDom() {
    const ids = {};
    const document = {
        activeElement: null,
        body: new El("body"),
        listeners: {},
        createElement(tag) { return new El(tag); },
        getElementById(id) {
            if (ids[id]) return ids[id];
            const detail = ids["mem-detail"];
            if (detail && detail._parts && detail._parts["#" + id]) return detail._parts["#" + id];
            return null;
        },
        querySelector(selector) {
            const detail = ids["mem-detail"];
            if (selector === ".mem-modal.open") {
                return ids["mem-modal"].classList.contains("open") ? ids["mem-modal"] : null;
            }
            if (detail && detail.querySelector) return detail.querySelector(selector);
            return null;
        },
        querySelectorAll(selector) {
            if (selector === ".mem-modal.open") {
                return ids["mem-modal"].classList.contains("open") ? [ids["mem-modal"]] : [];
            }
            if (selector === "[data-mem-row]") return ids["mem-list"].querySelectorAll(selector);
            return [];
        },
        addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
    };
    for (const id of ["memory-app", "mem-state", "mem-list", "mem-count", "mem-source-filter",
        "mem-kind-chips", "mem-date-filter", "mem-search", "mem-add", "mem-save-item", "mem-modal",
        "mem-form", "mem-f-content", "mem-f-kind", "mem-ask", "mem-export", "mem-import",
        "mem-import-report", "mem-import-modal", "mem-import-run", "mem-dry-run", "mem-import-file",
        "mem-detail"]) {
        const el = new El(id);
        if (id === "mem-modal" || id === "mem-import-modal") el.classList.remove("open");
        ids[id] = el;
    }
    ids["mem-form"].reset = function () {};
    ids["mem-import-file"].files = [];
    return { ids, document };
}

function storage() {
    const values = {};
    return {
        getItem(key) { return Object.prototype.hasOwnProperty.call(values, key) ? values[key] : null; },
        setItem(key, value) { values[key] = String(value); },
        removeItem(key) { delete values[key]; }
    };
}

function response(status, body) {
    return {
        ok: status >= 200 && status < 300,
        status,
        json() { return Promise.resolve(body); },
        text() { return Promise.resolve(JSON.stringify(body)); }
    };
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 14); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function boot(options) {
    const settings = options || {};
    const ids = memoryDom();
    const calls = [];
    const sandbox = {
        document: ids.document || null,
        window: null,
        console,
        Date,
        Promise,
        URLSearchParams,
        setTimeout,
        clearTimeout,
        localStorage: storage(),
        sessionStorage: storage(),
        fetch(url, request) {
            calls.push({ url: String(url), request: request || {} });
            if (typeof settings.fetch === "function") return settings.fetch(String(url), request || {});
            return Promise.resolve(response(200, { items: [], limit: 100 }));
        },
        gbT(key, fallback) { return fallback == null ? key : String(fallback); }
    };
    sandbox.window = sandbox;
    sandbox.document = Object.assign(ids.document, {});
    Object.keys(ids).forEach((key) => {
        if (key !== "document") sandbox.document[`el:${key}`] = ids[key];
    });
    sandbox.document.getElementById = (id) => ids[id] || null;
    const context = vm.createContext(sandbox);
    const files = ["botui/ui/suite/memory/memory-state.js",
        "botui/ui/suite/memory/memory-review.js",
        "botui/ui/suite/memory/memory-modals.js"];
    for (const file of files) vm.runInContext(read(file), context, { filename: file });
    return { context, ids, calls, idsDocument: sandbox.document };
}

const items = () => ([
    { id: "m1", kind: "fact", content: "First memory", source: "manual", pinned: false,
        created_at: "2026-12-13T10:00:00Z", updated_at: "2026-12-13T10:00:00Z" },
    { id: "m2", kind: "preference", content: "Second memory", source: "conversation:s1", pinned: false,
        created_at: "2026-12-13T11:00:00Z", updated_at: "2026-12-13T11:00:00Z" }
]);

const checks = [];
function check(name, run) { checks.push({ name, run }); }

check("cancel restores the saved text and hides the comparison", async () => {
    const booted = boot({ fetch: () => Promise.resolve(response(200, { items: items(), limit: 100 })) });
    await flush();
    const { context, ids } = booted;
    context.GBMemoryReview.select("m2");
    context.MemState.draft = "Edited text";
    context.updateCompare();
    assert.strictEqual(ids["mem-compare"].hidden, false, "the comparison opens for an edit");
    assert.strictEqual(ids["mem-before"].textContent, "Second memory", "before keeps the saved text");
    assert.strictEqual(ids["mem-after"].textContent, "Edited text", "after shows the draft");
    context.GBMemoryReview.cancel();
    assert.strictEqual(context.MemState.draft, "Second memory", "cancel restores the draft");
    assert.strictEqual(context.GBMemoryReview.compare(), undefined);
    assert.strictEqual(ids["mem-compare"].hidden, true, "cancel hides the comparison");
    assert.strictEqual(ids["mem-detail-text"].value, "Second memory", "cancel restores the field");
});

check("a failed save keeps the draft for retry", async () => {
    let fail = true;
    const booted = boot({
        fetch(url, request) {
            if (url.indexOf("/api/memory/items/m1") === 0 && request.method === "PUT") {
                return Promise.resolve(fail ? response(500, { error: "offline" })
                    : response(200, { memory: Object.assign({}, items()[0], { content: "Draft kept" }) }));
            }
            return Promise.resolve(response(200, { items: items(), limit: 100 }));
        }
    });
    await flush();
    const { context, ids } = booted;
    context.MemState.draft = "Draft kept";
    await context.memSaveDraft();
    assert.strictEqual(context.MemState.draft, "Draft kept", "the failed draft is retained");
    assert.strictEqual(context.MemState.items[0].content, "First memory", "the saved text is unchanged");
    assert(/Save failed/.test(ids["mem-state"].textContent), "the failure is shown inline");
    assert.strictEqual(ids["mem-detail-text"].value, "Draft kept", "the field still holds the draft");
    fail = false;
    await context.memSaveDraft();
    assert.strictEqual(context.MemState.items[0].content, "Draft kept", "retry saves the retained draft");
    assert(/Memory saved/.test(ids["mem-state"].textContent), "the success is shown inline");
});

check("forget waits for the service and reload confirms the removal", async () => {
    let removed = false;
    let resolveDelete = null;
    const booted = boot({
        fetch(url, request) {
            if (url.indexOf("/api/memory/items/m1") === 0 && request.method === "DELETE") {
                return new Promise((resolve) => {
                    resolveDelete = () => resolve(response(200, { status: "deleted" }));
                });
            }
            const list = items().filter((item) => !(removed && item.id === "m1"));
            return Promise.resolve(response(200, { items: list, limit: 100 }));
        }
    });
    await flush();
    const { context, ids } = booted;
    context.MemState.selectedId = "m1";
    context.MemState.draft = "First memory";
    const pending = context.memForgetSelected();
    assert.strictEqual(context.MemState.items.length, 2, "the row is not removed before the service answers");
    assert.strictEqual(ids["mem-detail"].dataset.state, "forgetting", "the panel exposes the busy state");
    resolveDelete();
    await pending;
    assert.strictEqual(context.MemState.items.length, 1, "the row is removed after confirmation");
    assert.strictEqual(context.MemState.items[0].id, "m2", "the next row is selected");
    assert.notStrictEqual(context.MemState.selectedId, "m1", "the forgotten row is no longer selected");
    removed = true;
    await context.loadItems();
    assert(!context.MemState.items.some((item) => item.id === "m1"), "a reload does not bring the row back");
});

check("a failed load is an error, not an empty list", async () => {
    const booted = boot({ fetch: () => Promise.resolve(response(500, { error: "offline" })) });
    await flush();
    const { ids } = booted;
    assert(/not an empty list/.test(ids["mem-list"].innerHTML), "the failure names itself");
    assert(!/No memories match/.test(ids["mem-list"].innerHTML), "the failure is not an empty filter");
    assert(ids["mem-state"].classList.contains("error"), "the status region carries the error");
});

check("reopening re-runs the modules and keeps the selection", async () => {
    const booted = boot({ fetch: () => Promise.resolve(response(200, { items: items(), limit: 100 })) });
    await flush();
    const { context, ids } = booted;
    context.GBMemoryReview.select("m2");
    const listeners = Object.keys(context.document.listeners).map((type) => context.document.listeners[type].length);
    for (const file of ["botui/ui/suite/memory/memory-state.js",
        "botui/ui/suite/memory/memory-review.js",
        "botui/ui/suite/memory/memory-modals.js"]) {
        vm.runInContext(read(file), context, { filename: file });
    }
    await flush();
    assert.strictEqual(context.MemState.selectedId, "m2", "the selection survives the reopen");
    assert.strictEqual(context.GBMemory.storedSelection(), "m2", "the selection is stored for a hard reload");
    const after = Object.keys(context.document.listeners).map((type) => context.document.listeners[type].length);
    assert.deepStrictEqual(after, listeners, "document listeners are not duplicated");
    assert(/Second memory/.test(ids["mem-detail"].innerHTML), "the detail panel is rebuilt");
});

check("the Chat reference is re-checked through the single-item route", async () => {
    let seen = "";
    const booted = boot({
        fetch(url) {
            if (url.indexOf("/api/memory/items/m2") === 0) {
                seen = url;
                return Promise.resolve(response(200, { memory: items()[1] }));
            }
            return Promise.resolve(response(200, { items: items(), limit: 100 }));
        }
    });
    await flush();
    const { context } = booted;
    context.MemState.selectedId = "m2";
    assert.strictEqual(await context.memRecheck(), true, "an existing row is allowed");
    assert.strictEqual(seen, "/api/memory/items/m2", "the check targets one row, not the whole list");
    context.MemState.selectedId = "gone";
    assert.strictEqual(await context.memRecheck(), false, "a removed row is refused");
});

check("the page, layout and catalogs carry the review wiring", () => {
    const html = read("botui/ui/suite/memory/memory.html");
    assert(html.indexOf('/suite/memory/memory-review.js') !== -1, "the review module is loaded");
    assert(html.indexOf("memory-state.js") < html.indexOf("memory-review.js"), "state loads first");
    assert(html.indexOf("memory-review.js") < html.indexOf("memory-modals.js"), "review loads before modals");
    const css = read("botui/ui/suite/memory/memory-review.css");
    assert(css.indexOf("@container (max-width: 680px)") !== -1, "a narrow floating window reflows");
    const api = read("botserver/crates/botmemory/src/api.rs");
    assert(api.indexOf("get(get_item)") !== -1, "the single-item GET route is registered");
    assert(api.indexOf("async fn get_item") !== -1, "the route has a handler");
    const store = read("botserver/crates/botmemory/src/store.rs");
    assert(store.indexOf("pub fn get_visible") !== -1, "the owner/branch lookup is in the store");
    for (const locale of LOCALES) {
        const catalog = read(`botlib/locales/${locale}/apps.ftl`);
        for (const key of ["memory-saving", "memory-forgetting", "memory-import-failed",
            "memory-import-invalid-file", "memory-export-failed"]) {
            assert(catalog.indexOf(`${key} =`) !== -1, `${locale} carries ${key}`);
        }
    }
});

(async () => {
    for (const item of checks) await item.run();
    console.log(`issue #3493 offline: PASS (${checks.length} checks)`);
})().catch((error) => { console.error(error && error.stack ? error.stack : error); process.exitCode = 1; });
