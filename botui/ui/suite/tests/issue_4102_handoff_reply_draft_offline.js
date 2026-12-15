#!/usr/bin/env node
"use strict";

/*
 * #4102 — switching customers must not carry an unsent public reply into the
 * next conversation. The shipped Handoff queue/composer/draft modules run
 * against the shared tiny DOM with an in-memory request recorder; no server,
 * browser or network. The ownership layer that hides the composer (#4084/#4085)
 * is stubbed to its contract — the draft module only reads `form.hidden`.
 *
 * Root cause: the reply textarea is one shared control while the request reads
 * `state.current` at submit time, so A's text could be posted to B.
 *
 * Run: node botui/ui/suite/tests/issue_4102_handoff_reply_draft_offline.js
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
    const age = mount("handoff-context-age", "strong");
    const owner = mount("handoff-context-owner", "strong");
    const availability = mount("handoff-context-availability", "strong");
    const control = mount("handoff-context-control", "span");
    const thread = mount("conversation-thread");
    const input = mount("conversation-reply", "textarea");
    const reply = mount("conversation-reply-form", "form");
    const resolve = mount("conversation-resolve", "section");
    const status = mount("conversation-status");

    const sandbox = { document };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    const load = (module) => {
        const filename = path.join(__dirname, "../handoff/modules", module + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    };
    for (const module of ["01_core", "02_queue_agents"]) load(module);
    const app = sandbox.HandoffApp;
    // Contract of the ownership module (#4084/#4085): the shared composer is
    // hidden while the selected row belongs to another agent.
    app.renderConversationContext = function (item) {
        if (reply) reply.hidden = !item || item.owned_by_me === false;
    };
    load("06a_reply_drafts");
    app.esc = (value) => String(value ?? "");
    app.fmtTime = String;
    app.showFeedback = () => {};
    app.state.queue = [
        { id: "a", user_name: "Ana", channel: "chat", agent_name: "Agent A", owned_by_me: true },
        { id: "b", user_name: "Ana", channel: "mail", agent_name: "Agent B", owned_by_me: true }
    ];
    const requests = [];
    app.api = (url, options) => new Promise((resolve, reject) => {
        requests.push({ url, method: options?.method || "GET", body: options?.body, resolve, reject });
    });
    return { app, panel, title, thread, input, reply, resolve, status, requests, sandbox };
}

function response(label) {
    return { messages: [{ role: 0, content: label + " message" }], events: [] };
}

const flush = () => new Promise((done) => setImmediate(done));
const posts = (requests, id) => requests.filter(
    (entry) => entry.method === "POST" && entry.url === "/api/handoff/queue/" + id + "/messages");

async function draftsFollowTheirConversation() {
    const { app, panel, input, requests } = boot();
    const openingA = app.openConversation("a");
    assert.equal(panel.classList.contains("hidden"), false);
    input.value = "Ana draft";
    const openingB = app.openConversation("b");
    assert.equal(input.value, "");
    assert.equal(input.dataset.handoffConversation, "b");
    input.value = "Ben draft";
    const backToA = app.openConversation("a");
    assert.equal(input.value, "Ana draft");
    assert.equal(input.dataset.handoffConversation, "a");
    const backToB = app.openConversation("b");
    assert.equal(input.value, "Ben draft");
    for (const entry of requests) entry.resolve(response("Done"));
    await Promise.all([openingA, openingB, backToA, backToB]);
}

async function payloadUsesVisibleConversation() {
    const { app, input, status, requests } = boot();
    const openingA = app.openConversation("a");
    input.value = "Ana first";
    const sendA = app.sendReply();
    const [first] = posts(requests, "a");
    assert.equal(first.url, "/api/handoff/queue/a/messages");
    assert.deepEqual(JSON.parse(first.body), { text: "Ana first" });

    const openingB = app.openConversation("b");
    assert.equal(input.value, "");
    input.value = "Ben draft";
    first.resolve(null);
    await flush();
    // A's acknowledgement arrived while B was visible: B's newer draft stays.
    assert.equal(input.value, "Ben draft");
    assert.equal(status.textContent, "");

    const backToA = app.openConversation("a");
    assert.equal(input.value, "");
    input.value = "Ana older";
    const secondSend = app.sendReply();
    const [, second] = posts(requests, "a");
    const backToB = app.openConversation("b");
    assert.equal(input.value, "Ben draft");
    const aAgain = app.openConversation("a");
    assert.equal(input.value, "Ana older");
    input.value = "Ana newer";
    second.resolve(null);
    await flush();
    // Late confirmation only clears the revision it posted.
    assert.equal(input.value, "Ana newer");
    assert.equal(status.textContent, "Reply stored in the conversation");

    const bAgain = app.openConversation("b");
    assert.equal(input.value, "Ben draft");
    const sendB = app.sendReply();
    const [ben] = posts(requests, "b");
    app.sendReply();
    assert.equal(posts(requests, "a").length, 2);
    assert.equal(posts(requests, "b").length, 1);
    ben.resolve(null);
    await flush();
    assert.equal(input.value, "");
    assert.equal(status.textContent, "Reply stored in the conversation");

    for (const entry of requests) entry.resolve(response("Done"));
    await Promise.all([openingA, openingB, sendA, backToA, secondSend, backToB, aAgain, bAgain, sendB]);
}

async function hiddenComposerKeepsDraftPrivate() {
    const { app, input, reply, requests } = boot();
    app.state.queue[1].owned_by_me = false;
    const openingA = app.openConversation("a");
    assert.equal(reply.hidden, false);
    input.value = "Ana only";
    const openingB = app.openConversation("b");
    // The ownership layer renders after the row selection; mirror that hook.
    app.renderConversationContext(app.state.current);
    // B belongs to another agent: its form is hidden and A's text never shows.
    assert.equal(reply.hidden, true);
    assert.equal(input.value, "");
    const backToA = app.openConversation("a");
    app.renderConversationContext(app.state.current);
    assert.equal(reply.hidden, false);
    assert.equal(input.value, "Ana only");
    app.state.queue[1].owned_by_me = true;
    const ownedB = app.openConversation("b");
    app.renderConversationContext(app.state.current);
    assert.equal(reply.hidden, false);
    assert.equal(input.value, "");
    const finalA = app.openConversation("a");
    app.renderConversationContext(app.state.current);
    assert.equal(input.value, "Ana only");
    for (const entry of requests) entry.resolve(response("Done"));
    await Promise.all([openingA, openingB, backToA, ownedB, finalA]);
}

async function closeReopenKeepsDraft() {
    const { app, panel, input, requests } = boot();
    const opening = app.openConversation("a");
    input.value = "keep me";
    app.closeConversation();
    assert.equal(panel.classList.contains("hidden"), true);
    assert.equal(input.value, "");
    const reopened = app.openConversation("a");
    assert.equal(input.value, "keep me");
    for (const entry of requests) entry.resolve(response("Done"));
    await Promise.all([opening, reopened]);
}

async function sessionEndClearsDrafts() {
    const { app, input, requests, sandbox } = boot();
    const openingA = app.openConversation("a");
    input.value = "Ana secret";
    sandbox.__GB_SESSION__ = { user_id: "another-agent", session_id: "s2", bot_id: "bot" };
    const openingB = app.openConversation("b");
    assert.equal(input.value, "");
    const backToA = app.openConversation("a");
    assert.equal(input.value, "");
    for (const entry of requests) entry.resolve(response("Done"));
    await Promise.all([openingA, openingB, backToA]);
}

async function main() {
    await draftsFollowTheirConversation();
    await payloadUsesVisibleConversation();
    await hiddenComposerKeepsDraftPrivate();
    await closeReopenKeepsDraft();
    await sessionEndClearsDrafts();
    console.log("issue_4102 handoff reply drafts: ok");
}

main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
