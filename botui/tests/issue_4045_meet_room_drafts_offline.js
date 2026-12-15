"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("./lib/mini_dom");

const disk = new Map();
const sources = ["70_state.js", "71_rooms.js", "72_messages.js", "72a_composer.js", "73_threads.js"];

function boot() {
    const document = createDocument();
    document.body.innerHTML = '<div id="meet-messaging-root"></div>';
    const sends = [];
    const reads = [];
    const window = { localStorage: {
        getItem: (key) => disk.get(key) || null,
        setItem: (key, value) => disk.set(key, value),
        removeItem: (key) => disk.delete(key)
    } };
    const context = vm.createContext({
        window, document, fetch: async () => ({ ok: true })
    });
    const load = (file) => vm.runInContext(
        fs.readFileSync(path.join(__dirname, "../ui/suite/meet/modules", file), "utf8"), context, { filename: file }
    );
    sources.forEach(load);
    const app = window.GBMeetMessaging;
    app.loadIdentity = async function () {};
    app.loadRooms = async function () {};
    app.loadMentionCount = function () {};
    app.readBase64 = async function () { return "eA=="; };
    app.api = function (route, options) {
        if (route.endsWith("/messages") && options && options.method === "POST") {
            return new Promise((resolve, reject) => sends.push({ route, payload: JSON.parse(options.body), resolve, reject }));
        }
        if (route.includes("/messages")) reads.push(route);
        return Promise.resolve([]);
    };
    load("74_init.js");
    return { app, sends, reads, get: (id) => document.getElementById(id) };
}

function type(instance, text, thread) {
    const input = instance.get(thread ? "mm-thread-input" : "mm-input");
    input.value = text;
    input.dispatchEvent({ type: "input" });
}
function submit(instance, thread) {
    const form = instance.get(thread ? "mm-thread-composer" : "mm-composer");
    form.dispatchEvent({ type: "submit", preventDefault() {} });
}
function draft(room, thread) {
    return JSON.parse(disk.get("meet:composer:" + JSON.stringify([room, thread || null, null])) || "null");
}
async function settle() {
    for (let i = 0; i < 20; i++) await Promise.resolve();
}

(async function run() {
    const first = boot();
    await first.app.selectRoom("R1");
    type(first, "First");
    submit(first);
    assert.equal(first.sends[0].route, "/R1/messages");

    await first.app.selectRoom("R2");
    type(first, "Room two");
    await first.app.uploadFiles([{ name: "R2.txt" }]);
    assert.equal(draft("R1").text, "First");
    assert.equal(draft("R2").text, "Room two");
    const readCount = first.reads.length;
    first.sends[0].resolve({ id: "message-1" });
    await settle();
    assert.equal(first.sends.length, 1);
    assert.equal(first.reads.length, readCount, "an off-room acknowledgment does not reload the active room");
    assert.equal(draft("R1"), null, "only the accepted R1 revision is removed");
    assert.equal(draft("R2").attachments.length, 1);
    assert.match(first.get("mm-attachment-status").textContent, /ready/);
    assert.equal(first.get("mm-send-status").textContent, "");

    const second = boot();
    await second.app.selectRoom("R2");
    assert.equal(second.get("mm-input").value, "Room two", "R2 survives an app reload");
    assert.match(second.get("mm-attachment-status").textContent, /ready/, "R2 restores its own attachment status");
    await second.app.selectRoom("R1");
    assert.equal(second.get("mm-input").value, "", "R1 does not restore the sent text");
    assert.equal(second.get("mm-attachment-status").textContent, "", "R1 does not inherit R2 attachment status");

    type(second, "Another R1 message");
    submit(second);
    type(second, "New R1 draft");
    await second.app.selectRoom("R2");
    await second.app.selectRoom("R1");
    second.sends[0].resolve({ id: "message-2" });
    await settle();
    assert.equal(second.get("mm-input").value, "New R1 draft");
    assert.equal(draft("R1").text, "New R1 draft");

    second.app.openThread("thread-1");
    type(second, "Thread reply", true);
    submit(second, true);
    const rejected = second.sends[1];
    await second.app.selectRoom("R2");
    rejected.reject(new Error("response lost"));
    await settle();
    assert.equal(second.get("mm-input").value, "Room two");
    assert.equal(second.get("mm-retry-send").hidden, true, "an off-room failure cannot arm the R2 composer");
    assert.equal(draft("R1", "thread-1").retry.payload.client_message_id, rejected.payload.client_message_id);

    const reopened = boot();
    await reopened.app.selectRoom("R1");
    reopened.app.openThread("thread-1");
    assert.equal(reopened.get("mm-thread-retry-send").hidden, false);
    reopened.get("mm-thread-retry-send").click();
    assert.equal(reopened.sends[0].route, "/R1/messages");
    assert.deepEqual(reopened.sends[0].payload, rejected.payload, "reloading preserves the original thread send and ID");
    reopened.sends[0].resolve({ id: "reply-1" });
    await settle();
    assert.equal(draft("R1", "thread-1"), null);
    assert.equal(draft("R1").text, "New R1 draft");
    assert.equal(draft("R2").text, "Room two");
    assert.equal(draft("R2").attachments.length, 1);
    console.log("PASS Meet room draft ownership and background acknowledgments");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
