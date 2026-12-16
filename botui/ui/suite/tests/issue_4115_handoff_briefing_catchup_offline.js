#!/usr/bin/env node
"use strict";

/*
 * #4115 — a transfer briefing is a snapshot of the conversation, so the
 * recipient must see the messages that arrived after it, jump to the first one
 * and only move the boundary after a deliberate review. Acknowledging reading
 * is not accepting ownership, and replayed/out-of-order history must still
 * yield the same two new messages.
 *
 * Offline only: the shipped handoff modules run in a Node vm against a stub api
 * and the shared MiniNode document. No server, browser or cargo.
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const MODULES = ["01_core", "02_queue_agents", "06_ownership_transfer", "06b_briefing_catchup"];
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
    "handoff-catchup-title", "handoff-catchup-count", "handoff-catchup-jump",
    "handoff-catchup-ack", "handoff-catchup-retry", "handoff-catchup-briefing",
    "handoff-catchup-linked", "handoff-catchup-goal", "handoff-catchup-next",
    "handoff-catchup-due", "handoff-catchup-reviewed",
    "handoff-catchup-uncertain-unavailable", "handoff-catchup-uncertain-missing",
    "handoff-catchup-uncertain-removed", "handoff-catchup-uncertain-unreadable"
];

function message(id, sequence, content, extra) {
    return Object.assign({
        id: id,
        sequence: sequence,
        role: 0,
        content: content,
        created_at: "2026-12-15T09:" + String(sequence).padStart(2, "0") + ":00Z"
    }, extra || {});
}

function briefingCursor() {
    return {
        through_sequence: 12,
        through_id: "m12",
        goal: "Replace the damaged order",
        next_action: "Confirm the pickup window",
        due: "2026-12-16T12:00:00Z"
    };
}

function transferEvent() {
    return {
        id: "ev-transfer",
        kind: "transferred",
        created_at: "2026-12-15T09:12:30Z",
        payload: { agent_name: "Agent B", briefing: briefingCursor() }
    };
}

function history() {
    const rows = [];
    for (let index = 1; index <= 12; index += 1) {
        rows.push(message("m" + index, index, "Message " + index));
    }
    return rows;
}

function later(extra) {
    const rows = history();
    rows.push(message("m13", 13, "Correction: the address changed"));
    rows.push(message("m14", 14, "Signed delivery note attached", extra));
    return rows;
}

function payload(messages, extra) {
    return Object.assign({
        available: true,
        count: messages.length,
        messages: messages,
        events: [transferEvent()]
    }, extra || {});
}

function boot() {
    const document = createDocument();
    const mount = (id, tag) => {
        const element = document.createElement(tag || "div");
        element.id = id;
        document.body.appendChild(element);
        return element;
    };
    const ui = {
        document: document,
        panel: mount("handoffConversation"),
        title: mount("conversation-title", "h2"),
        owner: mount("handoff-context-owner"),
        availability: mount("handoff-context-availability"),
        age: mount("handoff-context-age"),
        control: mount("handoff-context-control"),
        thread: mount("conversation-thread"),
        input: mount("conversation-reply", "textarea"),
        reply: mount("conversation-reply-form", "form"),
        resolve: mount("conversation-resolve", "section"),
        status: mount("conversation-status")
    };
    const sandbox = { document: document, setImmediate: setImmediate };
    sandbox.window = sandbox;
    sandbox.__GB_SESSION__ = { user_id: "u1", session_id: "s1", organization_id: "o1", bot_id: "b1" };
    const context = vm.createContext(sandbox);
    for (const name of MODULES) {
        const filename = path.join(__dirname, "../handoff/modules", name + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    }
    const app = sandbox.HandoffApp;
    app.esc = (value) => String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    app.fmtTime = (value) => String(value == null ? "" : value);
    app.showFeedback = function (text) { this.lastFeedback = text; };
    app.state.queue = [{
        id: "conv", user_name: "Ana", channel: "chat", agent_name: "Agent B",
        owned_by_me: true, status: "accepted"
    }];
    app.state.agents = [{ id: "a1", name: "Agent A" }, { id: "b1", name: "Agent B", is_self: true }];
    ui.pending = [];
    app.api = (url, options) => new Promise((accept, fail) => {
        ui.pending.push({ url: url, method: (options && options.method) || "GET", body: options && options.body, accept, fail });
    });
    ui.app = app;
    return ui;
}

async function open(ui, data) {
    const opening = ui.app.openConversation("conv");
    ui.pending[ui.pending.length - 1].accept(data);
    await opening;
    return ui.document.getElementById("handoff-catchup");
}

function nodeByText(ui, text) {
    return ui.thread.querySelectorAll(".handoff-message").find((node) => node.textContent.includes(text)) || null;
}

async function replayAndJump() {
    const ui = boot();
    const rows = later();
    // Replayed row (m14 twice) and out-of-order delivery (m14 before m13).
    const data = payload([].concat(history(), [rows[13], rows[12], rows[13]]), { count: 14 });
    const panel = await open(ui, data);

    assert.ok(panel, "the catch-up panel is mounted");
    assert.equal(panel.hidden, false, "the panel is visible with new messages");
    assert.equal(panel.getAttribute("data-later-count"), "2", "a replay still yields two new messages");
    assert.equal(ui.app._catchUpPlan.later.map((entry) => entry.id).join(","), "m13,m14", "out-of-order rows sort by server sequence");
    assert.equal(ui.document.getElementById("handoff-catchup-count").textContent, "2 new since the briefing");
    assert.equal(panel.querySelectorAll(".handoff-catchup-item").length, 2, "only two later messages preview");
    assert.match(ui.document.getElementById("handoff-catchup-briefing").textContent, /Briefing from .*linked to message 12/);
    assert.match(panel.textContent, /Replace the damaged order/, "the briefing goal stays visible");

    const first = ui.thread.querySelector("[data-catchup-first]");
    assert.ok(first && first.textContent.includes("Correction"), "the first new message is marked");
    assert.equal(ui.thread.querySelectorAll('[data-catchup="new"]').length, 3, "replayed nodes stay discoverable too");
    assert.equal(nodeByText(ui, "Message 5").getAttribute("data-catchup"), "briefed", "reviewed messages stay quiet");

    front(ui);
}

// Jump is a focus move only: it never acknowledges or changes the boundary.
function front(ui) {
    const panel = ui.document.getElementById("handoff-catchup");
    panel.querySelector("[data-catchup-jump]").click();
    assert.ok(ui.document.activeElement && ui.document.activeElement.textContent.includes("Correction"),
        "jump focuses the first new message");
}

// The boundary is a deliberate action: rendering again never moves it, and a
// message that arrives during the review stays discoverable.
async function boundaryAndReview() {
    const ui = boot();
    const rows = later();
    const panel = await open(ui, payload(rows));
    const before = ui.pending.length;
    assert.equal(ui.input.value, "", "the composer starts empty");
    ui.input.value = "Internal note draft";

    ui.app._renderThread(payload(rows));
    assert.equal(panel.getAttribute("data-later-count"), "2", "a refresh keeps the boundary");
    assert.equal(ui.pending.length, before, "rendering never calls the server");

    const ack = ui.document.getElementById("handoff-catchup").querySelector("[data-catchup-ack]");
    ack.click();
    const review = ui.app.briefingReview("conv");
    assert.ok(review && review.throughId === "m14", "review records the last seen message");
    assert.equal(review.throughSequence, 14, "review records the reviewed cursor");
    assert.equal(panel.hidden, true, "a reviewed briefing collapses");
    assert.equal(panel.getAttribute("data-later-count"), "0", "the boundary moved after the review");
    assert.match(ui.status.textContent, /Ownership is unchanged/);
    assert.equal(ui.input.value, "Internal note draft", "the customer composer keeps its own text");
    assert.equal(ui.app.state.queue[0].agent_name, "Agent B", "ownership is untouched");
    assert.ok(ui.pending.every((request) => /\/messages$/.test(request.url)),
        "no claim or transfer request was made");
    assert.equal(ui.pending.filter((request) => request.method === "POST").length, 0,
        "acknowledging reading is not a write");

    const growing = later();
    growing.push(message("m15", 15, "Second correction: leave it at the door"));
    ui.app._renderThread(payload(growing));
    assert.equal(panel.hidden, false, "a message during review stays discoverable");
    assert.equal(panel.getAttribute("data-later-count"), "1");
    assert.equal(ui.document.getElementById("handoff-catchup-count").textContent, "1 new since the briefing");
}

async function uncertainty() {
    const base = later();

    const disconnected = boot();
    let panel = await open(disconnected, {
        available: false, count: 0, messages: [], events: [transferEvent()], reason: "no session"
    });
    assert.equal(panel.getAttribute("data-catchup-flags"), "unavailable");
    assert.match(disconnected.document.getElementById("handoff-catchup-uncertain").textContent,
        /no linked chat session/);
    assert.equal(disconnected.document.getElementById("handoff-catchup-count").textContent,
        "Messages after the briefing", "no count is invented without a comparison");
    assert.equal(disconnected.document.getElementById("handoff-catchup-uncertain").getAttribute("role"), "status");

    const removedRow = boot();
    base[13] = message("m14", 14, "Signed delivery note attached", { removed: true });
    panel = await open(removedRow, payload(base));
    assert.match(panel.getAttribute("data-catchup-flags"), /removed/);
    assert.match(panel.textContent, /no longer available/);

    const attachment = boot();
    const missing = later({ attachments: [{ name: "note.pdf", available: false }] });
    panel = await open(attachment, payload(missing));
    assert.match(panel.getAttribute("data-catchup-flags"), /removed/, "a missing attachment is explicit");

    const unreadable = boot();
    const broken = later();
    broken[13] = message("m14", 14, "[unreadable message]");
    panel = await open(unreadable, payload(broken));
    assert.match(panel.getAttribute("data-catchup-flags"), /unreadable/);
    assert.equal(panel.querySelector("[data-catchup-retry]").hasAttribute("hidden"), false);

    const gapped = boot();
    const skipped = [].concat(history(), [message("m14", 14, "A gap follows")]);
    panel = await open(gapped, payload(skipped, { count: 15 }));
    assert.match(panel.getAttribute("data-catchup-flags"), /missing/);
    const before = gapped.pending.length;
    panel.querySelector("[data-catchup-retry]").click();
    assert.equal(gapped.pending.length, before + 1, "requesting missing history re-reads the thread");
    assert.match(gapped.pending[before].url, /\/api\/handoff\/queue\/conv\/messages$/);
}

function catalogs() {
    for (const locale of LOCALES) {
        const filename = path.join(__dirname, "../../../../botlib/locales", locale, "ui-app-workflows.ftl");
        const text = fs.readFileSync(filename, "utf8");
        for (const key of KEYS) {
            const match = new RegExp("^" + key + " = (.+)$", "m").exec(text);
            assert.ok(match, locale + " defines " + key);
            assert.ok(match[1].trim().length > 0, locale + " has a label for " + key);
        }
    }
    const en = fs.readFileSync(path.join(__dirname, "../../../../botlib/locales/en/ui-app-workflows.ftl"), "utf8");
    const pt = fs.readFileSync(path.join(__dirname, "../../../../botlib/locales/pt-BR/ui-app-workflows.ftl"), "utf8");
    assert.match(pt, /^handoff-catchup-title = Mensagens após o resumo$/m, "pt-BR is translated, not copied");
    assert.match(pt, /^handoff-catchup-count = \{count\} novas desde o resumo$/m);
    assert.ok(/^handoff-catchup-uncertain-removed = (.+)$/m.exec(en)[1].length > 40, "English keeps the long label");
}

function staticContract() {
    const html = fs.readFileSync(path.join(__dirname, "../handoff/handoff.html"), "utf8");
    assert.match(html, /06b_briefing_catchup\.js/, "the app loads the catch-up module");
    const css = fs.readFileSync(path.join(__dirname, "../handoff/handoff.css"), "utf8");
    assert.match(css, /\.handoff-catchup-actions button\{min-height:44px;min-width:44px\}/,
        "the catch-up controls are 44px touch targets");
    assert.match(css, /\.handoff-catchup-text\{[^}]*min-width:0/, "the preview cannot widen the page");
    assert.match(css, /@media\(max-width:640px\)[^{]*\{[^}]*\.handoff-catchup/, "the panel adapts to the phone window");
    const module = fs.readFileSync(path.join(__dirname, "../handoff/modules/06b_briefing_catchup.js"), "utf8");
    assert.match(module, /resolveBriefing/, "the module owns the reviewed cursor");
    assert.doesNotMatch(module, /conversation-reply'\)\.value\s*=/, "the module never writes to the composer");
}

// The live transfer event carries no explicit cursor yet: the briefing time is
// the boundary, and a later message is still counted from the server timestamps.
async function timeFallback() {
    const ui = boot();
    const data = payload(later());
    data.events = [{ id: "ev-time", kind: "transferred", created_at: "2026-12-15T09:12:30Z", payload: {} }];
    const panel = await open(ui, data);
    assert.equal(panel.hidden, false, "a timestamped briefing still marks later messages");
    assert.equal(panel.getAttribute("data-later-count"), "2");
    assert.equal(ui.app._catchUpPlan.later[0].id, "m13");
    assert.equal(ui.thread.querySelectorAll('[data-catchup="new"]').length, 2);
    assert.equal(nodeByText(ui, "Message 12").getAttribute("data-catchup"), "briefed",
        "the message right before the briefing stays reviewed");
    panel.querySelector("[data-catchup-ack]").click();
    assert.equal(ui.app.briefingReview("conv").throughId, "m14", "review adopts the timestamped boundary");
}

// A cursor without a linked id still excludes the reviewed message itself.
async function sequenceCursor() {
    const ui = boot();
    const data = payload(later());
    data.events = [{ id: "ev-seq", kind: "transferred", created_at: "2026-12-15T09:12:30Z",
        payload: { briefing: { through_sequence: 12 } } }];
    const panel = await open(ui, data);
    assert.equal(panel.getAttribute("data-later-count"), "2", "the reviewed message is not counted again");
    assert.equal(ui.app._catchUpPlan.later.map((entry) => entry.id).join(","), "m13,m14");
}

async function main() {
    await replayAndJump();
    await timeFallback();
    await sequenceCursor();
    await boundaryAndReview();
    await uncertainty();
    catalogs();
    staticContract();
    console.log("issue_4115_handoff_briefing_catchup_offline: ok");
}

main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
