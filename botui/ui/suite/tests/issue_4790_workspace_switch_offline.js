#!/usr/bin/env node
"use strict";

// #4790 — a page load from the previous workspace must not undo a switch.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const { setImmediate: settle } = require("node:timers/promises");

function panel() {
    return {
        classList: { toggle(name, hidden) { this[name] = hidden; } },
        setAttribute(name, value) { this[name] = value; }
    };
}

async function checkSwitch(lateStatus) {
    const title = { dataset: {} };
    const content = panel();
    const home = panel();
    const status = {};
    const nodes = { "page-title": title, "page-content": content,
        "empty-state": home, "page-save-status": status };
    let finishOld;
    const context = vm.createContext({
        document: {
            readyState: "loading",
            addEventListener() {},
            body: { addEventListener() {} },
            getElementById(id) { return nodes[id]; },
            querySelectorAll() { return []; }
        },
        htmx: { trigger() {} },
        setTimeout() {},
        async fetch(url) {
            if (url === "/api/ui/workspaces/current/switch") return { ok: true };
            if (url === "/api/ui/pages/old/editor") {
                return new Promise(resolve => { finishOld = resolve; });
            }
            return { ok: true, json: async () => ({ title: "Current page" }) };
        }
    });
    context.window = context;
    for (const name of ["workspace-inline", "workspace-workspace"]) {
        const file = require.resolve("../workspace/" + name + ".js");
        vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
    }
    const editor = context.WorkspaceEditor;
    editor.openPage("first");
    await settle();
    assert.equal(editor.getPageId(), "first");
    editor.openPage("old");
    await settle();
    assert.equal(content["aria-busy"], "true");
    context.WorkspaceSwitch.switchTo("second");
    await settle();
    assert.equal(editor.getPageId(), null);
    finishOld({ ok: lateStatus === 200, status: lateStatus, json: async () => ({ title: "Old page" }) });
    await settle();
    assert.equal(editor.getPageId(), null, "late response must not restore an old page");
    assert.equal(title.value, "");
    assert.equal(title.disabled, false);
    assert.equal(status.textContent, "");
    assert.equal(content["aria-busy"], "false");
    assert.equal(content.classList.hidden, true);
    assert.equal(home.classList.hidden, false);

    editor.openPage("new");
    await settle();
    assert.equal(editor.getPageId(), "new");
    assert.equal(title.value, "Current page");
    assert.equal(content.classList.hidden, false);
}

Promise.all([checkSwitch(200), checkSwitch(403)]).then(() => {
    console.log("Workspace switch during page load: PASS");
});
