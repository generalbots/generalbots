#!/usr/bin/env node
"use strict";

/*
 * #4084 — the transfer reason and internal note stay with the conversation they
 * were typed for. Opening B after A shows B's own draft or pristine defaults;
 * reopening A restores A's text only; a successful transfer clears A's draft;
 * a workspace change discards every draft.
 *
 * Runs the shipped `handoff/modules/06_ownership_transfer.js` in a Node vm over
 * a stub DOM. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4084_handoff_transfer_drafts_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function node(tag) {
    return {
        tag: tag,
        dataset: {},
        value: "",
        style: {},
        textContent: "",
        innerHTML: "",
        setAttribute() {},
        addEventListener() {},
        focus() {},
        querySelectorAll() { return []; }
    };
}

function boot(session) {
    const agent = node("select");
    agent.selectedOptions = [{ textContent: "Agent one" }];
    const reason = node("select");
    reason.options = [{ value: "skill" }, { value: "workload" }, { value: "vip" }];
    reason.selectedOptions = [{ textContent: "Workload balancing" }];
    const notes = node("textarea");
    const modal = node("div");
    const confirm = node("button");
    const status = node("p");
    const thread = node("div");
    thread.appended = [];
    thread.appendChild = element => thread.appended.push(element.innerHTML || "");
    const nodes = {
        transferAgentSelect: agent,
        transferReasonSelect: reason,
        transferNote: notes,
        handoffTransferModal: modal,
        "handoff-transfer-confirm": confirm,
        "transfer-preview-status": status,
        "conversation-thread": thread
    };
    const request = [];
    const feedback = [];
    const app = {
        state: { queue: [{ id: "a", user_name: "Ana" }, { id: "b", user_name: "Ben" }], agents: [] },
        t: (_key, fallback, params = {}) =>
            fallback.replace(/\{(\w+)\}/g, (_match, name) => String(params[name] ?? "")),
        esc(value) { return String(value ?? ""); },
        fmtTime: String,
        renderQueue() {},
        loadAgents: async function () {},
        loadQueue: async function () {},
        openTransfer(id) {
            this._currentTransferId = id;
            agent.innerHTML = "";
            modal.style.display = "flex";
        },
        closeConversation() {},
        showFeedback(message) { feedback.push(message); },
        api(url, options) {
            return new Promise((resolve, reject) => {
                request.push({ url: url, data: JSON.parse(options.body), resolve: resolve, reject: reject });
            });
        }
    };
    const document = {
        activeElement: null,
        getElementById: id => nodes[id] || null,
        querySelector: () => null,
        createElement: tag => node(tag)
    };
    const win = {
        HandoffApp: app,
        __GB_SESSION__: Object.assign(
            { user_id: "operator", session_id: "s-1", organization_id: "org", bot_id: "first" },
            session || {})
    };
    const file = path.join(__dirname, "../handoff/modules/06_ownership_transfer.js");
    vm.runInNewContext(fs.readFileSync(file, "utf8"), { window: win, document: document }, { filename: file });
    return { app, agent, reason, notes, modal, status, thread, request, feedback, win };
}

async function main() {
    // A's text never leaks into B; B starts pristine (the reported bug).
    const h = boot();
    h.app.openTransfer("a");
    h.agent.value = "agent-1";
    h.reason.value = "workload";
    h.notes.value = "Case A notes";
    h.app.closeTransferModal();
    h.app.openTransfer("b");
    assert.equal(h.notes.value, "", "B must not show A's internal note");
    assert.equal(h.reason.value, "skill", "B starts on the pristine reason default");
    assert.equal(h.agent.value, "", "B starts with no recipient selected");

    // A -> B -> A restores each conversation's own draft.
    h.agent.value = "agent-2";
    h.reason.value = "vip";
    h.notes.value = "Case B notes";
    h.app.openTransfer("a");
    assert.equal(h.notes.value, "Case A notes");
    assert.equal(h.reason.value, "workload");
    assert.equal(h.agent.value, "agent-1");

    // The submit payload is built from the selected conversation only.
    h.app.state.current = { id: "a", user_name: "Ana", channel: "chat" };
    const first = h.app.confirmTransfer();
    assert.equal(h.request.length, 1);
    assert.deepEqual(h.request[0].data, {
        agent_id: "agent-1", reason: "workload", notes: "Case A notes"
    });
    h.request[0].resolve({
        queue: { id: "a", user_name: "Ana", agent_id: "agent-1" },
        event: {
            id: "event-a", kind: "transferred", created_at: "2026-12-15T18:00:00Z",
            payload: { agent_name: "Agent one", reason: "workload" }
        }
    });
    await first;
    assert.equal(h.modal.style.display, "none", "accepted transfer closes its dialog");
    assert.ok(h.thread.appended.length >= 1, "the accepted transfer reaches the transcript");
    assert.equal(h.thread.appended.join(" ").includes("Case A notes"), false,
        "the internal note stays out of the transcript");

    // Reopening after an accepted transfer is pristine, B keeps its draft.
    h.app.openTransfer("a");
    assert.equal(h.notes.value, "");
    assert.equal(h.reason.value, "skill");
    h.app.openTransfer("b");
    assert.equal(h.notes.value, "Case B notes");
    assert.equal(h.reason.value, "vip");

    // A failed transfer keeps B's draft for the retry.
    h.agent.value = "agent-3";
    const retry = h.app.confirmTransfer();
    const lost = new Error("recipient lost");
    lost.status = 409;
    h.request[1].reject(lost);
    await retry;
    assert.equal(h.request[1].data.notes, "Case B notes");
    h.app.closeTransferModal();
    h.app.openTransfer("b");
    assert.equal(h.notes.value, "Case B notes");
    assert.equal(h.reason.value, "vip");
    h.app.openTransfer("a");
    assert.equal(h.notes.value, "", "A's accepted draft is gone for good");

    // A workspace change discards every draft and resets the controls.
    h.win.__GB_SESSION__.bot_id = "second";
    h.app.openTransfer("b");
    assert.equal(h.notes.value, "");
    assert.equal(h.reason.value, "skill");
    assert.equal(h.agent.value, "");
    h.app.openTransfer("a");
    assert.equal(h.notes.value, "");

    console.log("issue_4084_handoff_transfer_drafts_offline: ok");
}

main().catch(error => {
    console.error(error);
    process.exitCode = 1;
});
