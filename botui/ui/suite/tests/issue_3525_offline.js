#!/usr/bin/env node
"use strict";

// #3525 — offline contract for the Plugin Manager workflow.
//
// The manager must:
//   1. refuse an upload when the server reports no signing key, without
//      accepting the file and without claiming an install;
//   2. treat an error panel as a failure even though it has a 200 status and
//      the same #plugin-list id;
//   3. only announce "Plugin installed" when the server marks the upload as
//      installed and the card is present;
//   4. expose installation, activation, runtime registration and capability
//      labels per plugin;
//   5. ship every string in the ten locale catalogs.
//
// Run: node botui/ui/suite/tests/issue_3525_offline.js

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function src(relative) { return fs.readFileSync(path.join(SUITE, relative), "utf8"); }
function repo(relative) { return fs.readFileSync(path.join(ROOT, relative), "utf8"); }
function attr(tag, name) {
    const match = new RegExp(`\\b${name}="([^"]*)"`).exec(tag);
    return match ? match[1] : null;
}
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 10); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => { text = text.split("{" + name + "}").join(String(params[name])); });
    return text;
}

class El {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.attributes = {};
        this.children = [];
        this.listeners = {};
        this._html = "";
        this._text = null;
        this.disabled = false;
        this.hidden = false;
        this.isConnected = true;
        this.classList = { contains: () => false };
    }
    setAttribute(name, value) { this.attributes[name] = String(value); if (name === "id") this.id = String(value); }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    removeAttribute(name) { delete this.attributes[name]; }
    addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
    appendChild(child) { child.parentNode = this; this.children.push(child); this._text = null; return child; }
    replaceWith(node) {
        if (this.parentNode) this.parentNode.children = this.parentNode.children.filter((item) => item !== this);
        this.parentNode = null;
        if (this.onDocument) this.onDocument(node);
    }
    focus() {}
    closest(selector) { return this._closest && this._closest[selector] ? this._closest[selector] : null; }
    querySelector(selector) {
        if (selector === ".alert-error") return this._html.indexOf("alert-error") !== -1 ? new El("div") : null;
        if (selector === "h2") return null;
        return null;
    }
    querySelectorAll(selector) { return selector === ".plugin-card" ? (this._cards || []) : []; }
    get innerHTML() { return this._html; }
    set innerHTML(value) { this._html = String(value); this._cards = cardsIn(this._html); }
    get textContent() {
        if (this._text !== null) return this._text;
        return this.children.map((child) => child.textContent).join("");
    }
    set textContent(value) { this._text = String(value); this.children = []; }
}

function cardsIn(html) {
    const cards = [];
    const pattern = /<div\b([^>]*class="[^"]*plugin-card[^"]*"[^>]*)>/g;
    let match;
    while ((match = pattern.exec(String(html))) !== null) {
        const tag = match[1];
        const card = new El("div");
        ["data-plugin-name", "data-plugin-version", "data-plugin-status", "data-plugin-installed",
            "data-plugin-runtime", "data-plugin-permissions", "data-plugin-functions"].forEach((name) => {
            const value = attr(tag, name);
            if (value !== null) card.setAttribute(name, value);
        });
        cards.push(card);
    }
    return cards;
}

function templateFrom(html) {
    const value = String(html);
    const rootTag = /<div\b([^>]*\bid="plugin-list"[^>]*)>/.exec(value);
    const firstTag = /<div\b([^>]*)>/.exec(value);
    const root = new El("div");
    root.setAttribute("id", "plugin-list");
    if (rootTag) {
        ["data-plugin-upload", "data-signing"].forEach((name) => {
            const found = attr(rootTag[1], name);
            if (found !== null) root.setAttribute(name, found);
        });
    }
    root.innerHTML = value;
    root._cards = cardsIn(value);
    const first = new El("div");
    if (firstTag && attr(firstTag[1], "id")) first.setAttribute("id", attr(firstTag[1], "id"));
    return {
        content: {
            querySelector(selector) { return selector === "#plugin-list" && rootTag ? root : null; },
            firstElementChild: firstTag ? first : null,
        },
    };
}

