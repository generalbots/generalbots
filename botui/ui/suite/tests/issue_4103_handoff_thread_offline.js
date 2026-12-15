#!/usr/bin/env node
"use strict";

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
    const thread = mount("conversation-thread");
    const input = mount("conversation-reply", "textarea");
    const reply = mount("conversation-reply-form", "form");
    const resolve = mount("conversation-resolve", "section");
    const status = mount("conversation-status");

    const sandbox = { document };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    for (const module of ["01_core", "02_queue_agents", "06_ownership_transfer", "06a_reply_drafts"]) {
        const filename = path.join(__dirname, "../handoff/modules", module + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    }
    const app = sandbox.HandoffApp;
    app.esc = (value) => String(value ?? "");
    app.fmtTime = String;
    app.state.queue = [
        { id: "a", user_name: "Ana", channel: "chat", agent_name: "Agent A", owned_by_me: true },
        { id: "b", user_name: "Ben", channel: "mail", agent_name: "Agent B", owned_by_me: false }
    ];
    const pending = [];
    app.api = (url, options) => new Promise((resolve, reject) => {
        pending.push({ url, method: options?.method || "GET", body: options?.body, resolve, reject });
    });
    return { app, panel, title, owner, thread, input, reply, resolve, status, pending, sandbox };
}

function response(label, role = 0) {
    return {
        messages: [{ role, content: label + " message" }],
        events: [{ id: label, kind: "transferred", payload: { agent_name: label + " owner" } }]
    };
}

async function crossThread(completeOld) {
    const { app, title, owner, thread, reply, resolve, pending } = boot();
    const old = app.openConversation("a");
    const latest = app.openConversation("b");
    assert.equal(title.textContent, "Ben · mail");
    assert.equal(owner.textContent, "Agent B");
    assert.equal(reply.hidden, true);
    assert.equal(resolve.hidden, true);
    pending[1].resolve(response("Ben"));
    await latest;
    assert.match(thread.innerHTML, /Customer/);
    assert.match(thread.innerHTML, /Ben message/);
    assert.equal(thread.querySelector("[data-transfer-event]").getAttribute("data-transfer-event"), "Ben");
    thread.scrollTop = 12;
    const before = thread.innerHTML;
    const events = app.state.currentEvents;
    completeOld(pending[0]);
    assert.equal(await old, false);
    assert.equal(app.state.current.id, "b");
    assert.equal(owner.textContent, "Agent B");
    assert.equal(thread.innerHTML, before);
    assert.equal(app.state.currentEvents, events);
    assert.equal(thread.scrollTop, 12);
}

async function reopenAndClose() {
    const { app, panel, thread, pending } = boot();
    const oldest = app.openConversation("a");
    const other = app.openConversation("b");
    const newest = app.openConversation("a");
    pending[2].resolve(response("New Ana"));
    await newest;
    pending[1].resolve(response("Ben"));
    pending[0].resolve(response("Old Ana"));
    await Promise.all([oldest, other]);
    assert.match(thread.innerHTML, /New Ana/);
    assert.doesNotMatch(thread.innerHTML, /Old Ana|Ben message/);

    const closing = app.openConversation("b");
    app.closeConversation();
    pending[3].resolve(response("Ben"));
    assert.equal(await closing, false);
    assert.equal(panel.classList.contains("hidden"), true);
    assert.equal(thread.innerHTML, "");
    assert.equal(app.state.currentEvents.length, 0);
}

async function replyRefresh() {
    const { app, input, thread, status, pending } = boot();
    const opening = app.openConversation("a");
    input.value = "Ana reply";
    const reply = app.sendReply();
    assert.equal(pending[1].method, "POST");
    pending[1].resolve(null);
    await new Promise((resolve) => setImmediate(resolve));
    assert.equal(pending[2].url, pending[0].url);
    pending[2].resolve(response("New Ana", 2));
    await reply;
    pending[0].resolve(response("Old Ana"));
    assert.equal(await opening, false);
    assert.match(thread.innerHTML, /New Ana/);
    assert.equal(thread.querySelector(".handoff-message-author").textContent, "Agent");
    assert.equal(app.state.currentEvents[0].id, "New Ana");

    input.value = "Another reply";
    const lateReply = app.sendReply();
    const latest = app.openConversation("b");
    input.value = "Ben draft";
    pending[4].resolve(response("Ben"));
    await latest;
    pending[3].resolve(null);
    await lateReply;
    assert.equal(pending.length, 5);
    assert.equal(input.value, "Ben draft");
    assert.equal(status.textContent, "");
    assert.match(thread.innerHTML, /Ben message/);
}

async function independentReplyDrafts() {
    const { app, input, pending, sandbox } = boot();
    app.state.queue[1].owned_by_me = true;
    app.state.queue[1].user_name = app.state.queue[0].user_name;
    const first = app.openConversation("a");
    input.value = "First customer only";
    const send = app.sendReply();
    assert.match(pending[1].url, /queue\/a\/messages/);
    assert.deepEqual(JSON.parse(pending[1].body), { text: "First customer only" });
    const second = app.openConversation("b");
    assert.equal(input.value, "");
    input.value = "Second customer only";
    const reopened = app.openConversation("a");
    assert.equal(input.value, "First customer only");
    input.value = "A newer draft";
    pending[1].resolve(null);
    await new Promise(resolve => setImmediate(resolve));
    pending[4].resolve(response("Ana"));
    await send;
    assert.equal(input.value, "A newer draft");
    const secondAgain = app.openConversation("b");
    assert.equal(input.value, "Second customer only");
    sandbox.__GB_SESSION__ = { user_id: "different-user" };
    const newSession = app.openConversation("b");
    assert.equal(input.value, "");
    for (const index of [0, 2, 3, 5, 6]) pending[index].resolve(response("Done"));
    await Promise.all([first, second, reopened, secondAgain, newSession]);
}

async function main() {
    await crossThread((request) => request.resolve(response("Ana")));
    await crossThread((request) => request.reject(new Error("Ana request failed")));
    await crossThread((request) => request.resolve({ available: false }));
    await crossThread((request) => request.resolve({ messages: [] }));
    await reopenAndClose();
    await replyRefresh();
    await independentReplyDrafts();
}

main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
