#!/usr/bin/env node
"use strict";

/*
 * #3492 — Preview browses the host's adjacent files without leaving it.
 *
 * The offline contract:
 *   1. Previous/Next use the file list of the host selection that opened
 *      Preview (its output folder / message), never another conversation;
 *   2. the position and the disabled edges are updated on every move;
 *   3. a caller-supplied list stays the host selection for the whole visit;
 *   4. stale async renders never overwrite a newer navigation;
 *   5. an unsupported type is explained and offers download / open in app;
 *   6. Escape closes and returns focus to the file shown in the host.
 *
 * Run: node botui/ui/suite/tests/issue_3492_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const RENDER = path.join(SUITE, "js/preview-window/01_render.js");
const OPEN = path.join(SUITE, "js/preview-window/99_open.js");

let pass = 0;
let fail = 0;

function read(file) {
    return fs.readFileSync(file, "utf8");
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 14); i += 1) {
        chain = chain.then(() => new Promise((resolve) => setImmediate(resolve)));
    }
    return chain;
}

/* ---------- a small DOM, just enough for the two preview modules ---------- */

function attrMatch(el, name, op, value) {
    const actual = el.getAttribute(name);
    if (actual === null) return false;
    if (!op) return true;
    if (op === "^=") return actual.indexOf(value) === 0;
    return actual === value;
}
function compound(el, selector) {
    const tag = /^[a-zA-Z][\w-]*/.exec(selector);
    if (tag && el.tagName !== tag[0].toUpperCase()) return false;
    const id = /#([\w-]+)/.exec(selector);
    if (id && el.id !== id[1]) return false;
    const classes = selector.match(/\.[\w-]+/g) || [];
    for (const token of classes) {
        if (!el.classList.contains(token.slice(1))) return false;
    }
    const attrs = /\[([\w-]+)(?:(\^?=)"?([^"\]]*)"?)?\]/g;
    let match;
    while ((match = attrs.exec(selector)) !== null) {
        if (!attrMatch(el, match[1], match[2] || "", match[3] || "")) return false;
    }
    return true;
}
function matches(el, selector) {
    return String(selector || "").split(",").some((part) => {
        const tokens = part.trim().split(/\s+/).filter(Boolean);
        if (!tokens.length || !compound(el, tokens[tokens.length - 1])) return false;
        let node = el.parentNode;
        for (let i = tokens.length - 2; i >= 0; i -= 1) {
            while (node && !compound(node, tokens[i])) node = node.parentNode;
            if (!node) return false;
            node = node.parentNode;
        }
        return true;
    });
}
function walk(root, visit) {
    for (const child of root.children.slice()) {
        visit(child);
        walk(child, visit);
    }
}

