#!/usr/bin/env node
"use strict";

/*
 * #4044 — two different messages, Enter twice: the second was cleared from the
 * composer before MM.send noticed a request was in flight, and the first
 * acknowledgment then wiped its saved draft too.
 *
 * Runs the shipped Meet modules 70_state/72_messages/74_init in the shared
 * tiny-DOM VM with a deferred transport double and asserts:
 *   1. an in-flight send never consumes the next draft (Enter and Send);
 *   2. only the accepted revision is cleared on acknowledgment, and a newer
 *      draft or newer attachment survives that acknowledgment;
 *   3. repeated Enter/IME/Shift+Enter never duplicate a request;
 *   4. a rejection restores the text and a retry reuses the same client id;
 *   5. a delayed message reload never overwrites the editor;
 *   6. the thread composer keeps its own unsent reply.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4044_meet_send_offline.js
 */

const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const MODULES = path.resolve(__dirname, "../meet/modules");
const DRAFT_ROOT = "meet:draft:R1:root";
const DRAFT_THREAD = "meet:draft:R1:thread-1";

const document = createDocument();
document.body.innerHTML =
    '<div id="meet-messaging"></div>' +
    '<p class="mm-status" id="mm-status" role="status" aria-live="polite"></p>' +
    '<form class="mm-composer" id="mm-composer"><textarea id="mm-input"></textarea></form>' +
    '<form class="mm-thread-composer" id="mm-thread-composer">' +
    '<textarea id="mm-thread-input"></textarea></form>' +
    '<ol class="mm-messages" id="mm-messages"></ol>';

const storage = new Map();
const window = {
    localStorage: {
        getItem: (key) => (storage.has(key) ? storage.get(key) : null),
        setItem: (key, value) => storage.set(key, String(value)),
        removeItem: (key) => storage.delete(key)
    },
    gbT: (key, fallback) => (fallback === undefined ? key : fallback),
    crypto: { randomUUID: (() => { let n = 0; return () => `id-${++n}`; })() }
};
const context = vm.createContext({ window, document, Promise });

function load(file) {
    vm.runInContext(
        fs.readFileSync(path.join(MODULES, file), "utf8"),
        context,
        { filename: file }
    );
}

for (const module of ["70_state.js", "72_messages.js", "72a_send.js"]) load(module);
const MM = window.GBMeetMessaging;
MM.state.roomId = "R1";

const posts = [];
const reloads = [];
MM.api = function (route, options) {
    if (options && options.method === "POST") {
        return new Promise((resolve, reject) => {
            posts.push({ route, payload: JSON.parse(options.body), resolve, reject });
        });
    }
    return new Promise((resolve) => reloads.push({ route, resolve }));
};
MM.mount = function () {};
MM.loadIdentity = () => Promise.resolve();
MM.loadRooms = () => Promise.resolve();
MM.loadMentionCount = function () {};
MM.refreshThread = () => Promise.resolve();
MM.runSearch = function () {};

load("74_init.js");

const byId = (id) => document.getElementById(id);
const input = byId("mm-input");
const threadInput = byId("mm-thread-input");
const mainForm = byId("mm-composer");
const threadForm = byId("mm-thread-composer");
const status = () => byId("mm-status").textContent;
const draft = (key) => storage.get(key);

async function settle() {
    for (let i = 0; i < 12; i += 1) await Promise.resolve();
}

function type(field, text) {
    field.value = text;
    field.dispatchEvent({ type: "input" });
}

function enter(field, attrs) {
    const event = Object.assign(
        {
            type: "keydown",
            key: "Enter",
            preventDefault() { this.defaultPrevented = true; }
        },
        attrs || {}
    );
    field.dispatchEvent(event);
    return event;
}

function submit(form) {
    form.dispatchEvent({ type: "submit", preventDefault() {} });
}

async function acknowledge(index) {
    posts[index].resolve({ id: "m" + index });
    await settle();
    const reload = reloads[reloads.length - 1];
    assert.ok(reload, "acknowledgment triggers a message refresh");
    reload.resolve([]);
    await settle();
}

