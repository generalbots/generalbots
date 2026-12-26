#!/usr/bin/env node
"use strict";
// #4745: exercise real queue filter/render functions using synthetic metadata.
// No API, credentials, client messages, agent actions or conversation mutation.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (p) => fs.readFileSync(path.join(ROOT, p), "utf8");

function fixture(locale = {}) {
    const nodes = new Map();
    const document = { getElementById(id) {
        if (!nodes.has(id)) nodes.set(id, { innerHTML: "", textContent: "", value: "" });
        return nodes.get(id);
    } };
    const get = (id) => document.getElementById(id);
    const app = {
        t(key, fallback, params) {
            return Object.entries(params || {}).reduce((out, [name, value]) =>
                out.replaceAll("{" + name + "}", String(value)), locale[key] || fallback);
        },
        esc(value) {
            return String(value ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
        },
        fmtTime: (seconds) => String(seconds) + "s",
        state: {
            queue: [{ id: "fixture-only", user_name: "Synthetic queue entry", topic: "Synthetic topic",
                status: "queued", channel: "chat", wait_seconds: 42, priority: "normal" }],
            agents: [], sla: null,
        },
        api() { throw new Error("Network or agent action outside test"); },
    };
    vm.runInNewContext(read("botui/ui/suite/handoff/modules/02_queue_agents.js"),
        { document, window: { HandoffApp: app } }, { filename: "02_queue_agents.js" });
    return {
        app, get,
        filter(search, channel = "") {
            get("handoffSearch").value = search;
            get("handoffChannelFilter").value = channel;
            app.applyQueueFilter();
            return get("queue-list").innerHTML;
        },
    };
}

let passed = 0;
function check(condition, label) { assert.ok(condition, label); passed++; }
const f = fixture();
const snapshot = JSON.stringify(f.app.state.queue);
const initial = f.filter("");
check(initial.includes("Synthetic queue entry"), "unfiltered non-empty queue renders");
check(f.get("stat-queue").textContent === 1, "unfiltered queue count is one");
let output = f.filter("some unrelated term");
check(output.includes("No matching results") && !output.includes("No open handoffs"), "search with hidden rows reports no match rather than an empty queue");
check(output.includes("No results match the current filters.") && !output.includes("When a customer asks"), "filtered guidance does not imply no open work");
check(f.get("stat-queue").textContent === 1, "overall queue count does not change upon filtering");
check(!output.includes("data-handoff-claim") && !output.includes("Synthetic queue entry"), "filtered entries and actions remain hidden");
output = f.filter("", "email");
check(output.includes("No matching results") && !output.includes("No open handoffs"), "channel mismatch reports filtered results");
output = f.filter("synthetic", "chat");
check(output.includes("Synthetic queue entry"), "matching search and channel recover the row");
output = f.filter("");
check(output === initial && JSON.stringify(f.app.state.queue) === snapshot, "clearing filter restores unchanged queue and controls");
f.app.state.queue = [];
output = f.filter("");
check(output.includes("No open handoffs") && output.includes("When a customer asks"), "confirmed empty queue retains first-use guidance");
check(f.get("stat-queue").textContent === 0, "empty count remains zero");
const localized = fixture({ "gb-state-filtered-title": "Nenhum resultado correspondente",
    "gb-state-filtered-desc": "Nenhum resultado corresponde aos filtros atuais." });
output = localized.filter("no matching record");
check(output.includes("Nenhum resultado correspondente") && output.includes("Nenhum resultado corresponde aos filtros atuais."), "existing localized keys render");
for (const locale of ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"]) {
    const common = read("botlib/locales/" + locale + "/common.ftl");
    for (const key of ["gb-state-filtered-title", "gb-state-filtered-desc"])
        check(common.includes(key + " = "), locale + ": existing " + key);
}
console.log("issue 4745 Handoff filtered queue: " + passed + " checks PASS; zero API calls");
