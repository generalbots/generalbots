"use strict";
// Stub DOM and scripted-fetch helpers for webtest-goals-autotask-card.js.
// Split out so both files stay inside the 450-line budget.
const vm = require("vm");

let SOURCE = "";     // set by the card test through useSource()
let MODULE = "";
let STRINGS = {};

/* ── stub DOM ─────────────────────────────────────────────────────────── */

function makeDom() {
    const doc = { innerHTMLWrites: 0, listeners: {} };

    function matches(el, selector) {
        const sel = String(selector || "").trim();
        if (!sel) return false;
        if (sel[0] === ".") return (" " + el.className + " ").indexOf(" " + sel.slice(1) + " ") !== -1;
        if (sel[0] === "#") return el.id === sel.slice(1);
        if (sel[0] === "[") return Object.prototype.hasOwnProperty.call(el.attrs, sel.slice(1, -1).split("=")[0]);
        return el.tagName === sel.toUpperCase();
    }

    function walk(el, visit) {
        (el.children || []).forEach((child) => {
            visit(child);
            walk(child, visit);
        });
    }

    function makeEl(tag) {
        const el = {
            tagName: String(tag).toUpperCase(),
            id: "",
            className: "",
            dataset: {},
            children: [],
            parentNode: null,
            hidden: false,
            disabled: false,
            value: "",
            type: "",
            attrs: {},
            events: {},
            _text: "",
            _html: "",
            appendChild(child) {
                if (!child) return child;
                child.parentNode = el;
                el.children.push(child);
                return child;
            },
            setAttribute(name, value) { el.attrs[name] = String(value); },
            getAttribute(name) {
                return Object.prototype.hasOwnProperty.call(el.attrs, name) ? el.attrs[name] : null;
            },
            removeAttribute(name) { delete el.attrs[name]; },
            addEventListener(type, handler) { (el.events[type] = el.events[type] || []).push(handler); },
            click() {
                (el.events.click || []).forEach((handler) => handler({
                    preventDefault() {}, stopPropagation() {}, target: el
                }));
            },
            querySelector(selector) {
                let found = null;
                walk(el, (child) => {
                    if (!found && matches(child, selector)) found = child;
                });
                return found;
            },
            querySelectorAll(selector) {
                const out = [];
                walk(el, (child) => {
                    if (matches(child, selector)) out.push(child);
                });
                return out;
            },
            contains(node) {
                let hit = false;
                walk(el, (child) => { if (child === node || child.contains(node)) hit = true; });
                return hit;
            },
            remove() {
                if (el.parentNode) {
                    el.parentNode.children = el.parentNode.children.filter((child) => child !== el);
                }
            }
        };
        Object.defineProperty(el, "textContent", {
            get() { return el._text + el.children.map((child) => child.textContent).join(""); },
            set(value) {
                el._text = value === null || value === undefined ? "" : String(value);
                el.children.length = 0;
            }
        });
        Object.defineProperty(el, "innerHTML", {
            get() { return el._html; },
            set(value) {
                doc.innerHTMLWrites += 1;
                el._html = String(value);
                el._text = "";
                el.children.length = 0;
            }
        });
        return el;
    }

    const body = makeEl("body");
    const document = {
        readyState: "complete",
        body,
        createElement: makeEl,
        getElementById() { return null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        addEventListener(type, handler) { (doc.listeners[type] = doc.listeners[type] || []).push(handler); },
        removeEventListener() {}
    };
    return { document, body, stats: doc };
}

/* ── module instance ──────────────────────────────────────────────────── */

function b64url(value) {
    return Buffer.from(JSON.stringify(value), "utf8").toString("base64")
        .replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function scenario(responder) {
    const dom = makeDom();
    const requests = [];
    const deepLinks = [];
    const sandbox = {
        console,
        openDeepLink(appId, params) { deepLinks.push({ appId, params }); },
        document: dom.document,
        sessionStorage: { getItem: () => "test-token", setItem() {}, removeItem() {} },
        fetch(url, options) {
            const body = options && options.body ? JSON.parse(options.body) : null;
            requests.push({ url, options, body });
            const reply = responder ? responder(body, requests.length) : { ok: true, status: 200, body: { run_id: "run-1", program_ref: "tool:restock-low-skus" } };
            return Promise.resolve({
                ok: !!reply.ok,
                status: reply.status || 200,
                json: () => Promise.resolve(reply.body === undefined ? null : reply.body)
            });
        },
        atob(value) { return Buffer.from(String(value), "base64").toString("binary"); },
        setTimeout,
        clearTimeout,
        gbT(key, fallback) { return STRINGS[key] !== undefined ? STRINGS[key] : fallback; },
        getChatAccessToken: () => "test-token"
    };
    sandbox.window = sandbox;
    sandbox.self = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(SOURCE, context, { filename: MODULE });
    return { window: sandbox, doc: dom.document, body: dom.body, stats: dom.stats, requests, deepLinks, G: sandbox.GBChatGoals };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function buttonFor(card, key) {
    return card.querySelectorAll("button").filter((b) => b.getAttribute("data-i18n") === key)[0];
}

function findState(card) {
    const el = card.querySelector(".gb-autotask-state");
    return { el, text: el ? el.textContent : "", state: card.getAttribute("data-state") };
}

/* ── tests ────────────────────────────────────────────────────────────── */


module.exports = { makeDom, b64url, scenario, buttonFor, findState, flush,
  useSource: function (name, source, strings) { MODULE = name; SOURCE = source; STRINGS = strings || {}; } };
