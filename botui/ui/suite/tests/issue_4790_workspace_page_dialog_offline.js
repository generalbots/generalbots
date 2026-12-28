"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const source = fs.readFileSync(require.resolve("../workspace/workspace-inline.js"), "utf8");
const listener = source.match(/document\.body\.addEventListener\("pageCreated",[\s\S]*?\n        \}\);/)[0];
const form = {};
const modal = { querySelector: selector => selector === "form.page-form" ? form : null };
const opened = [];
let created, closed = 0;
const document = {
    body: { addEventListener(name, fn) { created = fn; } },
    getElementById: id => id === "workspace-modal" ? modal : null
};
new Function("document", "window", "openWorkspacePage", "refreshSidebar", listener)(
    document, { closeWorkspaceModal() { closed++; } }, id => opened.push(id), () => {});
created({ target: form, detail: {} });
created({ target: {}, detail: { id: "other" } });
assert.equal(closed, 0, "keep an unconfirmed or unrelated draft open");
created({ target: form, detail: { id: "child" } });
assert.equal(closed, 1);
assert.deepEqual(opened, ["other", "child"]);
console.log("Workspace page creation dialog PASS");
