#!/usr/bin/env node
"use strict";

/*
 * Small, dependency-free helpers for the offline suite tests: a promise
 * flusher, deferred gates, tiny DOM nodes and the gbT/escapeHtml contract.
 */

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 20); i += 1) chain = chain.then(() => undefined);
    return chain;
}

function deferred() {
    const box = {};
    box.promise = new Promise((resolve, reject) => { box.resolve = resolve; box.reject = reject; });
    return box;
}

function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function element(document, tag, id) {
    const node = document.createElement(tag || "div");
    if (id) node.setAttribute("id", id);
    document.body.appendChild(node);
    return node;
}

function appRoot(document, app) {
    const node = document.createElement("div");
    node.setAttribute("data-gb-app", app);
    document.body.appendChild(node);
    return node;
}

module.exports = { appRoot, deferred, element, escapeHtml, flush, t };
