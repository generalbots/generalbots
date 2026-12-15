#!/usr/bin/env node
"use strict";

/*
 * #4085 — a late transfer result belongs to the conversation that submitted it.
 * The shipped Handoff modules run against the shared tiny DOM
 * (botui/tests/lib/mini_dom.js); no server, browser or network is used.
 *
 * Contracts:
 *   - A late success while B is being edited keeps B's recipient, note, status,
 *     focus, dialog visibility and active id untouched.
 *   - A late 409/network failure also leaves B untouched but refreshes only A.
 *   - Closing and reopening A while A is pending blocks a duplicate submit and
 *     a late result does not close the reopened dialog.
 *   - A's event and its original reason/time render only in A's transcript.
 *
 * Run: node botui/ui/suite/tests/issue_4085_transfer_result_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const src = (relative) => fs.readFileSync(path.join(SUITE, relative), "utf8");

const EVENT_TIME = "2026-05-01T10:00:00Z";

function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function mount(document, tag, id) {
    const node = document.createElement(tag);
    if (id) node.setAttribute("id", id);
    document.body.appendChild(node);
    return node;
}

function deferred() {
    let resolve;
    let reject;
    const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
    return { promise, resolve, reject };
}

function boot() {
    const document = createDocument();
    document.readyState = "loading";
    const nodes = {
        modal: mount(document, "div", "handoffTransferModal"),
        select: mount(document, "select", "transferAgentSelect"),
        reason: mount(document, "select", "transferReasonSelect"),
        note: mount(document, "textarea", "transferNote"),
        recipient: mount(document, "dd", "transfer-preview-recipient"),
        channel: mount(document, "dd", "transfer-preview-channel"),
        availability: mount(document, "dd", "transfer-preview-availability"),
        previewReason: mount(document, "dd", "transfer-preview-reason"),
        state: mount(document, "dd", "transfer-preview-state"),
        status: mount(document, "p", "transfer-preview-status"),
        confirm: mount(document, "button", "handoff-transfer-confirm"),
        thread: mount(document, "div", "conversation-thread")
    };
    nodes.modal.style.display = "none";
    nodes.select.options = [];
    nodes.select.selectedOptions = [];
    nodes.reason.options = [{ value: "skill" }, { value: "workload" }, { value: "escalation" }];
    nodes.reason.selectedOptions = [];

    const requests = [];
    const pendingRequests = [];
    const counters = { loadQueue: 0, loadAgents: 0 };

    const sandbox = {
        document,
        console,
        setTimeout() { return 0; },
        clearTimeout() {},
        __GB_SESSION__: {
            user_id: "user-1", session_id: "session-1",
            organization_id: "org-1", bot_id: "bot-1"
        }
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    const context = vm.createContext(sandbox);

    vm.runInContext(src("handoff/modules/01_core.js"), context, { filename: "handoff/01_core.js" });
    vm.runInContext(src("handoff/modules/05_helpers_boot.js"), context, { filename: "handoff/05_helpers_boot.js" });
    const app = sandbox.HandoffApp;
    assert(app, "handoff core boots");

    app.state.queue = [
        { id: "A", user_name: "Ana", channel: "webchat", status: "pending", wait_seconds: 10 },
        { id: "B", user_name: "Ben", channel: "chat", status: "pending", wait_seconds: 20 }
    ];
    app.state.agents = [
        { id: "agent-a", name: "Agent A", status: "online" },
        { id: "agent-b", name: "Agent B", status: "busy" }
    ];

    app.renderQueue = function () {};
    app.loadAgents = async function () { counters.loadAgents += 1; };
    app.loadQueue = async function () { counters.loadQueue += 1; };
    app.openConversation = async function (id) {
        this.state.current = (this.state.queue || []).filter((row) => String(row.id) === String(id))[0] || null;
        document.getElementById("conversation-thread").innerHTML = "";
    };
    app.closeConversation = function () { this.state.current = null; };
    app.openTransfer = function (id) {
        this._currentTransferId = id;
        document.getElementById("handoffTransferModal").style.display = "flex";
    };
    app.api = function (url, options) {
        const call = { url, options };
        requests.push(call);
        const request = pendingRequests.shift();
        assert(request, "unexpected transfer request " + url);
        return request.promise;
    };

    vm.runInContext(src("handoff/modules/06_ownership_transfer.js"), context, { filename: "handoff/06_ownership_transfer.js" });
    assert.strictEqual(typeof app.confirmTransfer, "function", "the transfer module loads");

    function choose(select, value, label) {
        select.value = value;
        select.selectedOptions = value ? [{ textContent: label }] : [];
    }

    function openTransferFor(id, agent, reason, notes) {
        app.openTransfer(id);
        choose(nodes.select, agent.value, agent.label);
        choose(nodes.reason, reason.value, reason.label);
        nodes.note.value = notes;
    }

    return { document, app, nodes, requests, pendingRequests, counters, choose, openTransferFor };
}

const AGENT_A = { value: "agent-a", label: "Agent A" };
const AGENT_B = { value: "agent-b", label: "Agent B" };
const WORKLOAD = { value: "workload", label: "Workload balancing" };
const ESCALATION = { value: "escalation", label: "Customer escalation" };

function successFor(id, agentName) {
    return {
        queue: { id, status: "assigned", agent_name: agentName, channel: id === "A" ? "webchat" : "chat" },
        event: {
            id: "event-" + id,
            kind: "transferred",
            created_at: EVENT_TIME,
            payload: { agent_name: agentName, reason: "workload" }
        }
    };
}

const checks = [];
function check(name, run) { checks.push({ name, run }); }

check("late success keeps B's dialog, recipient, note, preview and focus", async () => {
    const booted = boot();
    const { app, nodes } = booted;
    const request = deferred();
    booted.pendingRequests.push(request);

    booted.openTransferFor("A", AGENT_A, WORKLOAD, "Case A note");
    const operation = app.confirmTransfer();
    await flush();
    assert.strictEqual(booted.requests.length, 1, "A submitted once");

    app.closeTransferModal();
    booted.openTransferFor("B", AGENT_B, ESCALATION, "Case B note");
    const bFocus = booted.document.activeElement;
    await app.openConversation("B");

    request.resolve(successFor("A", "Agent A"));
    await operation;
    await flush();

    assert.strictEqual(nodes.modal.style.display, "flex", "B's dialog stays open");
    assert.strictEqual(app._currentTransferId, "B", "B remains the active transfer");
    assert.strictEqual(nodes.select.value, "agent-b", "B's recipient is unchanged");
    assert.strictEqual(nodes.note.value, "Case B note", "B's internal note is unchanged");
    assert.strictEqual(nodes.status.textContent, "", "B shows no A status message");
    assert.strictEqual(nodes.state.getAttribute("data-state"), "proposed", "B's preview is not marked accepted");
    assert.strictEqual(nodes.confirm.disabled, false, "B can still submit");
    assert.strictEqual(booted.document.activeElement, bFocus, "A does not steal B's focus");
    assert.strictEqual(nodes.thread.querySelectorAll("[data-transfer-event]").length, 0,
        "A's event never paints B's transcript");
});

check("late 409 leaves B untouched and refreshes only A", async () => {
    const booted = boot();
    const { app, nodes } = booted;
    const request = deferred();
    booted.pendingRequests.push(request);

    booted.openTransferFor("A", AGENT_A, WORKLOAD, "Case A note");
    const operation = app.confirmTransfer();
    await flush();

    app.closeTransferModal();
    booted.openTransferFor("B", AGENT_B, ESCALATION, "Case B note");
    const bFocus = booted.document.activeElement;
    const before = booted.counters.loadQueue;

    request.reject(Object.assign(new Error("Conflict"), { status: 409 }));
    await operation;
    await flush();

    assert.strictEqual(nodes.modal.style.display, "flex", "B's dialog stays open after 409");
    assert.strictEqual(app._currentTransferId, "B", "B remains active after 409");
    assert.strictEqual(nodes.note.value, "Case B note", "B's note survives A's 409");
    assert.strictEqual(nodes.status.textContent, "", "B never shows A's target-lost message");
    assert.strictEqual(nodes.confirm.disabled, false, "B can submit after A's 409");
    assert.strictEqual(booted.document.activeElement, bFocus, "A's 409 does not focus B's status");
    assert(booted.counters.loadQueue > before, "A's owner is refreshed after 409");

    const retry = deferred();
    booted.pendingRequests.push(retry);
    const second = app.confirmTransfer();
    await flush();
    assert.strictEqual(booted.requests.length, 2, "B still submits after A's failure");
    retry.resolve(successFor("B", "Agent B"));
    await second;
    await flush();
});

check("late network failure leaves B usable", async () => {
    const booted = boot();
    const { app, nodes } = booted;
    const request = deferred();
    booted.pendingRequests.push(request);

    booted.openTransferFor("A", AGENT_A, WORKLOAD, "Case A note");
    const operation = app.confirmTransfer();
    await flush();

    app.closeTransferModal();
    booted.openTransferFor("B", AGENT_B, ESCALATION, "Case B note");
    const bFocus = booted.document.activeElement;

    request.reject(new Error("network down"));
    await operation;
    await flush();

    assert.strictEqual(nodes.modal.style.display, "flex", "B's dialog stays open");
    assert.strictEqual(nodes.note.value, "Case B note", "B's note is unchanged");
    assert.strictEqual(nodes.status.textContent, "", "B shows no A failure text");
    assert.strictEqual(nodes.confirm.disabled, false, "B remains submittable");
    assert.strictEqual(booted.document.activeElement, bFocus, "focus stays on B");

    const retry = deferred();
    booted.pendingRequests.push(retry);
    const second = app.confirmTransfer();
    await flush();
    assert.strictEqual(booted.requests.length, 2, "B submits after A's network failure");
    retry.resolve(successFor("B", "Agent B"));
    await second;
    await flush();
});

check("reopening A during its pending transfer blocks duplicates and survives the result", async () => {
    const booted = boot();
    const { app, nodes } = booted;
    const request = deferred();
    booted.pendingRequests.push(request);

    booted.openTransferFor("A", AGENT_A, WORKLOAD, "Case A note");
    const operation = app.confirmTransfer();
    await flush();

    app.closeTransferModal();
    booted.openTransferFor("A", AGENT_A, WORKLOAD, "Case A note");
    assert.strictEqual(nodes.confirm.disabled, true, "A reopens busy while its request is pending");
    await app.confirmTransfer();
    assert.strictEqual(booted.requests.length, 1, "no duplicate submission for the same conversation");

    request.resolve(successFor("A", "Agent A"));
    await operation;
    await flush();

    assert.strictEqual(nodes.modal.style.display, "flex", "the late result leaves the reopened dialog open");
    assert.strictEqual(app._currentTransferId, "A", "A is still the active transfer");
    assert.strictEqual(nodes.confirm.disabled, false, "A becomes submittable once the request settles");
    assert.strictEqual(app.state.queue.filter((row) => row.id === "A").length, 1, "A's queue row is reconciled once");
});

check("A's event keeps its original reason and time and renders once in A only", async () => {
    const booted = boot();
    const { app, nodes } = booted;
    const request = deferred();
    booted.pendingRequests.push(request);

    booted.openTransferFor("A", AGENT_A, WORKLOAD, "Case A note");
    const operation = app.confirmTransfer();
    await flush();

    app.closeTransferModal();
    booted.openTransferFor("B", AGENT_B, ESCALATION, "Case B note");
    await app.openConversation("B");

    request.resolve(successFor("A", "Agent A"));
    await operation;
    await flush();

    await app.openConversation("A");
    app.appendConversationEvents([]);
    const events = nodes.thread.querySelectorAll("[data-transfer-event]");
    assert.strictEqual(events.length, 1, "A's transcript shows exactly one transfer event");
    const text = events[0].textContent;
    assert(text.includes("Workload balancing"), "the submitted reason is preserved");
    assert(!text.includes("Customer escalation"), "B's later reason never reaches A's event");
    assert(text.includes(new Date(EVENT_TIME).toLocaleTimeString()), "the event keeps its timestamp");

    await app.openConversation("A");
    app.appendConversationEvents([]);
    assert.strictEqual(nodes.thread.querySelectorAll("[data-transfer-event]").length, 1,
        "reopening A does not duplicate the event");
});

check("the transfer toast copy exists in every supported catalog", () => {
    const root = path.resolve(SUITE, "../../..");
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    locales.forEach((id) => {
        const catalog = fs.readFileSync(path.join(root, "botlib/locales", id, "ui-attendant.ftl"), "utf8");
        assert(/^handoff-transferred-context = .+/m.test(catalog),
            "handoff-transferred-context is missing from " + id + "/ui-attendant.ftl");
    });
});

(async () => {
    let passed = 0;
    let failed = 0;
    for (const item of checks) {
        try {
            await item.run();
            passed += 1;
            console.log("ok - " + item.name);
        } catch (error) {
            failed += 1;
            console.log("not ok - " + item.name);
            console.log("  " + (error && error.stack ? error.stack.split("\n").join("\n  ") : error));
        }
    }
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
