"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const source = fs.readFileSync(require.resolve("../workspace/workspace-inline.js"), "utf8");
const css = fs.readFileSync(require.resolve("../workspace/workspace-inline.css"), "utf8");
assert.match(css, /\.gb-app\.workspace-app\s*\{[^}]*flex-direction:\s*row/,
    "override the desktop column layout so the editor keeps its height");
const pattern = new RegExp("^" + source.match(/userId\.pattern = "([^"]+)"/)[1] + "$");
assert.ok(pattern.test("12345678-abcd-4321-abcd-123456789012"));
assert.ok(!pattern.test("123456789012345678"), "reject numeric Directory subjects");
const listener = source.match(/document\.body\.addEventListener\("pageCreated",[\s\S]*?\n        \}\);/)[0];
const form = { matches: selector => selector.includes("form.page-form") };
const template = { matches: selector => selector.includes("button.workspace-template-btn") };
const modal = { contains: target => target === form || target === template };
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
created({ target: template, detail: { id: "notes" } });
assert.equal(closed, 2, "confirmed template creation closes the chooser");
assert.deepEqual(opened, ["other", "child", "notes"]);
console.log("Workspace page creation dialog PASS");