class El {
    constructor(tag, doc) {
        this.tagName = String(tag || "div").toUpperCase();
        this.ownerDocument = doc || null;
        this.attributes = {};
        this.children = [];
        this.parentNode = null;
        this.listeners = {};
        this.style = {};
        this.dataset = {};
        this._classes = [];
        this._text = "";
        this._html = "";
        this._visible = true;
        this.disabled = false;
        this.hidden = false;
        this.isConnected = true;
        this.id = "";
        this.onclick = null;
    }
    get className() {
        return this._classes.join(" ");
    }
    set className(value) {
        this._classes = String(value || "").split(/\s+/).filter(Boolean);
    }
    get classList() {
        const self = this;
        return {
            add(name) {
                if (!self._classes.includes(name)) self._classes.push(name);
            },
            remove(name) {
                self._classes = self._classes.filter((item) => item !== name);
            },
            contains(name) {
                return self._classes.includes(name);
            },
        };
    }
    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "id") this.id = String(value);
        if (name === "class") this.className = value;
    }
    getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name)
            ? this.attributes[name]
            : null;
    }
    hasAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name);
    }
    removeAttribute(name) {
        delete this.attributes[name];
        if (name === "id") this.id = "";
    }
    appendChild(child) {
        if (child.parentNode) child.remove();
        child.parentNode = this;
        child.ownerDocument = this.ownerDocument;
        this.children.push(child);
        this._text = "";
        return child;
    }
    removeChild(child) {
        this.children = this.children.filter((item) => item !== child);
    }
    remove() {
        if (this.parentNode) this.parentNode.removeChild(this);
        this.parentNode = null;
    }
    contains(node) {
        let current = node;
        while (current) {
            if (current === this) return true;
            current = current.parentNode;
        }
        return false;
    }
    closest(selector) {
        let node = this;
        while (node) {
            if (matches(node, selector)) return node;
            node = node.parentNode;
        }
        return null;
    }
    querySelector(selector) {
        let found = null;
        walk(this, (node) => {
            if (!found && matches(node, selector)) found = node;
        });
        return found;
    }
    querySelectorAll(selector) {
        const found = [];
        walk(this, (node) => {
            if (matches(node, selector)) found.push(node);
        });
        return found;
    }
    addEventListener(type, handler) {
        (this.listeners[type] = this.listeners[type] || []).push(handler);
    }
    removeEventListener(type, handler) {
        this.listeners[type] = (this.listeners[type] || []).filter(
            (item) => item !== handler
        );
    }
    dispatchEvent(event) {
        (this.listeners[event.type] || []).forEach((handler) => handler(event));
        return true;
    }
    focus() {
        if (this.ownerDocument) this.ownerDocument.activeElement = this;
    }
    getBoundingClientRect() {
        return this._visible ? { width: 20, height: 20 } : { width: 0, height: 0 };
    }
    set innerHTML(value) {
        this._html = String(value);
        this.children = [];
    }
    get innerHTML() {
        return this._html;
    }
    set textContent(value) {
        this._text = String(value == null ? "" : value);
        this.children = [];
    }
    get textContent() {
        if (this.children.length) {
            return this.children.map((child) => child.textContent).join("");
        }
        return this._text;
    }
}

function makeDocument() {
    const document = {
        readyState: "complete",
        _listeners: {},
        body: null,
        activeElement: null,
        getElementById(id) {
            return document._byId[id] || null;
        },
        createElement(tag) {
            return new El(tag, document);
        },
        querySelector(selector) {
            return document.body.querySelector(selector);
        },
        querySelectorAll(selector) {
            return document.body.querySelectorAll(selector);
        },
        addEventListener(type, handler) {
            (document._listeners[type] = document._listeners[type] || []).push(handler);
        },
        removeEventListener(type, handler) {
            document._listeners[type] = (document._listeners[type] || []).filter(
                (item) => item !== handler
            );
        },
        dispatchEvent(event) {
            (document._listeners[event.type] || []).forEach((handler) => handler(event));
            return true;
        },
        contains(node) {
            return document.body.contains(node);
        },
        _byId: {},
    };
    document.body = new El("body", document);
    document.activeElement = document.body;
    return document;
}

