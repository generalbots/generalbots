#!/usr/bin/env node
"use strict";

// #3373/#3374 — a minimal DOM and fetch harness for the shipped Goals modules.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

function element(id) {
    const listeners = {};
    const node = {
        id: id,
        _html: "",
        textContent: "",
        value: "",
        scrollTop: 0,
        dataset: {},
        hidden: false,
        listeners: listeners,
        classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
        addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
        removeEventListener(type, handler) {
            listeners[type] = (listeners[type] || []).filter((entry) => entry !== handler);
        },
        setAttribute(name, value) { this[name] = String(value); },
        getAttribute(name) { return this[name] === undefined ? null : this[name]; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        appendChild() {},
        removeChild() {},
        closest() { return null; },
        focus() {},
        contains() { return false; },
    };
    // A real <select> adopts the `selected` option from the HTML it receives;
    // the fake mirrors that so the filter-preservation test is meaningful.
    Object.defineProperty(node, "innerHTML", {
        get() { return node._html; },
        set(value) {
            node._html = String(value);
            const selected = /<option value="([^"]*)" selected/.exec(node._html);
            if (selected) node.value = selected[1];
            else if (node._html === "") node.value = "";
        },
    });
    return node;
}

function makeDocument(elements) {
    const listeners = {};
    const body = element("body");
    return {
        readyState: "complete",
        activeElement: null,
        body: body,
        querySelector() { return null; },
        querySelectorAll() { return []; },
        getElementById(id) { return elements[id] || null; },
        createElement() { return element("created"); },
        createTextNode(text) { return { textContent: String(text) }; },
        addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
        removeEventListener(type, handler) {
            listeners[type] = (listeners[type] || []).filter((entry) => entry !== handler);
        },
        emit(type, event) { (listeners[type] || []).forEach((handler) => handler(event || {})); },
    };
}

function makeWindow(options) {
    const opt = options || {};
    const handlers = {};
    return {
        gbT(key, fallback, params) {
            let text = fallback === undefined ? key : String(fallback);
            if (params && typeof params === "object") {
                Object.keys(params).forEach((name) => {
                    text = text.replace(
                        new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"),
                        String(params[name]),
                    );
                });
            }
            return text;
        },
        addEventListener(type, handler) { (handlers[type] = handlers[type] || []).push(handler); },
        removeEventListener() {},
        setTimeout(fn) { fn(); return 0; },
        location: { search: opt.search || "" },
        __gbAppParams__: opt.params || {},
    };
}

function load(files, options) {
    const opt = options || {};
    const elements = opt.elements || {};
    const document = makeDocument(elements);
    const window = makeWindow(opt);
    const warnings = [];
    const sandbox = {
        window,
        document,
        fetch: opt.fetch,
        console: {
            log() {},
            debug() {},
            warn(message) { warnings.push(String(message)); },
            error(message) { warnings.push(String(message)); },
        },
        Promise,
        JSON,
        Date,
        Object,
        Array,
        String,
        Number,
        RegExp,
        URLSearchParams,
        encodeURIComponent,
        decodeURIComponent,
        isFinite,
        CustomEvent: function CustomEvent(type, init) {
            this.type = type;
            this.detail = init && init.detail;
        },
    };
    vm.createContext(sandbox);
    files.forEach((file) => {
        const source = fs.readFileSync(path.join(__dirname, "..", "modules", file), "utf8");
        vm.runInContext(source, sandbox, { filename: file });
    });
    return { app: window.__gbGoals, window, document, elements, warnings };
}

module.exports = { assert, element, load };
