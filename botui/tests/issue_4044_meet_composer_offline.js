"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("./lib/mini_dom");
const document = createDocument();
document.body.innerHTML = '<div id="meet-messaging-root"></div>';
const storage = new Map();
const sends = [];
const reloads = [];
const window = {
    localStorage: {
        getItem: (key) => storage.get(key) || null,
        setItem: (key, value) => storage.set(key, value),
        removeItem: (key) => storage.delete(key)
    }
};
const context = vm.createContext({ window, document, fetch: async () => ({ ok: true }) });
const load = (file) => vm.runInContext(
    fs.readFileSync(path.join(__dirname, "../ui/suite/meet/modules", file), "utf8"), context, { filename: file }
);
for (const module of ["70_state.js", "71_rooms.js", "72_messages.js", "72a_composer.js", "73_threads.js"]) load(module);
const MM = window.GBMeetMessaging;
MM.api = function (route, options) {
    return new Promise((resolve, reject) => {
        if (options && options.method === "POST") {
            sends.push({ route, payload: JSON.parse(options.body), resolve, reject });
        } else {
            reloads.push({ route, resolve, reject });
        }
    });
};
MM.loadIdentity = async function () {};
MM.loadRooms = async function () {};
MM.loadMentionCount = function () {};
MM.readBase64 = async function () { return "dGVzdA=="; };
MM.state.roomId = "R1";
load("74_init.js");

const byId = (id) => document.getElementById(id);
const input = byId("mm-input");
const thread = byId("mm-thread-input");
const mainForm = byId("mm-composer");
const replyForm = byId("mm-thread-composer");
const activeDrafts = () => Array.from(storage.values()).map((value) => JSON.parse(value));
const draft = (text) => activeDrafts().find((record) => record.text === text);
const turn = async function () {
    for (let i = 0; i < 20; i++) await Promise.resolve();
};
function type(field, text) {
    field.value = text;
    field.dispatchEvent({ type: "input" });
}
function enter(field, attrs) {
    const event = Object.assign({
        type: "keydown", key: "Enter",
        preventDefault() { this.defaultPrevented = true; }
    }, attrs || {});
    field.dispatchEvent(event);
    return event;
}
function submit(form) {
    form.dispatchEvent({ type: "submit", preventDefault() {} });
}

(async function run() {
    type(input, "First");
    enter(input, { isComposing: true });
    assert.equal(sends.length, 0, "IME Enter does not send");
    enter(input);
    enter(input);
    assert.equal(sends.length, 1, "repeated Enter while pending submits only once");
    assert.equal(input.value, "First", "the original draft remains until acknowledgment");

    type(input, "Second");
    submit(mainForm);
    assert.equal(sends.length, 1, "button respects the same in-flight guard");
    assert.equal(input.value, "Second");
    assert.equal(draft("Second").retry.payload.content, "First");
    assert.match(byId("mm-send-status").textContent, /Still sending/);
    await MM.uploadFiles([{ name: "details.txt" }]);
    sends[0].resolve({ id: "m1" });
    await turn();
    assert.equal(input.value, "Second");
    assert.equal(draft("Second").retry, null);
    assert.equal(draft("Second").attachments.length, 1, "first acknowledgment keeps newer attachments");

    assert.equal(enter(input, { shiftKey: true }).defaultPrevented, undefined);
    type(input, "Second\nwith detail");
    submit(mainForm);
    assert.equal(sends[1].payload.content, "Second\nwith detail");
    assert.notEqual(sends[0].payload.client_message_id, sends[1].payload.client_message_id);
    assert.equal(sends[1].payload.attachments.length, 1);
    sends[1].reject(new Error("connection lost"));
    await turn();
    assert.equal(input.value, "Second\nwith detail");
    assert.equal(byId("mm-retry-send").hidden, false);

    type(input, "Third");
    byId("mm-retry-send").click();
    assert.deepEqual(sends[2].payload, sends[1].payload, "retry reuses the exact server idempotency key");
    sends[2].resolve({ id: "m2" });
    await turn();
    assert.equal(input.value, "Third");
    assert.equal(draft("Third").attachments.length, 0, "only the sent attachment is consumed");
    reloads[1].resolve([]);
    reloads[0].resolve([]);
    await turn();
    assert.equal(input.value, "Third", "delayed message reads never restore the editor");

    MM.openThread("thread-1");
    type(thread, "Reply one");
    submit(replyForm);
    type(thread, "Reply two");
    enter(thread);
    assert.equal(sends.length, 4);
    assert.equal(sends[3].payload.thread_root_id, "thread-1");
    assert.equal(sends[3].payload.attachments.length, 0, "room attachments do not leak into threads");
    assert.match(byId("mm-thread-send-status").textContent, /Still sending/);
    sends[3].resolve({ id: "m3" });
    await turn();
    reloads.filter((request) => request.route.includes("thread_root_id")).reverse()
        .forEach((request) => request.resolve([]));
    await turn();
    assert.equal(thread.value, "Reply two");
    assert.equal(draft("Reply two").retry, null);
    assert.equal(input.value, "Third");

    MM.closeThread();
    MM.openThread("thread-1");
    assert.equal(thread.value, "Reply two", "reopening a thread restores exactly its own draft");
    console.log("PASS Meet composer acknowledgment, retry, attachments and thread isolation");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
