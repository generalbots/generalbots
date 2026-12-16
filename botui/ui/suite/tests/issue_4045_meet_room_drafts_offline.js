"use strict";

/*
 * #4045 — Acknowledging a message after switching rooms must not remove the
 * destination room's saved draft.
 *
 * Contract:
 *   1. the request and its acknowledgment stay bound to the originating room;
 *   2. only the submitted revision is cleared, a newer draft survives;
 *   3. switching rooms stores the outgoing composer and restores the incoming
 *      room's own draft (also after a reload);
 *   4. an off-room acknowledgment does not reload the visible conversation;
 *   5. a late rejection keeps the text recoverable in its origin thread and
 *      the retry is sent to that room, not to the focused one;
 *   6. unrelated pending attachments survive an off-room acknowledgment.
 *
 * Run: node botui/ui/suite/tests/issue_4045_meet_room_drafts_offline.js
 * Offline only: synthetic rooms and a stubbed API; no server or browser.
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom");

const MODULES = path.join(__dirname, "../meet/modules");
const MEET_HTML = path.join(__dirname, "../meet/meet.html");
const MESSAGING = /^7(0_state|1_rooms|2|3_threads|4_init)/;
const disk = new Map();

/*
 * Load the same messaging modules, in the same order, that meet.html serves:
 * sections 70-74 (state, rooms, messages, send/composer splits, threads, init).
 */
function messagingSources() {
    return Array.from(
        fs.readFileSync(MEET_HTML, "utf8").matchAll(/\/suite\/meet\/modules\/([\w.-]+\.js)\?/g)
    )
        .map((match) => match[1])
        .filter((name) => MESSAGING.test(name.replace(/\.js$/, "")));
}

function boot(store) {
    const diskStore = store || disk;
    const document = createDocument();
    document.body.innerHTML = '<div id="meet-messaging-root"></div>';
    const posts = [];
    const reads = [];
    const window = {
        localStorage: {
            getItem: (key) => (diskStore.has(key) ? diskStore.get(key) : null),
            setItem: (key, value) => diskStore.set(key, String(value)),
            removeItem: (key) => diskStore.delete(key)
        },
        sessionStorage: {
            getItem: () => null,
            setItem: () => {},
            removeItem: () => {}
        }
    };
    const fetch = async (url) => {
        const target = String(url);
        if (target.indexOf("/api/meet/mentions") === 0) {
            return { ok: true, json: async () => [] };
        }
        return { ok: true, json: async () => ({ user_id: "me" }) };
    };
    const context = vm.createContext({ window, document, fetch, console });
    const load = (file) => vm.runInContext(
        fs.readFileSync(path.join(MODULES, file), "utf8"), context, { filename: file }
    );
    const sources = messagingSources();
    sources.filter((name) => name !== "74_init.js").forEach(load);
    const app = window.GBMeetMessaging;
    app.api = function (route, options) {
        if (options && options.method === "POST" && /\/messages$/.test(route)) {
            return new Promise((resolve, reject) => {
                posts.push({ route, payload: JSON.parse(options.body), resolve, reject });
            });
        }
        if (/\/messages/.test(route)) {
            reads.push(route);
            return Promise.resolve([]);
        }
        return Promise.resolve([]);
    };
    app.loadIdentity = async function () {};
    app.loadRooms = async function () {};
    app.loadMentionCount = function () {};
    app.readBase64 = async function () { return "eA=="; };
    load("74_init.js");
    return {
        app,
        posts,
        reads,
        disk: diskStore,
        get: (id) => document.getElementById(id)
    };
}

function type(instance, text, thread) {
    const input = instance.get(thread ? "mm-thread-input" : "mm-input");
    input.value = text;
    input.dispatchEvent({ type: "input", target: input });
}

function submit(instance, thread) {
    const form = instance.get(thread ? "mm-thread-composer" : "mm-composer");
    form.dispatchEvent({ type: "submit", preventDefault() {}, target: form });
}

function draft(room, thread, store) {
    const target = store || disk;
    return target.get("meet:draft:" + room + ":" + (thread || "root")) || "";
}

async function settle() {
    for (let round = 0; round < 30; round += 1) await Promise.resolve();
}

