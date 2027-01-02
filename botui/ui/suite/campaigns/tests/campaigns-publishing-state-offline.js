#!/usr/bin/env node
"use strict";

/* Campaign publish destination choices survive reopening, scoped per campaign. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../..");
const source = fs.readFileSync(path.join(root,
    "botui/ui/suite/campaigns/campaigns-publishing.js"), "utf8");
const section = { id: "studio-publish-destinations" };
const content = {
    querySelector(selector) { return selector === ".xrm-form-actions" ? null : null; },
    appendChild() {},
};
const dialog = { querySelector() { return content; } };
const document = {
    getElementById(id) {
        if (id === "studio-publish-dialog") return dialog;
        if (id === "studio-publish-destinations") return section;
        return null;
    },
    createElement() { return { id: "", className: "" }; },
};
let activeBot = "bot-a";
const state = { sourceId: "", selection: {} };
const controller = {
    state,
    mount() {},
    async prepare(id) {
        state.botId = activeBot;
        state.sourceId = id;
        state.selection = {};
    },
    render() {},
};
let opens = 0;
const window = {
    CampStudio: {
        state: { campaigns: [] },
        actions: { async openPublish() { opens += 1; return "opened"; } },
    },
    GBPublishing: { create() { return controller; } },
};
vm.runInNewContext(source, { window, document, decodeURIComponent, Object, Array, String });

(async function () {
    assert.strictEqual(await window.CampStudio.actions.openPublish("campaign-a"), "opened");
    state.selection = { linkedin: true, telegram: false };
    await window.CampStudio.actions.openPublish("campaign-a");
    assert.strictEqual(JSON.stringify(state.selection), JSON.stringify({ linkedin: true, telegram: false }),
        "reopening the same campaign restores its destination choices");

    await window.CampStudio.actions.openPublish("campaign-b");
    assert.strictEqual(JSON.stringify(state.selection), "{}", "another campaign starts with its own choices");
    state.selection = { discord: true };
    await window.CampStudio.actions.openPublish("campaign-a");
    assert.strictEqual(JSON.stringify(state.selection), JSON.stringify({ linkedin: true, telegram: false }),
        "switching campaigns restores the original campaign selection");
    assert.strictEqual(opens, 4, "each open reaches the existing Campaigns action");
    activeBot = "bot-b";
    await window.CampStudio.actions.openPublish("campaign-a");
    assert.deepStrictEqual(Object.keys(state.selection), [], "workspace switch clears destinations");
    console.log("Campaigns publishing selection restore: PASS");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
