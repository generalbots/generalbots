#!/usr/bin/env node
"use strict";
// #4766 — run the real passive list-state listeners; never install a manifest.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (p) => fs.readFileSync(path.join(ROOT, p), "utf8");

function fixture(support = "supported", signing = "configured", locale) {
    const listeners = {};
    function node(attrs = {}) {
        return {
            attrs: { ...attrs }, innerHTML: "", textContent: "", hidden: false, disabled: false,
            getAttribute(key) { return this.attrs[key] ?? null; },
            setAttribute(key, value) { this.attrs[key] = String(value); },
            removeAttribute(key) { delete this.attrs[key]; if (key === "title") this.title = ""; },
            querySelectorAll() { return []; },
            querySelector() { return null; },
            appendChild(child) { this.child = child; },
            addEventListener(type, handler) { this[type] = handler; },
        };
    }
    const nodes = {
        "plugin-list": node({ "data-support": support, "data-signing": signing }),
        pluginUploadBtn: node(),
        "plugins-find": node(),
    };
    nodes["plugin-list"].id = "plugin-list";
    nodes["plugin-list"].querySelector = () => nodes["plugin-list"].child || null;
    const document = {
        readyState: "complete",
        getElementById: (id) => nodes[id] || null,
        querySelector: () => null, querySelectorAll: () => [],
        createElement(tag) {
            if (tag === "template") return { content: { querySelector: () => null, firstElementChild: null } };
            return node();
        },
        addEventListener() {},
        body: { addEventListener(type, handler) { listeners[type] = handler; } },
    };
    const window = {};
    if (locale) window.gbT = (key, fallback) => locale[key] || fallback;
    vm.runInNewContext(read("botui/ui/suite/plugins/plugins-workflow.js"), { window, document });
    return {
        nodes,
        fail(status) {
            listeners["htmx:responseError"]({
                target: nodes["plugin-list"],
                detail: { xhr: { status, responseText: '{"error":"synthetic fixture"}' } },
            });
        },
        swap(support, signing) {
            nodes["plugin-list"] = node({ "data-support": support, "data-signing": signing });
            nodes["plugin-list"].id = "plugin-list";
            nodes["plugin-list"].querySelector = () => nodes["plugin-list"].child || null;
            listeners["htmx:afterSwap"]();
        },
    };
}
let passed = 0;
function check(value, message) { assert.ok(value, message); passed++; }
const blocked = fixture();
check(!blocked.nodes.pluginUploadBtn.disabled, "configured initial list keeps current upload state");
blocked.fail(429);
check(blocked.nodes["plugin-list"].innerHTML.includes("HTTP 429"), "rate limit reports HTTP 429 instead of unsupported");
check(!blocked.nodes["plugin-list"].innerHTML.includes("does not support plugin installation"), "no unsupported claim from an unstructured rate limit");
check(blocked.nodes.pluginUploadBtn.disabled && blocked.nodes.pluginUploadBtn.attrs["aria-disabled"] === "true", "rate limit remains fail closed");
check(blocked.nodes.pluginUploadBtn.title.includes("HTTP 429"), "disabled upload title agrees with list error");
check(!blocked.nodes["plugin-list"].innerHTML.includes("synthetic fixture"), "raw response not rendered");
blocked.nodes["plugins-find"].value = "still searching";
blocked.nodes["plugins-find"].input();
check(!String(blocked.nodes["plugin-list"].child?.textContent || "").includes("No installed plugin"), "search does not replace unavailable list with misleading results");
blocked.swap("supported", "missing");
check(blocked.nodes.pluginUploadBtn.disabled && blocked.nodes.pluginUploadBtn.title.includes("Plugin signing is not configured"), "explicit missing signing remains blocked after list recovery");
blocked.swap("unsupported", "configured");
check(blocked.nodes.pluginUploadBtn.disabled && blocked.nodes.pluginUploadBtn.title.includes("does not support plugin installation"), "explicit unsupported marker retains original warning");
blocked.swap("supported", "configured");
check(!blocked.nodes.pluginUploadBtn.disabled, "explicit configured server fragment preserves existing recovery");
for (const [status, expected] of [[401, "Authentication required"], [403, "permission to access"], [503, "temporarily unavailable"], [500, "HTTP 500"]]) {
    const current = fixture();
    current.fail(status);
    check(current.nodes["plugin-list"].innerHTML.includes(expected), "HTTP " + status + " gets an honest error");
    check(current.nodes.pluginUploadBtn.disabled, "HTTP " + status + " remains fail closed");
}
const pt = fixture("supported", "configured", { "gb-state-error-title": "Falha ao carregar", "error-http-503": "Serviço temporariamente indisponível" });
pt.fail(429);
check(pt.nodes["plugin-list"].innerHTML.includes("Falha ao carregar") && pt.nodes["plugin-list"].innerHTML.includes("Serviço temporariamente indisponível"), "existing translation keys are used for rate limit");
for (const locale of ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"]) {
    const errors = read("botlib/locales/" + locale + "/errors.ftl");
    const common = read("botlib/locales/" + locale + "/common.ftl");
    for (const key of ["error-http-401", "error-http-403", "error-http-503"]) check(errors.includes(key + " = "), locale + " " + key);
    for (const key of ["gb-state-error-title", "gb-state-error-desc"]) check(common.includes(key + " = "), locale + " " + key);
}
console.log("issue 4766 passive list status: " + passed + " checks PASS");
