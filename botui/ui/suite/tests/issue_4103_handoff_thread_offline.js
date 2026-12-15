#!/usr/bin/env node
"use strict";

/*
 * #4103 — a delayed thread response must never paint customer A's messages,
 * timeline, empty/error state or scroll position under customer B's name.
 * The regression drives the real queue/ownership modules against a stub api.
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

function boot() {
    const document = createDocument();
    function mount(id, tag = "div") {
        const element = document.createElement(tag);
        element.id = id;
        document.body.appendChild(element);
        return element;
    }
    const panel = mount("handoffConversation");
    const title = mount("conversation-title", "h2");
    const owner = mount("handoff-context-owner");
    const availability = mount("handoff-context-availability");
    const age = mount("handoff-context-age");
    const control = mount("handoff-context-control");
    const thread = mount("conversation-thread");
    const input = mount("conversation-reply", "textarea");
    const reply = mount("conversation-reply-form", "form");
    const resolve = mount("conversation-resolve", "section");
    const status = mount("conversation-status");

    const sandbox = { document, setImmediate };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    for (const module of ["01_core", "02_queue_agents", "06_ownership_transfer"]) {
        const filename = path.join(__dirname, "../handoff/modules", module + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    }
    const app = sandbox.HandoffApp;
    app.esc = (value) => String(value ?? "");
    app.fmtTime = (value) => String(value ?? "");
    app.showFeedback = function (message) { this.lastFeedback = message; };
    app.state.queue = [
        { id: "a", user_name: "Ana", channel: "chat", agent_name: "Agent A", owned_by_me: true },
        { id: "b", user_name: "Ben", channel: "mail", agent_name: "Agent B", owned_by_me: false }
    ];
    app.state.agents = [];
    const pending = [];
    app.api = (url, options) => new Promise((accept, fail) => {
        pending.push({ url, method: (options && options.method) || "GET", body: options && options.body, accept, fail });
    });
    return { app, panel, title, owner, availability, age, control, thread, input, reply, resolve, status, pending };
}

function response(label, role = 0) {
    return {
        messages: [{ role, content: label + " message" }],
        events: [{ id: label, kind: "transferred", payload: { agent_name: label + " owner" } }]
    };
}

function assertBenThread(ui) {
    assert.equal(ui.app.state.current.id, "b");
    assert.equal(ui.title.textContent, "Ben · mail");
    assert.equal(ui.owner.textContent, "Agent B");
    assert.equal(ui.reply.hidden, true);
    assert.match(ui.thread.innerHTML, /Ben message/);
    assert.doesNotMatch(ui.thread.innerHTML, /Ana message/);
    assert.equal(ui.thread.querySelector(".handoff-message-author").textContent, "Customer");
    assert.equal(ui.thread.querySelector("[data-transfer-event]").getAttribute("data-transfer-event"), "Ben");
}

async function crossThread(completeOld) {
    const ui = boot();
    const { app, thread, pending } = ui;
    const old = app.openConversation("a");
    const latest = app.openConversation("b");
    assert.equal(ui.title.textContent, "Ben · mail");
    assert.equal(ui.owner.textContent, "Agent B");
    pending[1].accept(response("Ben"));
    await latest;
    assertBenThread(ui);
    thread.scrollTop = 12;
    const before = thread.innerHTML;
    const events = app.state.currentEvents;
    assert.equal(events[0].id, "Ben");

    completeOld(pending[0]);
    const settled = await old;
    assert.equal(settled === undefined || settled === false, true);
    assertBenThread(ui);
    assert.equal(thread.innerHTML, before);
    assert.equal(thread.scrollTop, 12);
    assert.equal(app.state.currentEvents, events);
    assert.equal(pending.length, 2);
}

async function reopenAndClose() {
    const ui = boot();
    const { app, panel, thread, pending } = ui;
    const oldest = app.openConversation("a");
    const other = app.openConversation("b");
    const newest = app.openConversation("a");
    pending[2].accept(response("New Ana"));
    await newest;
    assert.equal(app.state.current.id, "a");
    assert.match(thread.innerHTML, /New Ana message/);
    pending[1].accept(response("Ben"));
    pending[0].accept(response("Old Ana"));
    await Promise.all([oldest, other]);
    assert.equal(app.state.current.id, "a");
    assert.match(thread.innerHTML, /New Ana message/);
    assert.doesNotMatch(thread.innerHTML, /Old Ana|Ben message/);
    assert.equal(thread.querySelectorAll(".handoff-message").length, 2);

    const closing = app.openConversation("b");
    app.closeConversation();
    pending[3].accept(response("Ben"));
    await closing;
    await app.openConversation("missing");
    assert.equal(app.state.current, null);
    assert.equal(panel.classList.contains("hidden"), true);
    assert.equal(thread.innerHTML, "");
    assert.equal(app.state.currentEvents.length, 0);
    assert.equal(app.state.current, null);
}

async function replyRefresh() {
    const ui = boot();
    const { app, input, thread, status, pending } = ui;
    const opening = app.openConversation("a");
    input.value = "Ana reply";
    const reply = app.sendReply();
    assert.equal(pending[1].method, "POST");
    assert.equal(pending[1].url, "/api/handoff/queue/a/messages");
    pending[1].accept(null);
    await new Promise((done) => setImmediate(done));
    assert.equal(pending[2].url, pending[0].url);

    const latest = app.openConversation("b");
    pending[3].accept(response("Ben"));
    await latest;
    assert.equal(status.textContent, "");
    app.lastFeedback = null;
    pending[2].accept(response("New Ana", 2));
    await reply;
    pending[0].accept(response("Old Ana"));
    await opening;

    assert.equal(app.lastFeedback, null);
    assert.equal(app.state.current.id, "b");
    assert.equal(status.textContent, "");
    assert.match(thread.innerHTML, /Ben message/);
    assert.doesNotMatch(thread.innerHTML, /Ana/);
    assert.equal(thread.querySelector(".handoff-message-author").textContent, "Customer");
    assert.equal(app.state.currentEvents[0].id, "Ben");
    assert.equal(input.value, "");
    assert.equal(pending.length, 4);
}

async function staleResolve() {
    const ui = boot();
    const { app, resolve, pending } = ui;
    app.openConversation("a");
    const latest = app.openConversation("b");
    pending[1].accept(response("Ben"));
    await latest;
    resolve.dataset.queueId = "a";
    const count = pending.length;
    await app.resolveCurrent();
    assert.equal(pending.length, count);
    assert.equal(app.state.current.id, "b");
}

async function main() {
    await crossThread((request) => request.accept(response("Ana")));
    await crossThread((request) => request.fail(new Error("Ana request failed")));
    await crossThread((request) => request.accept({ available: false }));
    await crossThread((request) => request.accept({ messages: [] }));
    await reopenAndClose();
    await replyRefresh();
    await staleResolve();
    console.log("issue_4103_handoff_thread_offline: ok");
}

main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