(async function run() {
    await settle();

    // 1. First accepted, second stays in the editor while First is in flight.
    type(input, "First");
    enter(input);
    assert.equal(posts.length, 1, "Enter submits the first message");
    assert.equal(posts[0].payload.content, "First");
    assert.equal(input.value, "", "the accepted snapshot clears");

    type(input, "Second");
    enter(input);
    assert.equal(posts.length, 1, "the second Enter must not start a request");
    assert.equal(input.value, "Second", "the unaccepted message stays in the editor");
    assert.match(status(), /Still sending/, "waiting feedback is announced");
    assert.equal(draft(DRAFT_ROOT), "Second", "the newer draft is still saved");

    posts[0].resolve({ id: "m0" });
    await settle();
    assert.equal(input.value, "Second", "First's acknowledgment keeps Second visible");
    assert.equal(draft(DRAFT_ROOT), "Second", "First's acknowledgment keeps Second saved");
    reloads[0].resolve([]);
    await settle();

    enter(input);
    assert.equal(posts.length, 2, "Second submits once First is acknowledged");
    assert.equal(posts[1].payload.content, "Second");
    assert.equal(input.value, "", "Second clears only after being accepted");
    await acknowledge(1);
    assert.equal(draft(DRAFT_ROOT), undefined, "the sent revision clears its draft");

    // 2. Repeated Enter on the same text never duplicates a request.
    type(input, "Third");
    enter(input);
    enter(input);
    enter(input, { repeat: true });
    assert.equal(posts.length, 3, "repeated Enter while pending submits once");
    assert.equal(posts[2].payload.content, "Third");
    await acknowledge(2);
    assert.equal(draft(DRAFT_ROOT), undefined);

    // 3. The Send button shares the same submission path.
    type(input, "Fourth");
    submit(mainForm);
    assert.equal(posts.length, 4, "Send submits like Enter");
    assert.equal(posts[3].payload.content, "Fourth");
    assert.equal(input.value, "");
    await acknowledge(3);

    // 4. A newer attachment survives the acknowledgment of the earlier send.
    MM.state.pendingAttachments = ["bucket/first.txt"];
    type(input, "With file");
    enter(input);
    assert.equal(posts.length, 5);
    assert.deepEqual(posts[4].payload.attachments, ["bucket/first.txt"]);
    MM.state.pendingAttachments.push("bucket/second.txt");
    await acknowledge(4);
    assert.deepEqual(
        MM.state.pendingAttachments,
        ["bucket/second.txt"],
        "only the sent attachment is consumed"
    );
    MM.state.pendingAttachments = [];

    // 5. Shift+Enter and IME composition do not submit.
    type(input, "Drafting");
    assert.equal(enter(input, { shiftKey: true }).defaultPrevented, undefined);
    assert.equal(enter(input, { isComposing: true }).defaultPrevented, undefined);
    assert.equal(posts.length, 5, "Shift+Enter and IME keep the text");

    // 6. Rejection restores the text; the retry reuses the client id.
    type(input, "Retry me");
    submit(mainForm);
    assert.equal(posts.length, 6);
    const failed = posts[5].payload;
    posts[5].reject(new Error("connection lost"));
    await settle();
    assert.equal(input.value, "Retry me", "a rejected message returns to the editor");
    assert.equal(draft(DRAFT_ROOT), "Retry me", "a rejected message stays recoverable");
    assert.match(status(), /Something went wrong/, "the failure is announced");
    enter(input);
    assert.equal(posts.length, 7, "pressing Enter retries the failed message");
    assert.deepEqual(posts[6].payload, failed, "retry keeps the exact client id");
    await acknowledge(6);
    assert.equal(input.value, "");
    assert.equal(draft(DRAFT_ROOT), undefined);

    // 7. A delayed message refresh never restores the editor.
    type(input, "Fresh");
    enter(input);
    assert.equal(posts.length, 8);
    posts[7].resolve({ id: "m7" });
    await settle();
    type(input, "Later draft");
    reloads[reloads.length - 1].resolve([]);
    await settle();
    assert.equal(input.value, "Later draft", "a late refresh leaves typing alone");
    assert.equal(draft(DRAFT_ROOT), "Later draft");

    // 8. A rejection keeps newer text typed since submission.
    type(input, "Older");
    enter(input);
    const olderId = posts[posts.length - 1].payload.client_message_id;
    type(input, "Newer");
    posts[posts.length - 1].reject(new Error("timeout"));
    await settle();
    assert.equal(input.value, "Newer", "newer text is not overwritten by a failure");
    assert.equal(draft(DRAFT_ROOT), "Newer");
    enter(input);
    const newer = posts[posts.length - 1].payload;
    assert.equal(newer.content, "Newer");
    assert.notEqual(newer.client_message_id, olderId, "a different draft is a new message");
    await acknowledge(posts.length - 1);

    // 9. The thread composer keeps its own unsent reply.
    type(input, "Room draft");
    MM.state.threadRoot = "thread-1";
    type(threadInput, "Reply one");
    submit(threadForm);
    const reply = posts[posts.length - 1];
    assert.equal(reply.payload.thread_root_id, "thread-1");
    assert.equal(reply.payload.content, "Reply one");
    assert.equal(threadInput.value, "");
    type(threadInput, "Reply two");
    enter(threadInput);
    assert.equal(posts[posts.length - 1], reply, "a pending reply does not submit");
    assert.equal(threadInput.value, "Reply two");
    assert.equal(draft(DRAFT_THREAD), "Reply two");
    reply.resolve({ id: "m-thread" });
    await settle();
    reloads[reloads.length - 1].resolve([]);
    await settle();
    assert.equal(threadInput.value, "Reply two", "the acknowledged reply keeps Reply two");
    assert.equal(draft(DRAFT_THREAD), "Reply two");
    assert.equal(input.value, "Room draft", "the room composer is untouched");

    console.log("PASS Meet message send keeps the unaccepted draft and retries once");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
