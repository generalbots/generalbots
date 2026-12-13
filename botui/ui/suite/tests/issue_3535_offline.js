#!/usr/bin/env node
"use strict";

// #3535 — the o365 app must report what `/api/o365/services` says, not infer a
// connection from a successful list or stamp "Last Sync" with `Date.now()`.
// This drives the shipped modules through a tiny DOM; no server or browser.

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const SUITE = path.resolve(__dirname, "..");

function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
        text = text.split("{ $" + name + " }").join(String(params[name]));
    });
    return text;
}

class E {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.attributes = {};
        this.className = "";
        this.children = [];
        this.listeners = {};
        this.options = [];
        this.value = "";
        this.textContent = "";
        this.disabled = false;
        this.hidden = false;
        this.style = {};
        this.classList = {
            _o: this,
            add(name) { this._o.className = (String(this._o.className) + " " + name).trim(); },
            remove(name) { this._o.className = (" " + this._o.className + " ").replace(" " + name + " ", " ").trim(); },
            toggle(name, force) { if (force === false) this.remove(name); else if (force === true) this.add(name); else if (this.contains(name)) this.remove(name); else this.add(name); },
            contains(name) { return (" " + this._o.className + " ").indexOf(" " + name + " ") !== -1; },
        };
    }
    setAttribute(name, value) { this.attributes[name] = String(value); if (name === "id") this.id = String(value); }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    removeAttribute(name) { delete this.attributes[name]; }
    addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
    insertBefore(child, before) {
        child.parentNode = this;
        const at = this.children.indexOf(before);
        if (at === -1) this.children.push(child); else this.children.splice(at, 0, child);
        return child;
    }
    remove() { if (this.parentNode) this.parentNode.children = this.parentNode.children.filter((node) => node !== this); }
    click() { const event = { target: this, currentTarget: this, preventDefault() {}, stopPropagation() {} }; (this.listeners.click || []).forEach((h) => h(event)); }
    get firstChild() { return this.children[0] || null; }
    focus() {}
    closest() { return null; }
    querySelector() { return null; }
    querySelectorAll() { return []; }
    get innerHTML() { return this.textContent; }
    set innerHTML(value) { this.textContent = String(value); }
}

