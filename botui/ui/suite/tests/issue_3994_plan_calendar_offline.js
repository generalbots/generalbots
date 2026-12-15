#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

process.env.TZ = "America/New_York";

function civil(timestamp) {
    const d = new Date(timestamp);
    return [d.getFullYear(), d.getMonth() + 1, d.getDate()]
        .map((value) => String(value).padStart(2, "0")).join("-");
}

function boot(frozenTime) {
    let now = frozenTime;
    class FrozenDate extends Date {
        constructor(...args) {
            if (args.length) super(...args);
            else super(now);
        }

        static now() { return now; }
    }

    const document = createDocument();
    const modal = document.createElement("div");
    modal.id = "plan-modal-container";
    document.body.appendChild(modal);
    const calls = [];
    const cache = new Map();
    const sandbox = {
        Date: FrozenDate,
        document,
        console,
        localStorage: {
            getItem(key) { return cache.get(key) ?? null; },
            setItem(key, value) { cache.set(key, value); }
        },
        sessionStorage: { getItem() { return null; } },
        fetch(url, options) {
            calls.push({ url, body: JSON.parse(options.body) });
            return Promise.resolve({ ok: true });
        }
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    // The date logic must be testable while Gantt rendering is unavailable.
    for (const name of ["01_state_helpers", "03_editor_actions"]) {
        const filename = path.join(__dirname, "../plan/modules", name + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    }
    return { app: sandbox.__gbPlan, calls, cache, document, freeze: (time) => { now = time; } };
}

const { app, calls, cache, document, freeze } = boot(new Date(2026, 11, 15, 16).getTime());
app.Store.load();
app.Store.data.id = "12345678-1234-1234-1234-123456789012";
app.promptNewTask("todo");
assert.equal(document.getElementById("f-start").getAttribute("value"), "2026-12-15");
assert.equal(document.getElementById("f-end").getAttribute("value"), "2026-12-22");
assert.equal(calls.length, 1);
assert.equal(calls[0].url, "/api/plan/task");
assert.equal(civil(calls[0].body.start), "2026-12-15");
assert.equal(civil(calls[0].body.end), "2026-12-22");

const existing = { id: "existing", start: app.today() + 12 * 3600000, end: app.today() + 13 * 3600000 };
app.Store.data.tasks = [existing];
app.Store.save();
const cachedPlan = Array.from(cache.values()).pop();
app.Store.data.tasks = [];
app.Store.load();
assert.deepEqual(JSON.parse(JSON.stringify(app.Store.data.tasks[0])), existing);
assert.equal(app.daysBetween(existing.start, existing.end), 0);
assert.equal(app.daysBetween(existing.start, app.today()), 0);
assert.equal(cachedPlan, Array.from(cache.values()).pop());
assert.equal(app.timelineBounds([existing]).totalDays, 34);

freeze(new Date(2026, 2, 14, 16).getTime());
app.Store.data.tasks = [];
assert.equal(app.Store.seed(), true);
const [first, second] = app.Store.data.tasks;
assert.equal(civil(first.start), "2026-02-28");
assert.equal(civil(first.end), "2026-03-07");
assert.equal(app.daysBetween(first.start, first.end), 7);
assert.equal(app.daysBetween(second.start, second.end), 5);
assert.equal((second.end - second.start) / 3600000, 119);
const bounds = app.timelineBounds(app.Store.data.tasks);
assert.equal(civil(bounds.start), "2026-02-28");
assert.equal(bounds.totalDays, 48);

const saturday = new Date(2026, 9, 31, 9).getTime();
const sunday = app.addDays(saturday, 1);
assert.equal(civil(sunday), "2026-11-01");
assert.equal(new Date(sunday).getHours(), 9);
assert.equal((sunday - saturday) / 3600000, 25);
assert.equal(civil(app.inputToTime("2026-12-22")), "2026-12-22");
