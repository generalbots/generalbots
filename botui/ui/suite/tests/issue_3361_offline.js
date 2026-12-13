#!/usr/bin/env node
"use strict";

// #3361 — offline contract check for five operations that cross the suite UI
// and botserver routes: Vault reveal masking, signed plugin upload, POS tax and
// order payload, o365 connect, and the time clock employee select. The shipped
// files are driven through a tiny DOM; no server, browser or network is used.

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
function source(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 8); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}
function translate(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

class Element {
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
        this.id = "";
        this.classList = {
            _owner: this,
            add(name) { this._owner.className = (String(this._owner.className || "") + " " + name).trim(); },
            remove(name) {
                this._owner.className = (" " + this._owner.className + " ")
                    .replace(" " + name + " ", " ").trim();
            },
            toggle(name, force) {
                if (force === false) this.remove(name);
                else if (force === true) this.add(name);
                else if (this.contains(name)) this.remove(name);
                else this.add(name);
            },
            contains(name) { return (" " + this._owner.className + " ").indexOf(" " + name + " ") !== -1; },
        };
    }
    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "id") this.id = String(value);
    }
    getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name)
            ? this.attributes[name]
            : null;
    }
    removeAttribute(name) {
        delete this.attributes[name];
    }
    addEventListener(type, handler) {
        (this.listeners[type] = this.listeners[type] || []).push(handler);
    }
    appendChild(child) {
        child.parentNode = this;
        this.children.push(child);
        return child;
    }
    insertBefore(child) {
        child.parentNode = this;
        this.children.unshift(child);
        return child;
    }
    remove() {
        if (this.parentNode) {
            this.parentNode.children = this.parentNode.children.filter((node) => node !== this);
        }
    }
    click() {
        const event = { target: this, currentTarget: this, preventDefault() {}, stopPropagation() {} };
        (this.listeners.click || []).forEach((handler) => handler(event));
    }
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
        body: new Element("body"),
        _listeners: {},
        createElement(tag) { return new Element(tag); },
        getElementById(id) { return ids[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        addEventListener(type, handler) {
            (document._listeners[type] = document._listeners[type] || []).push(handler);
        },
        register(id, element) {
            element.id = id;
            element.setAttribute("id", id);
            ids[id] = element;
            return element;
        },
    };
    return document;
}

// ---------------------------------------------------------------- Vault mask

function bootVault() {
    const document = makeDocument();
    const root = new Element("div");
    root.className = "gb-app";
    root.setAttribute("data-gb-app", "vault");
    const observers = [];
    const windowListeners = {};
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 1; },
        clearTimeout() {},
        MutationObserver: class {
            constructor(callback) { observers.push(callback); }
            observe() {}
        },
        localStorage: { getItem() { return null; } },
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = (type, handler) => {
        (windowListeners[type] = windowListeners[type] || []).push(handler);
    };
    document.querySelector = (selector) => selector === '.gb-app[data-gb-app="vault"]' ? root : null;
    const context = vm.createContext(sandbox);
    vm.runInContext(source("vault/modules/01_state.js"), context, { filename: "vault/01_state.js" });
    vm.runInContext(source("vault/modules/03_events.js"), context, { filename: "vault/03_events.js" });
    let draws = 0;
    sandbox.Vault.renderList = function () {};
    sandbox.Vault.renderDrawer = function () { draws += 1; };
    sandbox.Vault.bind();
    return { vault: sandbox.Vault, document, root, observers, draws: () => draws };
}

function testVaultMask() {
    const booted = bootVault();
    const vault = booted.vault;
    vault.state.selectedId = "item-1";
    vault.state.revealed = { itemId: "item-1", fields: { password: "s3cret" } };
    vault.state.hideTimer = 42;
    const before = vault.state.revealGeneration;
    const close = booted.document._listeners["gb-window-close"][0];
    close({ detail: { id: "vault" } });
    assert.strictEqual(vault.state.revealed, null, "closing the window must drop the revealed secret");
    assert.strictEqual(vault.state.hideTimer, null, "closing the window must cancel the hide timer");
    assert(vault.state.revealGeneration > before, "closing invalidates a reveal still in flight");
    assert.strictEqual(booted.draws(), 1, "the drawer is repainted without the secret");

    vault.state.revealed = { itemId: "item-1", fields: { password: "s3cret" } };
    close({ detail: { id: "mail" } });
    assert(vault.state.revealed, "closing another app must not mask Vault");

    vault.state.revealed = { itemId: "item-1", fields: { password: "s3cret" } };
    booted.root.hidden = true;
    booted.observers.forEach((callback) => callback());
    assert.strictEqual(vault.state.revealed, null, "minimizing the window masks the revealed secret");
    assert.strictEqual(booted.document._listeners.visibilitychange.length, 1, "tab hide is also watched");
    assert.strictEqual(vault.state.selectedId, "item-1", "metadata may stay while the secret is masked");
}

