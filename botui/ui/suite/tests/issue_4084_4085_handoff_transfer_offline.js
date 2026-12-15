"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const node = () => ({ dataset: {}, value: "", style: {}, setAttribute() {}, addEventListener() {}, focus() {} });
const agent = node();
agent.selectedOptions = [{ textContent: "Assigned agent" }];
const reason = node();
reason.options = [{ value: "skill" }, { value: "workload" }, { value: "vip" }];
const notes = node();
const modal = node();
const button = node();
const status = node();
const nodes = {
    transferAgentSelect: agent, transferReasonSelect: reason, transferNote: notes,
    handoffTransferModal: modal, "handoff-transfer-confirm": button, "transfer-preview-status": status,
};
const pending = [];
const feedback = [];
const app = {
    state: { queue: [{ id: "a", user_name: "Ana" }, { id: "b", user_name: "Ben" }], agents: [] },
    t: (_key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, name) => params[name]),
    renderQueue() {},
    openTransfer(id) { this._currentTransferId = id; modal.style.display = "flex"; },
    showFeedback(message) { feedback.push(message); },
    api: (url, options) => new Promise((resolve, reject) => {
        pending.push({ url, data: JSON.parse(options.body), resolve, reject });
    }),
};
const context = {
    window: { HandoffApp: app, __GB_SESSION__: { user_id: "operator", bot_id: "first" } },
    document: { getElementById: id => nodes[id] || null, querySelector: () => null },
};
const modulePath = path.join(__dirname, "../handoff/modules/06_ownership_transfer.js");
vm.runInNewContext(fs.readFileSync(modulePath, "utf8"), context);

async function main() {
    app.openTransfer("a");
    notes.value = "A only";
    reason.value = "workload";
    agent.value = "agent";
    const first = app.confirmTransfer();
    app.closeTransferModal();
    app.openTransfer("b");
    assert.equal(notes.value, "");
    assert.equal(reason.value, "skill");
    notes.value = "B only";
    reason.value = "vip";
    app.openTransfer("a");
    assert.equal(notes.value, "A only");
    assert.equal(reason.value, "workload");
    await app.confirmTransfer();
    assert.equal(pending.length, 1);
    app.openTransfer("b");
    pending[0].resolve({ queue: { id: "a", user_name: "Ana", agent_id: "agent" } });
    await first;
    assert.equal(app._currentTransferId, "b");
    assert.equal(modal.style.display, "flex");
    assert.equal(notes.value, "B only");
    assert.equal(reason.value, "vip");
    assert.deepEqual(pending[0].data, { agent_id: "agent", notes: "A only", reason: "workload" });
    assert.match(feedback.at(-1), /Ana/);
    app.openTransfer("a");
    assert.equal(notes.value, "");
    app.openTransfer("b");
    context.window.__GB_SESSION__.bot_id = "second";
    app.openTransfer("b");
    assert.equal(notes.value, "");
}

main().catch(error => { console.error(error); process.exitCode = 1; });
