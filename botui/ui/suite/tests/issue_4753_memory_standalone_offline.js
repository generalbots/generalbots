"use strict";
// Exercise the direct Memory page without shell security or translation helpers.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

async function test() {
    const calls = [];
    const controls = {
        "mem-f-content": { value: "Synthetic preference" },
        "mem-save-item": {},
        "mem-state": { classList: { toggle() {} } },
        "mem-import-run": {},
        "mem-import-file": { files: [{ text: async () => '[{"content":"Synthetic fact"}]' }] },
        "mem-import-report": { classList: { add() {}, remove() {} } }
    };
    const document = {
        cookie: "other=value; csrf_token=new.20.sig; csrf_token=old.10.sig",
        getElementById: id => controls[id],
        addEventListener() {},
        createElement: () => ({ get innerHTML() { return this.textContent; } })
    };
    const context = vm.createContext({
        window: {}, document,
        async fetch(url, options) {
            calls.push({ url, options });
            if (calls.length <= 2) {
                return { ok: false, status: 403, json: async () => { throw Error("non-JSON"); } };
            }
            return { ok: true, json: async () => ({ report: { would_create: 2, skipped: 0 } }) };
        }
    });
    for (const file of ["memory-state.js", "memory-modals.js"]) {
        vm.runInContext(fs.readFileSync(path.join(__dirname, "../memory", file), "utf8"), context);
    }
    await context.memSaveNewItem();
    assert.equal(controls["mem-state"].textContent, "Save failed: Request failed (403)");
    assert.equal(controls["mem-save-item"].disabled, false);
    assert.equal(calls[0].options.headers["X-CSRF-Token"], "new.20.sig");
    assert.equal(calls[0].options.credentials, "same-origin");

    document.cookie = "csrf_token=rotated";
    await context.runImport(true);
    assert.equal(calls[1].url, "/api/memory/import");
    assert.equal(calls[1].options.headers["X-CSRF-Token"], "rotated");
    assert.equal(JSON.parse(calls[1].options.body).dry_run, true);
    assert.equal(controls["mem-import-report"].textContent, "Import failed: Request failed (403)");
    await context.runImport(true);
    assert.match(controls["mem-import-report"].innerHTML, /Created: 2.*Skipped: 0/);

    const api = context.window.GBMemory.api;
    for (const method of ["PUT", "DELETE"]) {
        await api("/api/memory/items/1", { method });
        assert.equal(calls.at(-1).options.headers["X-CSRF-Token"], "rotated");
    }
    await api("/api/memory/items", { method: "POST", headers: { "x-csrf-token": "explicit" } });
    assert.equal(calls.at(-1).options.headers["x-csrf-token"], "explicit");
    assert.equal(calls.at(-1).options.headers["X-CSRF-Token"], undefined);
    await api("/api/memory/export");
    assert.equal(calls.at(-1).options.headers["X-CSRF-Token"], undefined);
    context.fetch = async () => ({ ok: false, status: 404, json: async () => ({}) });
    await assert.rejects(context.memApi("/api/memory/items/test", {method:"PATCH"}), /cannot change it/);
    context.window.gbT = () => "Erreur { $error }";
    assert.equal(context.memT("key", "", { error: "$&" }), "Erreur $&");
    console.log("Memory standalone writes and messages: PASS");
}

test().catch(error => { console.error(error); process.exitCode = 1; });
