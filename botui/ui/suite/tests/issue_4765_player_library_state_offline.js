"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");

const moduleDir = path.join(__dirname, "../player/modules");
const modules = ["01_state.js", "01b_lifecycle.js", "02_library.js"];

function element(tag = "div") {
    const attributes = {};
    const children = [];
    const handlers = {};
    let content = "";
    return {
        tag, attributes, children, handlers, isConnected: true,
        classList: { toggle() {} },
        setAttribute(name, value) { attributes[name] = String(value); },
        getAttribute(name) { return attributes[name]; },
        appendChild(child) { children.push(child); return child; },
        addEventListener(name, fn) { handlers[name] = fn; },
        get textContent() { return content + children.map(child => child.textContent).join(""); },
        set textContent(value) { content = String(value); children.length = 0; },
        set innerHTML(value) { content = String(value); children.length = 0; },
    };
}
function rootFixture() {
    const nodes = {
        "file-list": element(),
        "library-count": element("span"),
        "player-status": element(),
        "playerSearchClear": element("button"),
    };
    nodes["file-list"].setAttribute("aria-busy", "true");
    nodes["file-list"].textContent = "Loading media…";
    const root = { isConnected: true, querySelector: selector => nodes[selector.slice(1)] };
    return { root, nodes };
}

function fixture() {
    let current = rootFixture();
    let nextResult;
    const document = {
        getElementById: id => current.nodes[id] || null,
        querySelector: selector => current.root.querySelector(selector),
        querySelectorAll: () => [],
        createElement: tag => element(tag),
    };
    const window = {};
    const navigator = { onLine: true };
    const context = vm.createContext({
        document, window, navigator,
        syntheticList: () => nextResult,
    });
    for (const module of modules) {
        vm.runInContext(fs.readFileSync(path.join(moduleDir, module), "utf8"), context);
    }
    // Use the real traversal, rendering and owner lifecycle. Only the metadata
    // list transport is replaced; this test cannot reach Drive or play files.
    vm.runInContext("plListDir = function () { return syntheticList(); };", context);
    const claim = root => context.plClaimOwner(root);
    let owner = claim(current.root);
    return {
        context, navigator,
        get nodes() { return current.nodes; },
        get list() { return current.nodes["file-list"]; },
        get counter() { return current.nodes["library-count"]; },
        load(result) { nextResult = result; return context.plLoadLibrary(owner); },
        query(value) { context.plSetQuery(value); },
        filter(value) { context.plSetFilter(value); },
        reopen() { current = rootFixture(); owner = claim(current.root); },
        retry(result) {
            nextResult = result;
            const button = this.list.children[0].children.find(node => node.tag === "button");
            assert.ok(button && button.handlers.click, "Retry remains available");
            return button.handlers.click();
        },
    };
}
function pending() {
    let resolve;
    const promise = new Promise(r => { resolve = r; });
    return { promise, resolve };
}
function failure(status) {
    return Promise.reject(Object.assign(new Error("synthetic listing failure"), { status }));
}
const metadata = [{ name: "sample.txt", path: "sample.txt", size: 120, is_dir: false }];

test("search cannot replace a pending library load with a false empty state", async () => {
    const f = fixture();
    const request = pending();
    const loading = f.load(request.promise);
    f.query("sample");
    assert.match(f.list.textContent, /Loading media/);
    assert.equal(f.list.getAttribute("aria-busy"), "true");
    request.resolve(metadata); await loading;
    assert.match(f.list.textContent, /sample.txt/);
    assert.equal(f.list.getAttribute("aria-busy"), "false");
});

test("filter keeps failed listing error, retry and unknown count", async () => {
    const f = fixture();
    await f.load(failure(500));
    f.filter("document");
    assert.match(f.list.textContent, /Could not load your Drive media/);
    assert.equal(f.list.children[0].getAttribute("role"), "alert");
    assert.equal(f.counter.textContent, "");
    await f.retry(Promise.resolve(metadata));
    assert.match(f.list.textContent, /sample.txt/);
    assert.equal(f.counter.textContent, "1 files");
});

test("search keeps sign-in explanation after unauthorized response", async () => {
    const f = fixture();
    await f.load(failure(401));
    f.query("sample");
    assert.match(f.list.textContent, /Sign in to view your Drive media/);
    assert.equal(f.list.children[0].getAttribute("role"), "alert");
});

test("failed refresh cannot re-display previously loaded rows or count", async () => {
    const f = fixture();
    await f.load(Promise.resolve(metadata));
    assert.equal(f.counter.textContent, "1 files");
    await f.load(failure(503));
    f.query("sample");
    assert.match(f.list.textContent, /Could not load your Drive media/);
    assert.doesNotMatch(f.list.textContent, /sample.txt/);
    assert.equal(f.counter.textContent, "");
});

test("successful empty list still displays truthful empty state", async () => {
    const f = fixture();
    await f.load(Promise.resolve([]));
    f.query("sample");
    assert.match(f.list.textContent, /No media in your Drive yet/);
    assert.equal(f.counter.textContent, "0 files");
});

test("filtering successful metadata still distinguishes no match", async () => {
    const f = fixture();
    await f.load(Promise.resolve(metadata));
    f.filter("image");
    assert.match(f.list.textContent, /No files match this filter/);
    f.filter("all");
    f.query("missing");
    assert.match(f.list.textContent, /No files match "missing"/);
});

test("new owner cannot show stale prior rows while its load is pending", async () => {
    const f = fixture();
    await f.load(Promise.resolve(metadata));
    f.reopen();
    const request = pending();
    const loading = f.load(request.promise);
    f.filter("all");
    assert.match(f.list.textContent, /Loading media/);
    request.resolve([]); await loading;
    assert.match(f.list.textContent, /No media in your Drive yet/);
});