function boot(options) {
    const settings = options || {};
    const ids = {};
    const document = {
        readyState: "complete",
        body: new El("body"),
        activeElement: null,
        _listeners: {},
        createElement(tag) {
            if (tag === "template") {
                const tpl = { content: null };
                Object.defineProperty(tpl, "innerHTML", {
                    set(value) { tpl.content = templateFrom(value).content; },
                });
                return tpl;
            }
            return new El(tag);
        },
        getElementById(id) { return ids[id] || null; },
        querySelector(selector) {
            if (selector === "[data-plugin-preview-install]") return install;
            return null;
        },
        querySelectorAll(selector) {
            if (selector !== ".plugin-card") return [];
            return document._list ? document._list._cards || [] : [];
        },
        addEventListener(type, handler) { (document._listeners[type] = document._listeners[type] || []).push(handler); },
        register(id, element) { ids[id] = element; element.setAttribute("id", id); return element; },
    };
    const list = new El("div");
    document.register("plugin-list", list);
    list.setAttribute("data-signing", settings.signing || "configured");
    if (settings.support) list.setAttribute("data-support", settings.support);
    document._list = list;
    list.onDocument = (node) => { document._list = node; ids["plugin-list"] = node; };
    const button = document.register("pluginUploadBtn", new El("button"));
    const input = document.register("fileInput", new El("input"));
    const status = document.register("plugins-status", new El("div"));
    const preview = document.register("plugin-preview", new El("div"));
    preview.hidden = true;
    const body = document.register("plugin-preview-body", new El("div"));
    const detail = document.register("plugin-detail", new El("div"));
    detail.hidden = true;
    const detailBody = document.register("plugin-detail-body", new El("div"));
    const install = new El("button");
    install._closest = { "[data-plugin-preview-install]": install };
    const reads = [];
    const calls = [];
    const readers = [];
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        setTimeout() { return 0; },
        gbT: t,
        htmx: null,
        FormData: class { append() {} },
        FileReader: class {
            constructor() { readers.push(this); }
            readAsText(file) { reads.push(file.name); this.result = file.text; if (this.onload) this.onload(); }
        },
        fetch(url, request) {
            calls.push({ url, request: request || {} });
            return Promise.resolve({
                ok: true,
                status: 200,
                text: () => Promise.resolve(typeof settings.response === "function" ? settings.response() : settings.response),
            });
        },
    };
    sandbox.window = sandbox;
    vm.runInContext(src("plugins/plugins-workflow.js"), vm.createContext(sandbox), { filename: "plugins-workflow.js" });
    return { document, list, button, input, status, preview, body, detailBody, install, reads, readers, calls };
}

function manifestFile() {
    return {
        name: "sample.json",
        text: JSON.stringify({
            name: "sample",
            version: "2.0.0",
            description: "Sample plugin",
            permissions: ["plugin:call"],
            functions: [{ name: "ping" }, { name: "pong" }],
        }),
    };
}

function openPreview(booted) {
    booted.input.files = [manifestFile()];
    booted.input.listeners.change[0].call(booted.input, {});
    return flush(4).then(() => booted);
}

function clickInstall(booted) {
    booted.document._listeners.click[0]({ target: booted.install });
    return flush(12).then(() => booted);
}

const successHtml = '<div id="plugin-list" data-plugin-upload="installed" data-signing="configured">' +
    '<div class="plugin-card active" data-plugin-name="sample" data-plugin-version="2.0.0" ' +
    'data-plugin-status="enabled" data-plugin-installed="signed" data-plugin-runtime="registered" ' +
    'data-plugin-permissions="plugin:call" data-plugin-functions="ping, pong"></div></div>';
const deniedHtml = '<div id="plugin-list" data-plugin-upload="denied" data-signing="configured">' +
    '<div class="alert alert-error" role="alert">Invalid manifest</div></div>';
const missingHtml = '<div id="plugin-list" data-plugin-upload="denied" data-signing="missing">' +
    '<div class="alert alert-error" role="alert">Plugin signing is not configured</div></div>';

const checks = [];
function check(name, run) { checks.push({ name, run }); }

check("signing gate blocks the file picker and never claims an install", () => {
    const booted = boot({ signing: "missing" });
    assert.strictEqual(booted.button.disabled, true, "upload is disabled without a key");
    assert.strictEqual(booted.button.getAttribute("aria-disabled"), "true");
    assert(/signing/i.test(String(booted.button.title || "")), "the reason is exposed");
    booted.input.files = [manifestFile()];
    booted.input.listeners.change[0].call(booted.input, {});
    assert.strictEqual(booted.readers.length, 0, "no file is read before signing is configured");
    assert(/signing/i.test(booted.status.textContent), "the refusal names signing");
    assert(!/installed/i.test(booted.status.textContent), "nothing is reported as installed");
    assert.strictEqual(booted.calls.length, 0, "no upload request is sent");
});

check("preview shows requested changes and the current state", () => openPreview(boot({ signing: "configured" })).then((booted) => {
    assert.strictEqual(booted.preview.hidden, false, "the preview opens");
    const body = booted.body.innerHTML;
    assert(body.indexOf("Manifest version") !== -1, "the manifest version is labelled");
    assert(body.indexOf("Not installed") !== -1, "an absent install is explicit");
    assert(body.indexOf("plugin:call") !== -1, "permissions are previewed");
    assert(body.indexOf("ping") !== -1 && body.indexOf("pong") !== -1, "functions are previewed");
}));