// ------------------------------------------------------------- Plugin signing

function bootPlugins(signing) {
    const document = makeDocument();
    const list = new Element("div");
    list.setAttribute("data-signing", signing);
    const button = new Element("button");
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        setTimeout() { return 0; },
        FormData: class { append() {} },
        htmx: null,
        gbT: translate,
    };
    sandbox.window = sandbox;
    document.register("plugin-list", list);
    document.register("pluginUploadBtn", button);
    document.register("fileInput", new Element("input"));
    document.register("plugins-status", new Element("div"));
    document.querySelector = (selector) => selector === ".container" ? new Element("div") : null;
    const context = vm.createContext(sandbox);
    vm.runInContext(source("plugins/plugins-workflow.js"), context, { filename: "plugins/plugins-workflow.js" });
    return { button };
}

function testPluginSigningGate() {
    const missing = bootPlugins("missing");
    assert.strictEqual(missing.button.disabled, true, "upload is blocked without a signing key");
    assert.strictEqual(missing.button.getAttribute("aria-disabled"), "true");
    assert(/signing/i.test(String(missing.button.title || "")), "the reason is exposed");
    const configured = bootPlugins("configured");
    assert.strictEqual(configured.button.disabled, false, "upload is available with a signing key");
    assert.strictEqual(configured.button.getAttribute("aria-disabled"), "false");
    assert.strictEqual(configured.button.title, undefined, "the warning title is removed");
    assert(/\/api\/ui\/plugins\/upload/.test(source("plugins/plugins-workflow.js")), "the signed upload route is used");
}

// --------------------------------------------------------------- POS tax/order

function bootPos(options) {
    const settings = options || {};
    const document = makeDocument();
    const root = new Element("div");
    root.className = "pos-container";
    root.setAttribute("data-gb-app", "pos");
    if (settings.rate !== undefined) root.setAttribute("data-tax-rate", String(settings.rate));
    document.register("posSearch", new Element("input"));
    document.register("posTaxRate", new Element("input"));
    document.register("pos-grid", new Element("div"));
    document.register("pos-categories", new Element("div"));
    document.register("cart-items", new Element("div"));
    document.register("cart-count", new Element("div"));
    document.register("cart-subtotal", new Element("span"));
    document.register("cart-tax", new Element("span"));
    document.register("cart-total", new Element("span"));
    document.register("pos-confirm", new Element("button"));
    document.register("pos-live-status", new Element("div"));
    const subtotalLabel = new Element("span");
    subtotalLabel.textContent = "Subtotal";
    const taxLabel = new Element("span");
    taxLabel.setAttribute("data-i18n", "pos-tax");
    taxLabel.textContent = "Tax";
    document.querySelector = (selector) => {
        if (selector === '[data-gb-app="pos"]') return root;
        if (selector.indexOf('[data-i18n="pos-tax"]') !== -1 || selector.indexOf('.pos-tax-label') !== -1) return taxLabel;
        if (selector === ".pos-cart-total-row span") return subtotalLabel;
        return null;
    };
    const calls = [];
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        localStorage: {
            getItem() { return settings.stored === undefined ? null : settings.stored; },
            setItem() {},
        },
        setTimeout(callback) { if (callback) callback(); return 0; },
        clearTimeout() {},
        Intl,
        fetch(url, request) {
            calls.push({ url, request: request || {} });
            if (/\/api\/pos\/products$/.test(url)) {
                return Promise.resolve({
                    ok: true,
                    json: async () => (settings.products || [{ id: "p1", name: "Cafe", price: 10, stock: 5, category: "food" }]),
                });
            }
            return Promise.resolve({ ok: true, json: async () => ({ id: "ord-1" }) });
        },
    };
    sandbox.window = sandbox;
    sandbox.gbT = translate;
    const context = vm.createContext(sandbox);
    vm.runInContext(source("pos/pos.js"), context, { filename: "pos/pos.js" });
    return { app: sandbox.PosApp, document, subtotalLabel, taxLabel, calls };
}

