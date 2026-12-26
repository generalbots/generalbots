"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");

const suite = path.join(__dirname, "..");
const modules = [
    "designer-inline-state.js",
    "designer-inline-nodes.js",
    "designer-inline-context-menu.js",
    "designer-inline-search.js"
];

function fixture(logger, readyState = "loading") {
    const events = {}, messages = [];
    function element(id) {
        return {
            id, style: {}, dataset: {}, textContent: "uninitialized",
            addEventListener(name, handler) {
                (events[id + ":" + name] ||= []).push(handler);
            },
            classList: { add() {}, remove() {} }
        };
    }
    const elements = Object.fromEntries([
        "canvas", "canvas-inner", "canvas-container", "context-menu",
        "node-count", "connection-count"
    ].map(id => [id, element(id)]));
    const document = {
        currentScript: null, readyState, body: element("body"),
        getElementById(id) { return elements[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        addEventListener(name, handler) {
            (events["document:" + name] ||= []).push(handler);
        }
    };
    const context = {
        document, URLSearchParams,
        location: { search: "", hash: "" },
        console: { warn(message) { messages.push(message); } },
        fetch() { throw new Error("Network is forbidden in passive Designer fixture"); }
    };
    if (logger !== undefined) context.gbLog = logger;
    context.window = context;
    vm.createContext(context);
    function load() {
        modules.forEach(name => vm.runInContext(
            fs.readFileSync(path.join(suite, name), "utf8"), context, { filename: name }
        ));
    }
    function dispatch(key, event) {
        (events[key] || []).forEach(handler => handler(event));
    }
    return { context, elements, events, messages, load, dispatch };
}

function assertBoot(f, nodes, connections) {
    assert.equal(f.elements["node-count"].textContent, nodes + " nodes");
    assert.equal(f.elements["connection-count"].textContent, connections + " connections");
    assert.equal(f.context.GBDesignerState.history.length, 1);
    assert.equal(f.context.GBDesignerState.history[0].nodes.length, nodes);
    assert.equal(f.context.GBDesignerState.history[0].connections.length, connections);
    assert.equal(f.elements.canvas.style.touchAction, "none");
    assert.ok(f.events["canvas-inner:dragover"]?.length);
    assert.ok(f.events["canvas:contextmenu"]?.length);
    assert.deepEqual(f.messages, []);
}

test("standalone DOM-ready boot works without shared debug logger", async () => {
    const f = fixture(undefined);
    f.load();
    f.dispatch("document:DOMContentLoaded");
    await Promise.resolve();
    assertBoot(f, 0, 0);
    assert.doesNotThrow(() => f.context.initializeCanvas());
});

test("already-ready passive graph/status boot does not require a logger", async () => {
    const f = fixture(undefined, "complete");
    // Load the actual state module first, then seed passive graph metadata.
    vm.runInContext(fs.readFileSync(path.join(suite, modules[0]), "utf8"), f.context);
    const state = f.context.GBDesignerState;
    state.nodes.set("node-1", { id: "node-1", type: "SET", fields: {} });
    state.nodes.set("node-2", { id: "node-2", type: "SET", fields: {} });
    state.connections.push({ from: "node-1", to: "node-2" });
    // Actual remaining modules, including the boot dispatcher. No BASIC is run.
    modules.slice(1).forEach(name => vm.runInContext(
        fs.readFileSync(path.join(suite, name), "utf8"), f.context, { filename: name }
    ));
    await Promise.resolve();
    assertBoot(f, 2, 1);
});

test("partial debug logger does not break blank startup or shell swap", async () => {
    const f = fixture({ debug: null });
    f.load();
    f.dispatch("document:DOMContentLoaded");
    f.dispatch("body:htmx:afterSwap", { detail: { target: { id: "main-content" } } });
    await Promise.resolve();
    assertBoot(f, 0, 0);
});

test("available logger still receives diagnostic lifecycle messages", async () => {
    const debug = [];
    const logger = { debug(message) {
        assert.equal(this, logger);
        debug.push(message);
    } };
    const f = fixture(logger);
    f.load();
    f.dispatch("document:DOMContentLoaded");
    f.context.initializeCanvas(); // No .canvas-loaded or content.
    await Promise.resolve();
    assertBoot(f, 0, 0);
    assert.ok(debug.includes("initDesigner called"));
    assert.ok(debug.includes("initializeCanvas called"));
    assert.ok(debug.includes("No canvas-loaded element found"));
});