function makeEnv(params) {
    const document = makeDocument();
    const byId = document._byId;
    const pending = [];
    const intervals = [];
    const wm = {
        activeWindowId: "preview",
        closed: [],
        getWindow() {
            return {};
        },
        close(id) {
            wm.closed.push(id);
            wm.activeWindowId = "chat";
        },
    };

    function add(tag, id, className, parent) {
        const el = new El(tag, document);
        if (id) {
            el.setAttribute("id", id);
            byId[id] = el;
        }
        if (className) el.className = className;
        (parent || document.body).appendChild(el);
        return el;
    }

    const windowBody = add("div", "window-body-preview", "window-element");
    const preview = add("div", "gbPreview", "gb-preview", windowBody);
    add("span", "gbPreviewName", "gb-preview-name", preview);
    add("span", "gbPreviewStatus", "gb-preview-status", preview);
    add("div", "gbPreviewBody", "gb-preview-body", preview);
    add("span", "gbPreviewPosition", "gb-preview-position", preview);
    add("span", "gbPreviewZoom", "gb-preview-zoom", preview);
    ["gbPreviewFit", "gbPreviewPrevious", "gbPreviewNext", "gbPreviewZoomIn",
        "gbPreviewZoomOut", "gbPreviewDownload", "gbPreviewOpen", "gbPreviewSave",
        "gbPreviewShare", "gbPreviewOpenApp", "gbPreviewAsk"].forEach((id) => {
        add("button", id, "gb-preview-btn", preview);
    });
    const messages = add("div", "messages", "", document.body);

    const context = {
        console,
        Promise,
        Date,
        Math,
        JSON,
        Object,
        Array,
        RegExp,
        String,
        Number,
        Error,
        Uint8Array,
        TextDecoder,
        encodeURIComponent,
        decodeURIComponent,
        setTimeout,
        clearTimeout,
        setInterval(handler) {
            intervals.push(handler);
            return intervals.length;
        },
        clearInterval(id) {
            if (id > 0) intervals[id - 1] = null;
        },
        document,
        localStorage: { getItem() { return null; } },
        sessionStorage: { getItem() { return null; } },
        location: { href: "http://suite.test/default", origin: "http://suite.test" },
        gbT: t,
        Blob: function Blob(parts, opts) {
            this.parts = parts;
            this.type = (opts && opts.type) || "";
        },
        URL: {
            createObjectURL() {
                return "blob:preview-" + Date.now();
            },
            revokeObjectURL() {},
        },
        MutationObserver: function MutationObserver(callback) {
            this.observe = function () {};
            this.disconnect = function () {};
            this.callback = callback;
        },
        WindowManager: wm,
        ChatState: { sessionId: (params && params.conversation) || "" },
        __gbAppParams__: Object.assign({}, params || {}),
        __gbLastArtifact: {},
        vmOpenAttachment() {
            return Promise.resolve(null);
        },
        btoa(value) {
            return Buffer.from(String(value), "binary").toString("base64");
        },
        fetch(url) {
            const entry = { url: String(url) };
            entry.promise = new Promise((resolve, reject) => {
                entry.resolve = resolve;
                entry.reject = reject;
            });
            pending.push(entry);
            return entry.promise;
        },
    };
    context.window = context;
    context.globalThis = context;
    context.addEventListener = function (type, handler) {
        (context._listeners[type] = context._listeners[type] || []).push(handler);
    };
    context._listeners = {};
    context.emit = function (type, event) {
        (context._listeners[type] || []).forEach((handler) => handler(event));
        document.dispatchEvent(Object.assign({ type }, event));
    };
    vm.createContext(context);

    return {
        context,
        document,
        byId,
        messages,
        pending,
        intervals,
        wm,
        addGroup(conversation, paths) {
            const message = new El("div", document);
            message.className = "message bot";
            const folder = new El("div", document);
            folder.className = "gb-attachment-folder";
            const grid = new El("div", document);
            grid.className = "gb-folder-grid";
            paths.forEach((file) => {
                const card = new El("span", document);
                card.className = "gb-attachment";
                card.setAttribute("data-path", file);
                card.setAttribute("data-conversation-id", conversation);
                const name = new El("a", document);
                name.className = "gb-attachment-name";
                name.textContent = file.split("/").pop();
                card.appendChild(name);
                grid.appendChild(card);
            });
            folder.appendChild(grid);
            message.appendChild(folder);
            messages.appendChild(message);
        },
    };
}

function respond(entry, bytes) {
    const data = new Uint8Array(bytes || [1, 2, 3]);
    entry.resolve({
        ok: true,
        status: 200,
        arrayBuffer() {
            return Promise.resolve(
                data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength)
            );
        },
        text() {
            return Promise.resolve("");
        },
        json() {
            return Promise.resolve({});
        },
    });
}

async function resolveAll(env, bytes) {
    const waiting = env.pending.splice(0);
    waiting.forEach((entry) => respond(entry, bytes));
    await flush();
}

function load(env) {
    vm.runInContext(read(RENDER), env.context, { filename: RENDER });
    const N = env.document.__gb_mod_preview_window;
    assert.ok(N, "01_render.js did not publish the preview namespace");
    vm.runInContext(read(OPEN), env.context, { filename: OPEN });
    return { N, GBPreview: env.context.GBPreview };
}

function pathsJoin(list) {
    return Array.prototype.join.call(list, "|");
}