function testPosTax() {
    const configured = bootPos({ rate: 7.5 });
    return flush().then(() => {
        const app = configured.app;
        assert.strictEqual(app.state.taxRate, 7.5, "the configured tax rate comes from the POS root");
        assert.strictEqual(app.taxCents(1000), 75, "tax is computed from the configured rate");
        assert.strictEqual(configured.subtotalLabel.textContent, "Subtotal", "the subtotal label is not renamed");
        assert.strictEqual(configured.taxLabel.textContent, "Tax (7.5%)", "the tax label names the rate");

        app.addToCart("p1");
        return app.confirmOrder().then(() => {
            const orderCall = configured.calls.filter((call) => /\/api\/pos\/orders$/.test(call.url))[0];
            assert(orderCall, "the order is posted");
            const order = JSON.parse(orderCall.request.body);
            assert.strictEqual(order.tax, 0.75, "the tax amount travels with the order");
            assert.strictEqual(order.total, 10.75, "the total includes tax");
            assert.deepStrictEqual(order.items[0], {
                product_id: "p1",
                quantity: 1,
                unit_price: "10.00",
            }, "order lines use the server contract (product_id, quantity, unit_price)");
            return flush();
        });
    }).then(() => {
        const stored = bootPos({ stored: "5" });
        return flush().then(() => {
            assert.strictEqual(stored.app.state.taxRate, 5, "a stored rate is used when the root has no attribute");
        });
    });
}

// ----------------------------------------------------------------- o365 connect

function bootO365(connectResult) {
    const document = makeDocument();
    const feedback = [];
    const assigns = [];
    const calls = [];
    let settingsLoads = 0;
    document.querySelector = () => null;
    document.addEventListener = () => {};
    const kit = {
        escapeHtml: (value) => String(value == null ? "" : value),
        showFeedback(app, message, type) { feedback.push({ app, message, type }); },
        setStatValues() {},
        getAuthToken() { return "token"; },
        download() {},
        showModal() {},
        hideModal() {},
        apiCall: async (appId, url) => {
            if (/\/api\/o365\/settings$/.test(url)) {
                settingsLoads += 1;
                return { connected: false };
            }
            return [];
        },
        apiRaw: async (url) => {
            calls.push(url);
            if (/\/api\/o365\/connect$/.test(url)) {
                if (!connectResult.ok) throw new Error("HTTP " + connectResult.status);
                return { json: async () => connectResult.data };
            }
            if (/\/api\/o365\/settings$/.test(url)) {
                settingsLoads += 1;
                return { json: async () => ({ connected: false }) };
            }
            return { json: async () => [] };
        },
    };
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        GBAppKit: kit,
        GBModal: { confirm() {}, alert() {} },
        gbFormatDateTime: () => "now",
        gbT: translate,
        location: { assign(url) { assigns.push(url); } },
        setTimeout(callback) { return 0; },
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(source("o365/o365.js"), context, { filename: "o365/o365.js" });
    return { app: sandbox._o365, feedback, assigns, calls, settingsLoads: () => settingsLoads };
}

function testO365Connect() {
    return flush().then(() => {
        const authorized = bootO365({
            ok: true,
            status: 200,
            data: { connected: false, authorize_url: "https://login.microsoftonline.com/tenant/oauth2/v2.0/authorize" },
        });
        return authorized.app.connectAccount().then(() => {
            assert.strictEqual(authorized.assigns.length, 1, "a consent URL redirects the browser");
            assert(/login\.microsoftonline\.com/.test(authorized.assigns[0]));
            assert(authorized.feedback.some((item) => /Redirecting/i.test(item.message)), "the redirect is announced");

            const unconfigured = bootO365({
                ok: false,
                status: 501,
                error: "no Microsoft OAuth client is configured for this deployment",
            });
            return unconfigured.app.connectAccount().then(() => {
                assert.strictEqual(unconfigured.assigns.length, 0, "a missing OAuth client never redirects");
                assert(unconfigured.feedback.some((item) =>
                    item.type === "error" && /not configured/i.test(item.message)
                ), "a 501 is reported as not configured, not as a connected account");

                const connected = bootO365({ ok: true, status: 200, data: { connected: true } });
                const before = connected.settingsLoads();
                return connected.app.connectAccount().then(() => flush()).then(() => {
                    assert(connected.settingsLoads() > before, "an already-connected account reloads the panels");
                });
            });
        });
    });
}

