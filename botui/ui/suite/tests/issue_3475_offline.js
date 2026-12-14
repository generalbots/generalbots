#!/usr/bin/env node
"use strict";

/*
 * #3475 — Events administrative timeline, offline contract.
 *
 * Drives the shipped event modules through a tiny DOM and checks the queue
 * behavior that matters: pausing accumulates an unread count, resuming keeps
 * the selected event, correlation groups share a reference, occurrence time is
 * separate from delivery status, and replay never fires on selection or Chat.
 *
 * Run: node botui/ui/suite/tests/issue_3475_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

class El {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.children = [];
        this.attributes = {};
        this.listeners = {};
        this.dataset = {};
        this.className = "";
        this.textContent = "";
        this.hidden = false;
        this.value = "";
        this.classList = {
            _o: this,
            add(name) { this._o.className = (this._o.className + " " + name).trim(); },
            remove(name) { this._o.className = (" " + this._o.className + " ").replace(" " + name + " ", " ").trim(); },
            contains(name) { return (" " + this._o.className + " ").indexOf(" " + name + " ") !== -1; },
            toggle(name, force) { if (force === false) this.remove(name); else if (force === true) this.add(name); else if (this.contains(name)) this.remove(name); else this.add(name); },
        };
    }
    setAttribute(name, value) { this.attributes[name] = String(value); if (name === "id") this.id = String(value); }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
    append(...nodes) { nodes.forEach((n) => this.appendChild(n)); }
    remove() { if (this.parentNode) this.parentNode.children = this.parentNode.children.filter((n) => n !== this); }
    querySelector() { return null; }
    querySelectorAll() { return []; }
    focus() {}
    click() { (this.listeners.click || []).forEach((fn) => fn({ target: this, preventDefault() {}, stopPropagation() {} })); }
    scrollIntoView() {}
    matches() { return false; }
    closest() { return null; }
}

const ids = {};
["events-app", "events-filter", "events-pause-btn", "events-unread", "events-stream-status",
    "events-stream-retry", "events-timeline", "events-inspector", "events-chat-context",
    "events-automation-status"].forEach((id) => { ids[id] = new El("div"); ids[id].id = id; });
ids["events-pause-btn"].dataset = {};

const sandbox = {
    window: {},
    document: {
        body: new El("body"),
        getElementById(id) { return ids[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        createElement(tag) { return new El(tag); },
        createTextNode(text) { const n = new El("#text"); n.textContent = text; return n; },
        addEventListener() {},
    },
    console,
    Promise,
    Date,
    JSON,
    setTimeout,
    clearTimeout,
};
sandbox.window.document = sandbox.document;
sandbox.document.body.dataset = {};
const context = vm.createContext(sandbox);

const contract = {
    EVENT_NAMES: ["sheet.exported", "doc.uploaded"],
    tr(key, fallback, params) {
        let text = String(fallback == null ? key : fallback);
        Object.keys(params || {}).forEach((name) => { text = text.split("{" + name + "}").join(String(params[name])); });
        return text;
    },
};
sandbox.window.GBEvents = { contract };
vm.runInContext(read("events/04_stream.js"), context, { filename: "04_stream.js" });

const NS = sandbox.window.GBEvents;
assert(NS.stream, "events stream module is exposed");
const state = NS.stream.state;

function envelope(id, type, at, doc) {
    return { event_id: id, event_type: type, enqueued_at: at, payload: { occurred_at: at, doc_id: doc } };
}

/* 1. Pause accumulates an unread count and does not render new rows. */
let incoming = null;
NS.api = {
    openAllStream(onEnvelope, onStatus) {
        incoming = onEnvelope;
        onStatus("live");
        return function () {};
    },
};
NS.stream.init();
NS.stream.start();
NS.stream.render();
ids["events-pause-btn"].click();
assert.strictEqual(state.paused, true, "pause button toggles pause");
incoming(envelope("e1", "sheet.exported", "2026-12-14T10:00:00Z", "doc-1"));
incoming(envelope("e2", "doc.uploaded", "2026-12-14T10:01:00Z", "doc-1"));
assert.strictEqual(state.unread, 2, "both arriving events are counted while paused");
assert(/2 new while paused/.test(ids["events-unread"].textContent), "the unread count is visible");
assert.strictEqual(state.events.length, 2, "events are still buffered while paused");

/* 2. Resuming keeps the selection and clears the unread counter. */
state.selected = state.events[1];
const selectedId = state.selected.id;
ids["events-pause-btn"].click();
assert.strictEqual(state.paused, false);
assert.strictEqual(state.unread, 0, "resume clears the unread count");
assert.strictEqual(state.selected.id, selectedId, "resume never jumps past the selected event");

