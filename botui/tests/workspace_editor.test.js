"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

function fixture(fetch) {
    const nodes = new Map();
    function node() {
        return {
            dataset: {}, isConnected: true, children: [], handlers: {},
            classList: { add() {}, remove() {}, toggle() {} },
            setAttribute() {}, querySelectorAll() { return []; },
            querySelector() { return null; },
            addEventListener(name, fn) { this.handlers[name] = fn; },
            replaceChildren() { this.children = []; },
            appendChild(child) { this.children.push(child); },
        };
    }
    const root = node();
    const select = root.querySelector = selector => {
        if (!nodes.has(selector)) nodes.set(selector, node());
        return nodes.get(selector);
    };
    const context = {
        window: node(), document: { querySelector: () => root, createElement: node },
        MutationObserver: class { observe() {} }, setTimeout, clearTimeout, fetch,
    };
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../ui/suite/workspace/workspace-inline.js"), "utf8"), context);
    return { open: context.window.openWorkspacePage, select };
}

const rich = { block_type: "text", content: { text: { segments: [{ text: "A", annotations: { bold: true } }] } } };
function response(id) {
    return { ok: true, json: async () => ({ id, title: id, blocks: [{ type: "text", content: "" }, rich] }) };
}

test("failed navigation save stays on source and retries the same blocks before switching", async () => {
    const writes = [];
    const { open, select } = fixture(async (url, options) => {
        if (options.method !== "PUT") return response(url.split("/")[4]);
        writes.push([url, JSON.parse(options.body)]);
        return { ok: writes.length > 1, json: async () => ({ ok: true }) };
    });
    await open("first");
    const blocks = select("#blocks-container");
    const item = blocks.children[0];
    item.innerText = "first\nsecond";
    blocks.handlers.input({ target: { closest: () => item } });
    await open("next");
    assert.equal(select("#page-title").value, "first");
    await open("next");
    assert.equal(select("#page-title").value, "next");
    assert.deepEqual(writes[0], ["/api/ui/pages/first/editor", { blocks: [
        { type: "text", content: "first\nsecond" }, rich,
    ] }]);
    assert.deepEqual(writes[1], writes[0]);
});

test("late response from an older selection cannot replace the active editor", async () => {
    let release;
    const { open, select } = fixture(url => url.includes("/slow/")
        ? new Promise(resolve => { release = resolve; }) : response("fast"));
    const slow = open("slow");
    await new Promise(resolve => setImmediate(resolve));
    await open("fast");
    release(response("slow"));
    await slow;
    assert.equal(select("#page-title").value, "fast");
    assert.equal(select("#page-content").inert, false);
});