(async function run() {
    // 1. The headline bug: the R1 acknowledgment, seen while R2 is focused,
    // must not delete R2's draft and must not refresh R2's message list.
    const first = boot();
    await first.app.selectRoom("R1");
    type(first, "First");
    submit(first);
    assert.equal(first.posts.length, 1, "submitting R1 starts exactly one request");
    assert.match(first.posts[0].route, /\/R1\/messages$/, "the request keeps the origin room");

    await first.app.selectRoom("R2");
    type(first, "Room two");
    assert.equal(draft("R1"), "First", "the accepted revision awaits its acknowledgment");
    assert.equal(draft("R2"), "Room two", "R2 saved its own unsent text");
    const readsBeforeAck = first.reads.length;

    first.posts[0].resolve({ id: "message-1" });
    await settle();
    assert.equal(first.posts.length, 1, "one acknowledgment does not start another request");
    assert.equal(first.reads.length, readsBeforeAck, "an off-room ack does not reload the visible room");
    assert.equal(draft("R2"), "Room two", "the destination draft survives the acknowledgment");
    assert.equal(draft("R1"), "", "only the submitted R1 revision is cleared");
    assert.equal(first.get("mm-input").value, "Room two", "the visible composer still shows R2 text");

    // 2. R2 keeps its draft through a reload; R1 never restores sent text.
    const reloaded = boot();
    await reloaded.app.selectRoom("R2");
    assert.equal(reloaded.get("mm-input").value, "Room two", "R2 reopens with its unsent text");
    await reloaded.app.selectRoom("R1");
    assert.equal(reloaded.get("mm-input").value, "", "R1 does not restore an already sent message");

    // 2b. A switch shows the destination room's own text: R1's unsent draft is
    // neither carried into R2 nor lost while another room is edited.
    const switching = boot(new Map());
    await switching.app.selectRoom("R1");
    type(switching, "Draft in R1");
    await switching.app.selectRoom("R2");
    assert.equal(switching.get("mm-input").value, "", "R2 opens empty, not with R1's unsent text");
    type(switching, "Room two");
    await switching.app.selectRoom("R1");
    assert.equal(switching.get("mm-input").value, "Draft in R1", "R1 gets its own draft back");
    assert.equal(draft("R2", null, switching.disk), "Room two", "R2 keeps its draft while R1 is shown");

    // 3. Switching twice while a newer R1 draft exists keeps that newer edit.
    type(reloaded, "Another R1 message");
    submit(reloaded);
    type(reloaded, "New R1 draft");
    await reloaded.app.selectRoom("R2");
    await reloaded.app.selectRoom("R1");
    assert.equal(reloaded.get("mm-input").value, "New R1 draft", "the newer R1 edit comes back");
    reloaded.posts[0].resolve({ id: "message-2" });
    await settle();
    assert.equal(draft("R1"), "New R1 draft", "a late ack cannot clear a newer revision");
    assert.equal(reloaded.get("mm-input").value, "New R1 draft", "the newer edit stays visible");

    // 4. Thread reply, then a late rejection while R2 is focused: the text is
    // recovered in R1's thread and the retry goes back to R1 with the same id.
    reloaded.app.openThread("thread-1");
    await settle();
    type(reloaded, "Thread reply", true);
    submit(reloaded, true);
    const rejected = reloaded.posts[1];
    assert.match(rejected.route, /\/R1\/messages$/, "a thread reply keeps the origin room");
    assert.equal(rejected.payload.thread_root_id, "thread-1", "the thread root is captured");
    await reloaded.app.selectRoom("R2");
    type(reloaded, "Room two");
    rejected.reject(new Error("response lost"));
    await settle();
    assert.equal(reloaded.get("mm-input").value, "Room two", "an off-room failure cannot edit R2");
    assert.equal(draft("R1", "thread-1"), "Thread reply", "the rejected reply stays recoverable");

    await reloaded.app.selectRoom("R1");
    reloaded.app.openThread("thread-1");
    await settle();
    assert.equal(reloaded.get("mm-thread-input").value, "Thread reply", "the thread draft reopens");
    submit(reloaded, true);
    const retry = reloaded.posts[2];
    assert.match(retry.route, /\/R1\/messages$/, "the retry identifies the originating room");
    assert.equal(retry.payload.content, "Thread reply", "the retry sends the recovered text");
    assert.notEqual(retry.payload.content, "Room two", "the focused room's text is never sent");
    assert.equal(retry.payload.thread_root_id, "thread-1", "the retry keeps the thread root");
    assert.equal(
        retry.payload.client_message_id,
        rejected.payload.client_message_id,
        "a retry reuses the original client id"
    );
    retry.resolve({ id: "reply-1" });
    await settle();
    assert.equal(draft("R1", "thread-1"), "", "the accepted thread reply is cleared");
    assert.equal(draft("R2"), "Room two", "R2's draft is still untouched");

    // 5. An unrelated pending attachment and its status survive an off-room ack.
    const attachments = boot();
    await attachments.app.selectRoom("R1");
    type(attachments, "First");
    submit(attachments);
    await attachments.app.selectRoom("R2");
    await attachments.app.uploadFiles([{ name: "r2.txt" }]);
    assert.equal(attachments.app.state.pendingAttachments.length, 1, "R2 attached one file");
    attachments.posts[0].resolve({ id: "message-3" });
    await settle();
    assert.equal(
        attachments.app.state.pendingAttachments.length,
        1,
        "a R1 acknowledgment keeps R2's pending attachment"
    );
    assert.equal(draft("R2"), "Room two", "the R2 draft is untouched by the attachment");
    assert.equal(attachments.get("mm-input").value, "Room two", "the R2 composer keeps its text");

    console.log("PASS Meet room drafts survive background acknowledgments");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
