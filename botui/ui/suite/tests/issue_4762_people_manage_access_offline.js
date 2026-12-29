"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const nodes = {};
const actions = [];
function node(id) {
    return nodes[id] = { dataset: {}, addEventListener(type, handler) { this[type] = handler; } };
}
const groups = node("groups-tab");
const csv = node("adv-search-export-csv");
const zip = node("adv-search-export-pack");
const importCsv = node("adv-search-import-csv");
const exportAccess = node("people-export-access");
const orgAccess = node("people-org-access");
const departments = node("departments-list");
for (const host of [groups, departments]) {
    Object.defineProperty(host, "innerHTML", {
        set(html) {
            host.buttons = Array.from(html.matchAll(/data-org-action="([^"]+)"/g), match => ({
                action: match[1], closest() { return this; },
                getAttribute(key) { return key === "data-org-action" ? this.action : ""; },
            }));
        },
    });
}
groups.querySelectorAll = selector => {
    assert.equal(selector, '[data-org-action]:not([data-org-action="retry"])');
    return [...groups.buttons, ...(departments.buttons || [])];
};
let manage = "false";
const window = { gbT: (key, fallback) => key === "docs-shared-readonly" ? "Solo lectura" : fallback };
const context = vm.createContext({
    window, URLSearchParams, console,
    document: { readyState: "complete", getElementById: id => nodes[id], querySelector: () => null },
    fetch: async url => {
        actions.push(url);
        const status = url.includes("/export.") ? 403 : 200;
        return {
            ok: status === 200, status,
            headers: { get: key => key === "x-people-manage" ? manage : "application/json" },
            json: async () => url.endsWith("/departments") ? [{ id: "1", name: "Sales" }] : [],
        };
    },
});
for (const name of ["people-state/01_state_helpers", "people-io", "people-org", "people-org-forms"]) {
    const filename = path.join(__dirname, "../people/modules", name + ".js");
    vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
}
const scope = window.__peopleScope;
function checkAccess(disabled) {
    for (const button of [csv, zip, ...groups.buttons, ...(departments.buttons || [])]) {
        assert.equal(button.disabled, disabled, button.action || "export");
    }
    assert.ok(!importCsv.disabled, "CSV creates XRM contacts under separate permissions");
}
(async () => {
    checkAccess(true);
    await scope.apiFetch("/api/people/directory");
    await scope.loadOrganization();
    assert.ok(departments.buttons.some(b => b.action === "edit-department"));
    checkAccess(true);
    for (const notice of [exportAccess, orgAccess]) {
        assert.equal(notice.hidden, false);
        assert.match(notice.textContent, /Solo lectura/);
    }
    actions.length = 0;
    await window.exportCsv();
    await window.exportPack();
    await groups.click({ target: groups.buttons.find(b => b.action === "department") });
    await assert.rejects(scope.apiFetch("/api/people/departments", { method: "POST" }), { status: 403 });
    assert.deepEqual(actions, []);
    await groups.click({ target: { closest: () => ({ getAttribute: () => "retry" }) } });
    assert.ok(actions.includes("/api/people/departments"));
    manage = "true";
    await scope.apiFetch("/api/people/directory");
    checkAccess(false);
    assert.ok(exportAccess.hidden && orgAccess.hidden);
    await window.exportCsv();
    assert.match(actions.at(-1), /^\/api\/people\/export\.csv/);
    checkAccess(true);
    await scope.apiFetch("/api/people/directory");
    manage = null;
    await scope.apiFetch("/api/people/directory");
    checkAccess(true);
    console.log("issue 4762 People management access: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
