#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const nextTurn = () => new Promise((resolve) => setImmediate(resolve));
const cacheKey = "gb-plan-data:default:anonymous";
const serverId = "12345678-1234-1234-1234-123456789012";
const plan = (title, tasks = []) => JSON.stringify({ id: "default", title, tasks, members: [] });

function mount(storage, calls, writes) {
    const document = createDocument();
    for (const [id, tag] of [
        ["plan-content", "div"], ["plan-modal-container", "div"], ["newTaskBtn", "button"],
        ["planTitle", "input"], ["saveStatus", "p"], ["importBtn", "button"]
    ]) {
        const node = document.createElement(tag);
        node.id = id;
        document.body.appendChild(node);
    }
    const events = new Map();
    const sandbox = {
        document,
        localStorage: {
            getItem(key) { return storage.get(key) ?? null; },
            setItem(key, value) { writes.push({ key, value }); storage.set(key, value); }
        },
        sessionStorage: { getItem: () => null },
        addEventListener(name, run) { events.set(name, run); },
        GBModal: { alert() {} },
        gbFormatDate: () => "date",
        fetch(url, options) {
            calls.push({ url, body: JSON.parse(options.body) });
            return Promise.resolve({ ok: true, json: async () => ({ ok: true, plan: { id: serverId } }) });
        }
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    for (const name of ["01_state_helpers", "02_render", "03_editor_actions", "04_boot"]) {
        const filename = path.join(__dirname, "../plan/modules", name + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    }
    events.get("DOMContentLoaded")();
    return { app: sandbox.__gbPlan, document, content: document.getElementById("plan-content") };
}

async function check() {
    const saved = plan("Alpha");
    const storage = new Map([[cacheKey, saved]]);
    const calls = [];
    const writes = [];
    let view;
    for (let i = 0; i < 2; i++) {
        view = mount(storage, calls, writes);
        assert.equal(view.app.Store.loadState, "ready");
        assert.equal(view.app.Store.data.title, "Alpha");
        assert.equal(view.app.Store.data.tasks.length, 0);
        assert.equal(view.document.getElementById("planTitle").value, "Alpha");
        assert.match(view.content.textContent, /This plan has no tasks/);
    }
    assert.equal(storage.get(cacheKey), saved);
    assert.equal(calls.length, 0);
    assert.equal(writes.length, 0);

    const input = view.document.getElementById("plan-import-input");
    input.files = [{ text: async () => plan("Empty import") }];
    input.dispatchEvent({ type: "change", target: input });
    await nextTurn();
    assert.equal(view.app.Store.data.title, "Empty import");
    assert.equal(JSON.parse(storage.get(cacheKey)).tasks.length, 0);
    assert.equal(writes.length, 1);
    assert.equal(calls.length, 0);

    view = mount(storage, calls, writes);
    assert.equal(view.app.Store.data.title, "Empty import");
    assert.equal(writes.length, 1);
    const sample = Array.from(view.content.querySelectorAll("button"))
        .find((button) => button.textContent === "Add sample tasks");
    assert(sample);
    sample.click();
    await nextTurn();
    assert.equal(view.app.Store.data.tasks.length, 7);
    assert.equal(view.app.Store.data.title, "Empty import");
    assert.equal(calls.filter((call) => call.url === "/api/plan/task").length, 7);
    const ids = view.app.Store.data.tasks.map((task) => task.id).join(",");
    assert.equal(view.app.Store.seed(), false);
    view = mount(storage, calls, writes);
    assert.equal(view.app.Store.data.tasks.map((task) => task.id).join(","), ids);

    const damaged = "{ malformed";
    storage.set(cacheKey, damaged);
    const before = { calls: calls.length, writes: writes.length };
    view = mount(storage, calls, writes);
    assert.equal(view.app.Store.loadState, "unreadable");
    assert.match(view.content.textContent, /Could not read/);
    assert.equal(view.document.getElementById("newTaskBtn").disabled, true);
    assert.equal(view.app.Store.seed(), false);
    view.app.Store.save();
    assert.equal(storage.get(cacheKey), damaged);
    assert.equal(calls.length, before.calls);
    assert.equal(writes.length, before.writes);

    storage.set(cacheKey, saved);
    view.content.querySelector("button").click();
    assert.equal(view.app.Store.loadState, "ready");
    assert.equal(view.app.Store.data.tasks.length, 0);
    assert.equal(view.document.getElementById("newTaskBtn").disabled, false);
    assert.equal(writes.length, before.writes);

    const firstUse = mount(new Map(), [], []);
    assert.match(firstUse.content.textContent, /New task/);
    firstUse.content.querySelector("button").click();
    assert.equal(firstUse.app.Store.data.tasks.length, 1);
    assert(firstUse.document.getElementById("f-title"));
}

check().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
