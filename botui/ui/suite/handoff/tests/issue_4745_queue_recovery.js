"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

const list = { innerHTML: "" };
const summary = { textContent: "1" };
const document = {
    getElementById: id => ({ "queue-list": list, "queue-summary": summary })[id]
};
const app = {
    state: { queue: [], current: { id: "case", owned_by_me: true } },
    t: (key, fallback, args) => args?.error || key,
    esc: value => value
};
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../modules/02_queue_agents.js"), "utf8"),
    { window: { HandoffApp: app }, document });

(async () => {
    let controls;
    app.renderConversationContext = item => { controls = item.owned_by_me; };
    app.api = async () => [{ id: "case", owned_by_me: false }];
    app.renderStats = () => {};
    const render = app.renderQueue;
    app.renderQueue = () => { list.innerHTML = "queue"; };
    await app.loadQueue();
    assert.equal(controls, false);
    app.api = async () => { throw Object.assign(new Error("private detail"), { status: 403 }); };
    await app.loadQueue();
    assert.equal(app.state.current, null);
    assert.equal(summary.textContent, "");
    assert.match(list.innerHTML, /error-permission-denied/);
    assert.doesNotMatch(list.innerHTML, /private detail/);
    render.call(app);
    assert.match(list.innerHTML, /data-handoff-retry-queue/);
    app.api = async () => ({});
    await app.loadQueue();
    assert.match(list.innerHTML, /error-unknown/);
    app.api = async () => [];
    await app.loadQueue();
    assert.equal(app.state.queueError, false);
    assert.equal(list.innerHTML, "queue");
    console.log("Handoff ownership refresh, failure and recovery PASS");
})();