async function test(name, fn) {
    try {
        await fn();
        pass += 1;
        console.log("[PASS] " + name);
    } catch (error) {
        fail += 1;
        console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
    }
}

/* ---------- 1. adjacent browsing stays inside the host selection ---------- */

async function hostSelectionChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a2.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    env.addGroup("conv-b", ["output/b1.png", "output/b2.png"]);
    const { N } = load(env);

    assert.strictEqual(pathsJoin(N.state.files), "output/a1.png|output/a2.png|output/a3.png",
        "the host folder is the sibling list, not every message: " + pathsJoin(N.state.files));
    assert.strictEqual(N.state.index, 1, "the opened file keeps its position");
    assert.strictEqual(env.byId.gbPreviewName.textContent, "a2.png", "the title follows the file");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "2 of 3", "the position is shown");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, false, "Previous is enabled");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, false, "Next is enabled");

    await resolveAll(env);
    assert.ok(env.byId.gbPreviewBody.querySelector(".gb-preview-image"),
        "the current image is rendered");
}

/* ---------- 2. previous/next and the keyboard move one file at a time ----- */

async function navigationChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a1.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);

    GBPreview.next();
    assert.strictEqual(N.state.path, "output/a2.png", "Next opens the following file");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "2 of 3", "Next moves the position");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, false, "Previous unlocks");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, false, "Next stays enabled");
    await resolveAll(env);

    GBPreview.next();
    assert.strictEqual(N.state.path, "output/a3.png", "Next reaches the last file");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, true, "Next disables at the end");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, false, "Previous stays enabled");
    const before = env.pending.length;
    GBPreview.next();
    assert.strictEqual(N.state.path, "output/a3.png", "Next cannot leave the host selection");
    assert.strictEqual(env.pending.length, before, "a blocked Next does not fetch again");
    await resolveAll(env);

    GBPreview.previous();
    assert.strictEqual(N.state.path, "output/a2.png", "Previous goes back");
    await resolveAll(env);

    env.document.activeElement = env.byId.gbPreviewBody;
    env.emit("keydown", { key: "ArrowRight", altKey: true, preventDefault() {} });
    assert.strictEqual(N.state.path, "output/a3.png", "Alt+Right follows the same list");
    await resolveAll(env);

    env.emit("keydown", { key: "ArrowLeft", altKey: true, preventDefault() {} });
    assert.strictEqual(N.state.path, "output/a2.png", "Alt+Left follows the same list");
}

/* ---------- 3. a caller-supplied selection wins and stays ---------------- */

async function suppliedSelectionChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a2.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    env.addGroup("conv-b", ["output/b1.png", "output/b2.png", "output/b3.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);

    GBPreview.open("conv-b", "output/b2.png", ["output/b1.png", "output/b2.png"]);
    assert.strictEqual(pathsJoin(N.state.files), "output/b1.png|output/b2.png",
        "the caller's host selection is kept");
    assert.strictEqual(N.state.index, 1, "the supplied selection keeps the index");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "2 of 2", "two files are counted");
    await resolveAll(env);
    assert.strictEqual(N.state.path, "output/b2.png", "the supplied file is shown");

    GBPreview.next();
    assert.strictEqual(N.state.path, "output/b2.png", "the supplied list has no third file");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, true, "the supplied list ends");
}

/* ---------- 4. stale async work cannot overwrite newer navigation -------- */

async function generationGuardChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a1.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);
    env.pending.splice(0);

    GBPreview.next();
    assert.strictEqual(env.pending.length, 1, "Next starts one fetch");
    GBPreview.previous();
    assert.strictEqual(env.pending.length, 2, "Previous starts the newer fetch");
    assert.strictEqual(N.state.path, "output/a1.png", "the latest navigation is current");

    respond(env.pending[1], [1, 1, 1]);
    await flush();
    assert.ok(env.byId.gbPreviewBody.querySelector(".gb-preview-image"),
        "the newer response renders");

    respond(env.pending[0], [9, 9, 9]);
    await flush();
    assert.strictEqual(N.state.path, "output/a1.png", "the stale response does not navigate");
    assert.strictEqual(env.byId.gbPreviewName.textContent, "a1.png",
        "the stale response does not rename the file");
    assert.strictEqual(env.byId.gbPreviewBody.querySelectorAll(".gb-preview-image").length, 1,
        "the stale response does not append a second preview");
}