function makeDocument() {
    const ids = {};
    const document = {
        readyState: "complete",
        body: new E("body"),
        _listeners: {},
        createElement(tag) { return new E(tag); },
        getElementById(id) { return ids[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        addEventListener(type, handler) { (document._listeners[type] = document._listeners[type] || []).push(handler); },
        register(id, element) { element.id = id; element.setAttribute("id", id); ids[id] = element; return element; },
        find(id) {
            const roots = Object.keys(ids).map((key) => ids[key]);
            const visit = (node) => {
                if (!node) return null;
                if (node.id === id) return node;
                for (const child of node.children || []) {
                    const found = visit(child);
                    if (found) return found;
                }
                return null;
            };
            for (const root of roots) {
                const found = visit(root);
                if (found) return found;
            }
            return null;
        },
    };
    return document;
}

function servicesPayload() {
    return {
        services: [
            {
                service: "sharepoint", label: "SharePoint", state: "not_configured",
                configured: false, sync_mode: "on_demand", account: null,
                last_sync: null, last_item_at: "2026-12-01T08:00:00Z", items: 5,
                last_error: null, sync_minutes: null,
            },
            {
                service: "calendar", label: "Calendar", state: "not_synced",
                configured: true, sync_mode: "none", account: "user@example.org",
                last_sync: null, last_item_at: null, items: 3, last_error: null,
                sync_minutes: null,
            },
            {
                service: "onedrive", label: "OneDrive", state: "connected",
                configured: true, sync_mode: "change_feed", account: "user@example.org",
                last_sync: "2026-12-13T10:00:00Z", last_item_at: "2026-12-13T09:59:00Z",
                items: 42, last_error: null, sync_minutes: 30,
            },
            {
                service: "teams", label: "Teams", state: "not_connected",
                configured: true, sync_mode: "none", account: null,
                last_sync: null, last_item_at: null, items: 0, last_error: null,
                sync_minutes: null,
            },
        ],
    };
}

function boot(options) {
    const settings = options || {};
    const document = makeDocument();
    const root = new E("div");
    root.setAttribute("data-gb-app", "o365");
    document.querySelector = (selector) => selector === '[data-gb-app="o365"]' ? root : null;
    ["sharepoint", "calendar", "onedrive", "teams"].forEach((tab) => {
        document.register("panel-" + tab, new E("div"));
    });
    ["stat-sites", "stat-events", "stat-files", "stat-teams", "stat-files-label"].forEach((id) => document.register(id, new E("span")));
    ["settings-account", "settings-status", "settings-sync", "settings-services", "sharepoint-grid", "calendar-grid", "onedrive-tbody", "onedrive-breadcrumb"].forEach((id) => document.register(id, new E("div")));
    const driveSelect = new E("select");
    driveSelect.options = ["5", "15", "30", "60"].map((value) => {
        const option = new E("option");
        option.value = value;
        return option;
    });
    document.register("sync-onedrive", driveSelect);
    const statValues = [];
    const feedback = [];
    const calls = [];
    const kit = {
        escapeHtml: (value) => String(value == null ? "" : value),
        showFeedback(app, message, type) { feedback.push({ app, message, type }); },
        setStatValues(values) { statValues.push(values); },
        getAuthToken() { return "token"; },
        download() {}, showModal() {}, hideModal() {},
        apiCall: async (appId, url) => {
            calls.push(url);
            if (/\/api\/o365\/services$/.test(url)) {
                return settings.services === undefined ? servicesPayload() : settings.services;
            }
            if (/\/api\/o365\/settings$/.test(url)) {
                return settings.legacy === undefined
                    ? { connected: true, account: "user@example.org", last_sync: "2026-12-13T10:00:00Z" }
                    : settings.legacy;
            }
            if (/\/api\/o365\/sync$/.test(url)) return { provider: "onedrive", upserted: 2, error: settings.syncError || null };
            if (/\/api\/o365\/settings\/sync$/.test(url)) return { applied: settings.syncApplied !== false };
            return [];
        },
        apiRaw: async () => ({ json: async () => ({}) }),
    };
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        GBAppKit: kit,
        GBModal: { confirm() {}, alert() {} },
        gbFormatDateTime: (date) => date.toISOString(),
        gbT: t,
        location: { assign() {} },
        setTimeout() { return 0; },
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("o365/o365-status.js"), context, { filename: "o365/o365-status.js" });
    vm.runInContext(src("o365/o365.js"), context, { filename: "o365/o365.js" });
    return { app: sandbox._o365, document, root, statValues, feedback, calls, driveSelect };
}

function textOf(document, id) {
    const node = document.getElementById(id) || (document.find ? document.find(id) : null);
    return node ? String(node.textContent || "") : "";
}

function testServicesAreReportedHonestly() {
    const booted = boot();
    return flush().then(() => {
        if (process.env.GB_DEBUG_3535) console.log("calls", booted.calls);
        const sharepoint = textOf(booted.document, "o365-conn-sharepoint");
        assert(/Not configured on this deployment/.test(sharepoint),
            "SharePoint reports the deployment has no client, got: " + sharepoint);
        assert(!/Connected/.test(sharepoint), "an unconfigured service is not called connected");

        const drive = textOf(booted.document, "o365-conn-onedrive");
        assert(/Connected/.test(drive), "OneDrive is connected, got: " + drive);
        assert(/2026-12-13T10:00:00.000Z/.test(drive), "the server last-sync time is shown, got: " + drive);
        assert(/42 items/.test(drive), "the stored row count is shown, got: " + drive);

        const calendar = textOf(booted.document, "o365-conn-calendar");
        assert(/Not synced by this deployment/.test(calendar),
            "Calendar is not presented as synced, got: " + calendar);
        assert(/3 items/.test(calendar), "stored calendar rows are still counted, got: " + calendar);
        assert(/Never/.test(calendar), "a service with no sync records no last sync, got: " + calendar);

        const teams = textOf(booted.document, "o365-conn-teams");
        assert(/Not connected/.test(teams), "Teams reports not connected, got: " + teams);

        const latest = booted.statValues[booted.statValues.length - 1] || {};
        assert.strictEqual(latest["stat-files"], "42", "the Drive stat uses the server count, not the folder listing");
        assert.strictEqual(latest["stat-sites"], "5", "the SharePoint stat uses the stored count");
        assert.strictEqual(latest["stat-events"], "3", "the Calendar stat uses the stored count");

        const services = textOf(booted.document, "settings-services");
        assert(/SharePoint/.test(services) && /OneDrive/.test(services) && /Calendar/.test(services) && /Teams/.test(services),
            "the Settings list names every service, got: " + services);
        assert(/Not configured on this deployment/.test(services), "the Settings list carries the real state");
        assert(/42 items/.test(services), "the Settings list carries the stored count");
        assert.strictEqual(booted.driveSelect.value, "30", "the Drive frequency comes from the connection row");
    });
}

function testListSuccessDoesNotFakeConnection() {
    const booted = boot({ services: { services: [] } });
    return flush().then(() => {
        const drive = textOf(booted.document, "o365-conn-onedrive");
        assert(!/Connected/.test(drive), "an empty service payload cannot claim a connection, got: " + drive);
        const services = textOf(booted.document, "settings-services");
        assert(/Status unavailable/.test(services), "an empty payload is reported as unavailable, got: " + services);
    });
}

function testFailedServicesRequestIsUnavailable() {
    const booted = boot({ services: null });
    return flush().then(() => {
        const drive = textOf(booted.document, "o365-conn-onedrive");
        assert(!/Connected/.test(drive), "a failed services request cannot leave a connected label, got: " + drive);
        assert(/Status unavailable/.test(drive), "the bar explains the status is unavailable, got: " + drive);
        const services = textOf(booted.document, "settings-services");
        assert(/Status unavailable/.test(services), "the Settings list explains the status is unavailable, got: " + services);
    });
}

function testSyncReportsFailure() {
    const booted = boot({ syncError: "OneDrive is not connected" });
    return flush().then(() => booted.app.syncNow()).then(() => flush()).then(() => {
        assert(booted.feedback.some((item) => item.type === "error" && /Sync did not complete/.test(item.message)),
            "a failed sync is reported instead of a success toast");
    });
}

function testFrequencyRefusalIsReported() {
    const booted = boot({ syncApplied: false });
    return flush().then(() => booted.app.updateSync("calendar", 15)).then(() => flush()).then(() => {
        assert(booted.feedback.some((item) => item.type === "error" && /not available/.test(item.message)),
            "a setting the server did not apply is reported");
    });
}

async function main() {
    await testServicesAreReportedHonestly();
    await testListSuccessDoesNotFakeConnection();
    await testFailedServicesRequestIsUnavailable();
    await testSyncReportsFailure();
    await testFrequencyRefusalIsReported();
    console.log("issue #3535 offline: PASS (service state, stored counts, last sync, unavailable states, sync failure)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
