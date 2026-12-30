"use strict";
// #4766 / #4362 — use real Designer fixture shapes and the standalone event handlers.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const read = file => fs.readFileSync(path.resolve(__dirname, "..", file), "utf8");
const sample = state => JSON.parse(read(
    "../../../../botserver/crates/botdesigner/fixtures/plugins/sample_" + state + "_4766.json"
));

function node(attrs = {}) {
    return {
        children: [], events: {}, dataset: {},
        set innerHTML(value) { this.html = value; this.children = []; },
        get innerHTML() { return this.html; },
        addEventListener(type, fn) { this.events[type] = fn; },
        appendChild(child) { this.children.push(child); },
        setAttribute(key, value) { attrs[key] = value; },
        removeAttribute(key) { delete attrs[key]; },
        hasAttribute(key) { return key in attrs; },
        getAttribute(key) { return attrs[key] ?? null; },
        querySelectorAll() { return []; }, querySelector() { return null; }, focus() {},
    };
}
const nodes = {};
for (const id of ["plugin-list", "pluginUploadBtn", "pluginReloadBtn", "plugins-find", "fileInput",
    "plugin-preview", "plugin-preview-body", "plugin-preview-status", "plugins-status"]) {
    nodes[id] = Object.assign(node(), { id });
}
const preview = nodes["plugin-preview"];
preview.hidden = true;
preview.querySelector = () => node();
const install = node();
const document = Object.assign(node(), {
    body: node(), getElementById: id => nodes[id],
    querySelector: selector => selector === "[data-plugin-preview-install]" ? install : null,
    createElement(tag) {
        const element = node();
        if (tag === "template") element.content = node();
        return element;
    },
});
const readers = [];
const processed = [];
const window = { htmx: { process: el => processed.push(el) }, gbT: (key, fallback) =>
    key === "gb-state-retry" ? "Reintentar" : fallback };
const context = vm.createContext({
    document, window, FileReader: class { readAsText() { readers.push(this); } },
});
for (const file of ["plugins-state.js", "plugins-workflow.js"]) vm.runInContext(read(file), context);
const list = nodes["plugin-list"];
const reload = nodes.pluginReloadBtn;
const upload = nodes.pluginUploadBtn;
function request(type, source, status, target = list) {
    const detail = { target, requestConfig: { elt: source }, shouldSwap: status === 200,
        xhr: { status, responseText: "<p>unrelated response</p>" } };
    document.body.events[type]({ type, target, detail });
    return detail;
}
assert.ok(upload.disabled && reload.disabled);
request("htmx:responseError", node(), 403, node());
assert.equal(list.children.length, 0);
assert.equal(nodes["plugins-status"].children.length, 0);
assert.equal(request("htmx:beforeSwap", list, 200).shouldSwap, false);
assert.equal(list.getAttribute("data-load-state"), "failed");
for (const [type, status, state] of [
    ["htmx:responseError", 403, "forbidden"], ["htmx:responseError", 429, "rate-limited"],
    ["htmx:sendError", 0, "failed"], ["htmx:timeout", 0, "failed"],
]) {
    const retry = list.children.at(-1);
    assert.equal(retry, processed.at(-1));
    assert.equal(retry.getAttribute("hx-get"), "/api/ui/plugins");
    assert.equal(retry.textContent, "Reintentar");
    request(type, retry, status);
    assert.equal(list.getAttribute("data-load-state"), state);
    assert.ok(upload.disabled && reload.disabled);
}
list.removeAttribute("data-load-state");
list.setAttribute("data-signing", "missing");
document.body.events["htmx:afterSwap"]();
assert.ok(upload.disabled && reload.disabled);
list.setAttribute("data-signing", "configured");
const card = node({ "data-plugin-functions": "lookup_customer" });
list.querySelectorAll = selector => selector === ".plugin-card" ? [card] : [];
document.body.events["htmx:afterSwap"]();
assert.ok(!upload.disabled && !reload.disabled);
const search = nodes["plugins-find"];
search.value = "unrelated";
search.events.input();
assert.ok(card.hidden);
search.value = "LOOKUP_CUSTOMER";
search.events.input();
assert.equal(card.hidden, false);
const xhr = { status: 403, responseText: "<p>error without a list</p>" };
const parse = body => body.includes("fresh") ? { root: node(), body } : null;
let commits = 0;
const bound = [];
context.document.body.addEventListener = (type, handler) => bound.push([type, handler]);
context.window.GBPluginState((key, fallback) => fallback).bindListRequests(parse, () => { commits++; }, () => {});
const before = { type: "htmx:beforeSwap", target: list, detail: { target: list, requestConfig: { elt: reload }, shouldSwap: false, xhr } };
bound.find(([type]) => type === "htmx:beforeSwap")[1](before);
assert.equal(before.detail.shouldSwap, false);
assert.equal(commits, 0, "a bare error fragment is rejected");
assert.equal(commits, 0);
const after = { type: "htmx:responseError", target: list, detail: { target: list, requestConfig: { elt: reload }, xhr } };
bound.find(([type]) => type === "htmx:responseError")[1](after);
assert.equal(commits, 0, "bare error markup never replaces the list");
request("htmx:responseError", reload, 502);
assert.match(nodes["plugins-status"].children[0].textContent, /reload/);
assert.equal(list.getAttribute("data-load-state"), null);

const input = nodes.fileInput;
function select(manifest) {
    input.files = [{ name: "manifest.json" }];
    input.events.change.call(input);
    const reader = readers.at(-1);
    reader.result = JSON.stringify(manifest);
    return () => reader.onload();
}
const enabled = sample("enabled");
const disabled = sample("disabled");
const stale = select(enabled);
select(disabled)();
stale();
assert.equal(preview.hidden, false);
assert.match(nodes["plugin-preview-body"].html, /list_notes/);
assert.doesNotMatch(nodes["plugin-preview-body"].html, /lookup_customer/);
assert.equal(install.disabled, false);
select(enabled)();
assert.match(nodes["plugin-preview-body"].html, /lookup_customer/);
assert.match(nodes["plugin-preview-body"].html, /Activation status: Enabled/);
const validate = window.GBPluginState((key, fallback) => fallback).validateManifest;
for (const bad of [{ name: {} }, { name: "../example" }, { version: 1 }]) {
    assert.ok(validate(JSON.stringify({ ...enabled, ...bad })).error);
}
for (const bad of [{ params: {} }, { params: [{}] }, { name: "bad name" },
    { method: "TRACE" }, { path: "/../admin" }]) {
    assert.ok(validate(JSON.stringify({ ...enabled, functions: [{ ...enabled.functions[0], ...bad }] })).error);
}
console.log("Plugins fixture previews, discovery, request isolation and retry: PASS");