/* 3. Delivery status is separate from occurrence time. */
const stream = read("events/04_stream.js");
assert(/occurredAt: occurred/.test(stream) && /enqueuedAt: envelope\.enqueued_at/.test(stream),
    "occurrence and delivery times are stored separately");
assert(/events-occurred/.test(stream) && /events-delivery-queued/.test(stream),
    "the row shows both the occurrence time and the delivery status");
assert(/Correlation reference/.test(stream) && /group\.key/.test(stream),
    "groups are keyed by correlation reference");
assert(/payload\.doc_id \|\| payload\.workspace_id/.test(stream),
    "correlation is derived from the document/workspace reference");

/* 4. Replay is explicit only: selection and Chat never call it. */
const access = read("events/05_stream_view.js");
assert(/Selecting an event never replays it/.test(stream),
    "the inspector states that selection does not replay");
assert(/button\.addEventListener\("click", function \(\) \{ replay\(letter, button\); \}\)/.test(stream),
    "replay is wired to its own button");
assert(!/replay\(/.test(access), "the Chat handoff never calls replay");
assert(/No payload, headers or addresses/.test(access), "Chat context excludes payloads and addresses");
assert(/recheck: function \(\)/.test(access), "Chat rechecks access before resolving the reference");
assert(/events-replay-denied/.test(stream), "a denied replay is explained");
assert(/events-replay-idempotent/.test(stream), "a repeat replay reports that nothing was delivered twice");

/* 5. The stream has distinct unavailable / connecting / empty states. */
assert(/events-stream-unavailable/.test(stream) && /events-stream-connecting/.test(stream) &&
    /events-timeline-empty/.test(stream), "unavailable, connecting and empty are separate");
assert(/retryStream/.test(stream) && /events-stream-retry/.test(stream), "retry reopens the stream");
assert(/function stop\(/.test(stream) && /state\.close = null/.test(stream), "close stops polling/subscription");

const api = read("events/00_api.js");
assert(/types=.*encodeURIComponent\(selected\)/.test(api), "the admin stream subscribes to all types");
assert(/gb-access-token/.test(api) || /same-origin/.test(api), "the socket is same-origin, no token in the URL");

/* 6. A repeated event_id refreshes one row instead of rendering it twice. */
incoming(envelope("e3", "sheet.exported", "2026-12-14T10:02:00Z", "doc-1"));
assert.strictEqual(state.events.length, 3, "a genuinely new event is still added");
assert.strictEqual(state.events[0].id, "e3", "the newest event leads the timeline");

incoming(envelope("e3", "sheet.exported", "2026-12-14T10:02:00Z", "doc-2"));
assert.strictEqual(state.events.length, 3, "a duplicate event_id does not add a second row");
assert.strictEqual(state.events.filter((item) => item.id === "e3").length, 1,
    "the event_id appears exactly once");
assert.strictEqual(state.events[0].id, "e3", "the duplicate keeps its position");
assert.strictEqual(state.events[0].correlation, "doc-2", "the newest payload replaces the older one");
assert.strictEqual(state.events.map((item) => item.id).join(","), "e3,e2,e1",
    "the order stays stable after a duplicate");

/* 7. Paused announcements happen once per event, duplicates included. */
ids["events-pause-btn"].click();
assert.strictEqual(state.paused, true, "the timeline is paused again");
incoming(envelope("e3", "sheet.exported", "2026-12-14T10:02:00Z", "doc-3"));
assert.strictEqual(state.unread, 0, "a duplicate while paused is not counted as new");
assert.strictEqual(state.events.length, 3, "the duplicate is still one row while paused");
assert.strictEqual(state.events[0].correlation, "doc-3",
    "a paused duplicate still keeps the newest payload");
incoming(envelope("e4", "doc.uploaded", "2026-12-14T10:03:00Z", "doc-1"));
assert.strictEqual(state.unread, 1, "a genuinely new event is announced exactly once");
assert.strictEqual(state.events.length, 4, "the new event is buffered while paused");
ids["events-pause-btn"].click();

/* 8. Out-of-order delivery is placed by time, not by arrival. */
incoming(envelope("e0", "sheet.exported", "2026-12-14T09:59:00Z", "doc-1"));
assert.strictEqual(state.events.map((item) => item.id).join(","), "e4,e3,e2,e1,e0",
    "an older late event lands after the newer rows");
incoming(envelope("e2", "doc.uploaded", "2026-12-14T10:01:00Z", "doc-1"));
assert.strictEqual(state.events.length, 5, "a late duplicate is not appended");
assert.strictEqual(state.events.map((item) => item.id).join(","), "e4,e3,e2,e1,e0",
    "a late duplicate leaves the order untouched");
assert.strictEqual(state.selected && state.selected.id, "e1",
    "the selection survives dedupe and out-of-order delivery");

console.log("issue_3475_offline: all checks passed (pause/unread, correlation, explicit replay, dedupe/order)");