check("a rejected upload with a 200 response is never announced as installed", () =>
    openPreview(boot({ signing: "configured", response: deniedHtml })).then(clickInstall).then((booted) => {
        assert.strictEqual(booted.status.textContent.indexOf("Plugin installed"), -1, "no false success");
        assert(/did not accept/i.test(booted.status.textContent), "the refusal is stated");
        assert.strictEqual(booted.document.getElementById("plugin-list").getAttribute("data-signing"), "configured", "the signing state is preserved");
    }));

check("an upload rejected for missing signing keeps the banner and the gate", () =>
    openPreview(boot({ signing: "configured", response: missingHtml })).then(clickInstall).then((booted) => {
        assert.strictEqual(booted.status.textContent.indexOf("Plugin installed"), -1, "no false success");
        assert(/signing key/i.test(booted.status.textContent), "the missing key is named");
        assert.strictEqual(booted.document.getElementById("plugin-list").getAttribute("data-signing"), "missing", "the list switches to missing");
        assert.strictEqual(booted.preview.hidden, true, "the preview closes on the signing refusal");
    }));

check("only an accepted upload is announced as installed", () =>
    openPreview(boot({ signing: "configured", response: successHtml })).then(clickInstall).then((booted) => {
        assert(/Plugin installed/.test(booted.status.textContent), "the success message is shown");
        assert.strictEqual(booted.preview.hidden, true, "the preview closes after install");
        assert.strictEqual(booted.document.getElementById("plugin-list").getAttribute("data-plugin-upload"), "installed");
    }));

check("the capability drawer reports installation, activation and runtime", () =>
    openPreview(boot({ signing: "configured", response: successHtml })).then(clickInstall).then((booted) => {
        const card = booted.document.querySelectorAll(".plugin-card")[0];
        const details = new El("button");
        details._closest = { "[data-plugin-details]": details, ".plugin-card": card };
        booted.document._listeners.click[0]({ target: details });
        const body = booted.detailBody.innerHTML;
        assert(/signature verified/i.test(body), "installation proves the signature");
        assert(/Activation status/i.test(body), "activation has its own row");
        assert(/Enabled/.test(body), "the activation state is read");
        assert(/Registered in this server process/i.test(body), "runtime registration is explicit");
        assert(body.indexOf("plugin:call") !== -1, "permissions are listed");
        assert(body.indexOf("ping, pong") !== -1 || (body.indexOf("ping") !== -1 && body.indexOf("pong") !== -1), "capabilities are listed");
    }));

check("the server renderer exposes the same verifiable attributes", () => {
    const render = repo("botserver/crates/botdesigner/src/plugin_manifest/render.rs");
    const handlers = repo("botserver/crates/botdesigner/src/plugin_manifest/handlers.rs");
    assert(render.indexOf('data-plugin-installed="signed"') !== -1, "signed installs are marked");
    assert(render.indexOf('data-plugin-runtime="{runtime}"') !== -1, "runtime registration is marked");
    assert(render.indexOf('data-plugin-functions="{funcs_attr}"') !== -1, "functions are exposed");
    assert(render.indexOf('data-plugin-upload="{marker}"') !== -1, "upload outcomes are marked");
    assert(handlers.indexOf('Some("installed")') !== -1, "only an accepted upload is marked installed");
    assert(handlers.indexOf('data-plugin-upload="denied"') !== -1, "error panels are marked denied");
});

check("every locale carries the new capability and signing strings", () => {
    const keys = ["plugins-detail-install", "plugins-detail-installed", "plugins-detail-not-installed",
        "plugins-detail-registered", "plugins-detail-not-registered", "plugins-preview-version",
        "plugins-preview-current", "plugins-preview-not-installed", "plugins-upload-denied",
        "plugins-signing-blocked"];
    for (const locale of LOCALES) {
        const catalog = repo(`botlib/locales/${locale}/ui-app-workflows.ftl`);
        for (const key of keys) assert(catalog.indexOf(`${key} =`) !== -1, `${locale} carries ${key}`);
    }
    const page = src("plugins/plugins.html");
    assert(page.indexOf("/suite/plugins/plugins-workflow.js") !== -1, "the workflow module is loaded");
    assert(page.indexOf('id="plugin-preview"') !== -1 && page.indexOf('id="plugin-detail"') !== -1, "both dialogs exist");
});

(async () => {
    for (const item of checks) await item.run();
    console.log(`issue #3525 offline: PASS (${checks.length} checks)`);
})().catch((error) => { console.error(error && error.stack ? error.stack : error); process.exitCode = 1; });