// -------------------------------------------------------------- Time clock select

function bootTimeclock(fetchImpl) {
    const document = makeDocument();
    const select = new Element("select");
    select.name = "employee_id";
    select.setAttribute("name", "employee_id");
    const placeholder = new Element("option");
    placeholder.value = "";
    placeholder.textContent = "Choose an employee…";
    select.options = [placeholder];
    select.appendChild(placeholder);
    select.appendChild = function (child) {
        this.children.push(child);
        if (child && child.tagName === "OPTION") this.options.push(child);
        return child;
    };
    select.remove = function (index) {
        const removed = this.options.splice(index, 1)[0];
        this.children = this.children.filter((node) => node !== removed);
    };
    select.appendChild = function (child) {
        child.parentNode = this;
        this.children.push(child);
        if (String(child.tagName || "").toUpperCase() === "OPTION") this.options.push(child);
        return child;
    };
    select.removeAttribute = function (name) {
        delete this.attributes[name];
        if (name === "name") this.name = "";
    };
    document.register("tc-employee", select);
    const manual = new Element("input");
    manual.hidden = true;
    manual.disabled = true;
    document.register("tc-employee-manual", manual);
    const open = new Element("button");
    document.register("tc-ot-open", open);
    document.register("tc-ot-cancel", new Element("button"));
    const form = new Element("form");
    form.elements = [];
    document.register("tc-ot-form", form);
    document.register("tc-ot-modal", new Element("div"));
    document.register("tc-status", new Element("p"));
    document.register("tc-clock", new Element("div"));
    document.register("tc-date", new Element("div"));
    document.register("tc-zone", new Element("div"));
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        fetch: fetchImpl,
        setInterval() { return 0; },
        clearInterval() {},
        gbFormatDate: () => "today",
        GBAppLifecycle: { begin() {}, interval() {} },
        gbT: translate,
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(source("timeclock/timeclock.js"), context, { filename: "timeclock/timeclock.js" });
    return { select, manual, open, status: document.getElementById("tc-status") };
}

function clickOpen(booted) {
    booted.open.listeners.click[0]();
    return flush(12).then(() => booted);
}

function testTimeclockSelect() {
    const listed = bootTimeclock(async () => ({
        ok: true,
        json: async () => ({ items: [{ id: "e1", name: "Ana" }, { id: "e2", name: "Bia" }] }),
    }));
    return clickOpen(listed).then((booted) => {
        assert.strictEqual(booted.select.options.length, 3, "the placeholder plus every employee is listed");
        assert.deepStrictEqual(booted.select.options.slice(1).map((option) => option.value), ["e1", "e2"]);
        assert.strictEqual(booted.select.options[1].textContent, "Ana");
        assert.strictEqual(booted.select.hidden, false, "the loaded select is visible");
        assert.strictEqual(booted.select.disabled, false, "the loaded select is enabled");
        assert.strictEqual(booted.manual.hidden, true, "the manual id fallback is hidden when a list exists");
        assert.strictEqual(booted.status.textContent, "", "a successful load clears an earlier error");

        booted.select.value = "e2";
        return clickOpen(booted).then((again) => {
            assert.strictEqual(again.select.value, "e2", "the chosen employee survives a reload");

            const empty = bootTimeclock(async () => ({ ok: true, json: async () => ({ items: [] }) }));
            return clickOpen(empty).then((result) => {
                assert.strictEqual(result.select.options.length, 1, "no phantom employees are added");
                assert.strictEqual(result.select.hidden, true, "the empty select is hidden");
                assert.strictEqual(result.select.disabled, true, "the empty select cannot be submitted");
                assert.strictEqual(result.manual.hidden, false, "an employee id can still be entered manually");
                assert.strictEqual(result.manual.disabled, false, "the manual id field is enabled");
                assert(/employee id/i.test(result.status.textContent), "the fallback is explained");

                const failed = bootTimeclock(async () => Promise.reject(new Error("offline")));
                return clickOpen(failed).then((result) => {
                    assert.strictEqual(result.manual.hidden, false, "a failed load also offers the manual id");
                    assert(/employee id/i.test(result.status.textContent), "the failure names the manual fallback");
                });
            });
        });
    });
}

async function main() {
    testVaultMask();
    testPluginSigningGate();
    await testPosTax();
    await testO365Connect();
    await testTimeclockSelect();
    console.log("issue #3361 offline: PASS (vault mask, plugin signing, POS tax, o365 connect, timeclock select)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
