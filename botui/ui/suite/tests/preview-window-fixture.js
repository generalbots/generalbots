"use strict";

/* Offline DOM fixture for the Preview-window self-tests. */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
    "js/preview-window/01_render.js",
    "js/preview-window/02_files.js",
    "js/preview-window/03_media.js",
    "js/preview-window/04_recent.js",
    "js/preview-window/99_open.js",
];

function read(file) {
    return fs.readFileSync(path.isAbsolute(file) ? file : path.join(SUITE, file), "utf8");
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

function attrMatch(el, name, op, value) {
    const actual = el.getAttribute(name);
    if (actual === null) return false;
    if (!op) return true;
    if (op === "^=") return actual.indexOf(value) === 0;
    return actual === value;
}
function compound(el, selector) {
    const outside = selector.replace(/\[[^\]]*\]/g, "");
    const tag = /^[a-zA-Z][\w-]*/.exec(outside);
    if (tag && el.tagName !== tag[0].toUpperCase()) return false;
    const id = /#([\w-]+)/.exec(outside);
    if (id && el.id !== id[1]) return false;
    for (const token of outside.match(/\.[\w-]+/g) || []) {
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
        _byId: {},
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
        "gbPreviewShare", "gbPreviewOpenApp", "gbPreviewAsk", "gbPreviewRecentToggle"].forEach((id) => {
        add("button", id, "gb-preview-btn", preview);
    });
    const recentPanel = add("section", "gbPreviewRecentPanel", "gb-preview-recent", preview);
    recentPanel.hidden = true;
    add("div", "gbPreviewRecentClear", "gb-preview-btn", recentPanel);
    add("button", "gbPreviewRecentClose", "gb-preview-btn", recentPanel);
    add("div", "gbPreviewRecentList", "gb-preview-recent-list", recentPanel);
    add("p", "gbPreviewRecentStatus", "gb-preview-recent-status", recentPanel);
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
        localStorage: (function () {
            const store = {};
            return {
                getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
                setItem(key, value) { store[key] = String(value); },
                removeItem(key) { delete store[key]; },
                _store: store,
            };
        })(),
        sessionStorage: { getItem() { return null; } },
        __GB_SESSION__: { user_id: "user-a", workspace_id: "workspace-a" },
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
        _listeners: {},
    };
    context.window = context;
    context.globalThis = context;
    context.addEventListener = function (type, handler) {
        (context._listeners[type] = context._listeners[type] || []).push(handler);
    };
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
        emit: context.emit,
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
    MODULES.forEach((file) => {
        vm.runInContext(read(file), env.context, { filename: file });
        if (file.indexOf("01_render") !== -1) {
            env.N = env.document.__gb_mod_preview_window;
            if (!env.N) throw new Error("01_render.js did not publish the preview namespace");
        }
    });
    return { N: env.N, GBPreview: env.context.GBPreview };
}
function pathsJoin(list) {
    return Array.prototype.join.call(list, "|");
}
module.exports = {
    ROOT,
    read,
    t,
    flush,
    makeEnv,
    respond,
    resolveAll,
    load,
    pathsJoin,
};