/* ---------- 5. unsupported types are explained, not blank ---------------- */

async function unsupportedTypeChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/report.zip" });
    const { N } = load(env);
    await resolveAll(env);

    assert.strictEqual(N.mimeOf("output/report.zip"), "application/zip", "the MIME is known");
    const card = env.byId.gbPreviewBody.querySelector(".gb-preview-filecard");
    assert.ok(card, "an unsupported file renders a file card");
    const note = card.querySelector(".gb-preview-filenote");
    assert.ok(note, "the card carries an explanation");
    assert.strictEqual(note.getAttribute("role"), "status", "the explanation is announced");
    assert.ok(/Preview is not available for this type/.test(note.textContent),
        "the explanation says why there is no preview: " + note.textContent);

    const labels = card.querySelectorAll(".gb-preview-btn").map((button) => button.textContent);
    assert.ok(labels.includes("Download"), "the fallback offers a download: " + labels.join(","));
    assert.ok(labels.includes("Open in app"), "the fallback offers an app: " + labels.join(","));
    assert.strictEqual(env.byId.gbPreviewName.textContent, "report.zip",
        "the unsupported file keeps its name visible");
}

/* ---------- 6. Escape closes and restores the current host file ---------- */

async function focusRestoreChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a1.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png"]);
    env.addGroup("conv-b", ["output/b1.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);

    GBPreview.next();
    await resolveAll(env);
    assert.strictEqual(N.state.path, "output/a2.png", "the second file is current");
    assert.strictEqual(env.document.activeElement, env.byId.gbPreview,
        "Preview owns the keyboard after opening");

    env.document.activeElement = env.byId.gbPreviewBody;
    env.emit("keydown", { key: "Escape", preventDefault() {} });

    assert.ok(env.wm.closed.includes("preview"), "Escape closes the Preview window");
    assert.strictEqual(env.wm.activeWindowId, "chat", "the host window becomes active again");
    const current = env.messages.querySelectorAll('.gb-attachment[data-path="output/a2.png"]')[0];
    assert.ok(current, "the current file still exists in the host");
    assert.strictEqual(env.document.activeElement, current.querySelector(".gb-attachment-name"),
        "focus returns to the file shown in the host");
}

/* ---------- 7. single file and a cancelled host stay honest ------------- */

async function singleFileChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/only.txt" });
    const { N } = load(env);
    assert.strictEqual(pathsJoin(N.state.files), "output/only.txt", "a lone file is its own list");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "1 file", "the single file is counted");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, true, "Previous is disabled");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, true, "Next is disabled");
    await resolveAll(env);
}

/* ---------- 8. the deep link can carry the host selection ---------------- */

function deepLinkContractChecks() {
    const source = read(path.join(ROOT, "botserver/src/apps/commands/app_deep_links_extra.rs"));
    assert.ok(source.includes('key: "files"'), "the preview deep link declares files");
    assert.ok(source.includes('key: "siblings"'), "the preview deep link keeps the siblings alias");
}

async function main() {
    await test("adjacent browsing stays inside the host selection", hostSelectionChecks);
    await test("Previous/Next and the keyboard move one file at a time", navigationChecks);
    await test("a caller-supplied selection wins and stays", suppliedSelectionChecks);
    await test("stale async work cannot overwrite newer navigation", generationGuardChecks);
    await test("unsupported types are explained, not blank", unsupportedTypeChecks);
    await test("Escape closes and restores the current host file", focusRestoreChecks);
    await test("single file and a cancelled host stay honest", singleFileChecks);
    await test("the deep link can carry the host selection", deepLinkContractChecks);

    console.log("\n" + pass + " passed, " + fail + " failed");
    if (fail > 0) process.exitCode = 1;
}

main().catch((error) => {
    console.log("[FAIL] harness :: " + (error && error.stack ? error.stack : error));
    process.exitCode = 1;
});
