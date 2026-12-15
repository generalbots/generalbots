#!/usr/bin/env node
"use strict";

/*
 * #3794 — Rename worksheet / Add note opened an input and threw before submit:
 * GBModal.prompt resolves a Promise, the old handlers called .trim() on it, and
 * the note adapter treated HTTP failures as success. This regression drives the
 * shipped tab renderer, notes module and modal over the shared mini-DOM through
 * rename (cancel/Escape, blank/duplicate, HTTP failure + retry), note (add/edit/
 * clear, 500/offline, blank, worksheet switch) and the rename API adapter.
 *
 * Fixture: botui/ui/suite/tests/lib/issue_3794_fixture.js
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3794_sheet_rename_note_dialogs_offline.js
 */

const assert = require("assert").strict;
const {
    boot, rename, noteAction, openRenameApi, settle, response,
} = require("./lib/issue_3794_fixture.js");

let passed = 0;
let failed = 0;

function record(label, ok, detail) {
    if (ok) {
        passed += 1;
        console.log("PASS " + label);
    } else {
        failed += 1;
        console.error("FAIL " + label + (detail ? " — " + detail : ""));
    }
}

async function step(label, fn) {
    try {
        await fn();
        record(label, true);
    } catch (error) {
        record(label, false, error && (error.message || String(error)));
    }
}

(async function run() {
    await step("rename opens once, prefilled, and applies exactly once", async () => {
        const env = boot();
        env.openTab(0);
        await settle();
        const open = env.dialog("prompt");
        assert.ok(open, "double-clicking the tab opened no prompt");
        assert.equal(env.input().value, "Alpha", "the prompt was not prefilled with the current name");
        assert.match(open.textContent, /Rename worksheet/, "the prompt has no rename title");
        assert.equal(env.renames.length, 0, "opening the prompt sent a rename");
        env.accept();
        await settle();
        assert.equal(env.renames.length, 0, "accepting the unchanged name sent a rename");
        // GBModal returns the trimmed value; an unchanged name is a no-op.
        await rename(env, " Gamma ");
        assert.equal(env.renames.length, 1, "accepting a new name did not send exactly one rename");
        assert.deepEqual([env.renames[0].index, env.renames[0].name, env.renames[0].instance],
            [0, "Gamma", env.sheet], "the rename did not target the originating worksheet");
        assert.equal(env.state.worksheets[0].name, "Alpha", "the tab changed before the response");
        env.resolveRename({ ok: true, status: 200 });
        await settle();
        assert.equal(env.state.worksheets[0].name, "Gamma", "the successful rename was not applied");
        assert.equal(env.tabLabel(0).textContent, "Gamma", "the tab label was not refreshed");
        env.openTab(0);
        await settle();
        assert.equal(env.input().value, "Gamma", "the reopened prompt did not show the new name");
        env.cancelDialog();
        await settle();
        assert.equal(env.renames.length, 1, "Cancel sent another rename");
    });

    await step("rename cancel and Escape leave the name and request count untouched", async () => {
        const env = boot();
        env.openTab(0);
        await settle();
        env.cancelDialog();
        await settle();
        assert.equal(env.renames.length, 0, "Cancel sent a rename");
        assert.equal(env.state.worksheets[0].name, "Alpha", "Cancel changed the name");
        env.openTab(0);
        await settle();
        env.escape();
        await settle();
        assert.equal(env.renames.length, 0, "Escape sent a rename");
        assert.equal(env.state.worksheets[0].name, "Alpha", "Escape changed the name");
        assert.equal(env.dialog("prompt"), null, "Escape left the prompt open");
    });

    await step("blank and duplicate names are rejected before any request", async () => {
        const env = boot();
        env.openTab(0);
        await settle();
        env.input().value = "   ";
        env.accept();
        await settle();
        assert.equal(env.renames.length, 0, "a blank name sent a rename");
        assert.equal(env.state.worksheets[0].name, "Alpha", "a blank name changed the worksheet");
        // GBModal resolves null for a blank field, which the handler treats as
        // a cancelled dialog; nothing is written either way.
        assert.equal(env.dialog("prompt"), null, "the blank prompt stayed open");
        await rename(env, "Beta");
        assert.equal(env.renames.length, 0, "a duplicate name sent a rename");
        const alert = env.dialog("alert");
        assert.ok(alert, "a duplicate name was rejected without a message");
        assert.match(alert.textContent, /already exists/, "the duplicate message does not name the conflict");
        env.accept("alert");
        await settle();
        assert.equal(env.state.worksheets[0].name, "Alpha", "a rejected name changed the worksheet");

        // Native fallback still works and is validated the same way.
        env.sandbox.GBModal = null;
        env.native.answers = ["", "Delta"];
        env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        assert.equal(env.renames.length, 0, "the native fallback wrote a blank name");
        assert.ok(env.native.alerts.length, "the native fallback rejected a blank name silently");
        const pending = env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        assert.equal(env.renames.length, 1, "the native fallback did not apply the valid name");
        assert.equal(env.renames[0].name, "Delta", "the native fallback wrote the wrong name");
        assert.equal(env.native.prompts.length, 2, "the native prompt did not receive both answers");
        env.resolveRename({ ok: true, status: 200 });
        await pending;
        await settle();
    });

    await step("an HTTP failure keeps the old name and a retry succeeds", async () => {
        const env = boot();
        await rename(env, "Gamma");
        assert.equal(env.renames.length, 1, "accept sent no rename");
        env.resolveRename({ ok: false, status: 500, error: "rename failed" });
        await settle();
        assert.equal(env.state.worksheets[0].name, "Alpha", "a failed rename changed the name");
        assert.equal(env.tabLabel(0).textContent, "Alpha", "a failed rename refreshed the label");
        const alert = env.dialog("alert");
        assert.ok(alert, "a failed rename reported nothing");
        assert.match(alert.textContent, /could not be renamed/, "the failure message does not explain the state");
        env.accept("alert");
        await settle();
        await rename(env, "Gamma");
        assert.equal(env.renames.length, 2, "the retry sent no rename");
        env.resolveRename({ ok: true, status: 200 });
        await settle();
        assert.equal(env.state.worksheets[0].name, "Gamma", "the retry did not apply");
    });

    await step("Add note opens populated and persists to grid and worksheet data", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x" });
        env.state.worksheets[0].data["0,0"] = { value: "x" };
        env.noteButton(0, 0, "Add note…").click();
        await settle();
        const open = env.dialog("prompt");
        assert.ok(open, "Add note opened no prompt");
        assert.equal(env.input().value, "", "the note prompt was not populated from the empty cell");
        assert.match(open.textContent, /Note on A1/, "the note prompt does not name the cell");
        assert.equal(env.noteRequests.length, 0, "opening the note prompt sent a request");
        env.input().value = " Note ";
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 1, "accepting the note did not send exactly one request");
        const sent = env.noteRequests[0].body;
        assert.deepEqual([sent.sheet_id, sent.worksheet_index, sent.row, sent.col, sent.note],
            ["wb-3794", 0, 0, 0, "Note"], "the request did not carry the captured cell and trimmed text");
        assert.equal(env.grid.cells.get("0,0").note, undefined, "the note appeared before the write succeeded");
        env.resolveNote(response(true, 200));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Note", "the successful note was not applied to A1");
        assert.equal(env.grid.cells.get("0,0").has_comment, true, "A1 has no comment marker");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Note", "the note was not kept on the worksheet");
        assert.equal(env.renders() > 0, true, "the grid was not re-rendered");
        env.noteButton(0, 0, "Edit note…").click();
        await settle();
        assert.equal(env.input().value, "Note", "the note prompt was not populated from the saved note");
        env.cancelDialog();
        await settle();
        assert.equal(env.noteRequests.length, 1, "Cancel sent another note");
    });

    await step("HTTP 500 and offline note writes preserve the previous note", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x", note: "Old", has_comment: true });
        env.state.worksheets[0].data["0,0"] = { value: "x", note: "Old", has_comment: true };
        await noteAction(env, "Edit note…", "Draft");
        env.resolveNote(response(false, 500, "note write failed"));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Old", "an HTTP failure overwrote the local note");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Old", "an HTTP failure overwrote the worksheet note");
        assert.ok(env.dialog("alert"), "an HTTP note failure reported nothing");
        env.accept("alert");
        await settle();

        await noteAction(env, "Edit note…", "Draft");
        env.resolveNote(Promise.reject(new Error("offline")));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Old", "an offline note overwrote the local note");
        const alert = env.dialog("alert");
        assert.ok(alert, "an offline note failure reported nothing");
        assert.match(alert.textContent, /offline/i, "the offline message was not specific");
        env.accept("alert");
        await settle();

        env.noteButton(0, 0, "Clear note").click();
        await settle();
        assert.equal(env.noteRequests.length, 3, "Clear note did not send one request");
        env.resolveNote(response(false, 500, "clear failed"));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, "Old", "a failed clear removed the local note");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Old", "a failed clear removed the worksheet note");
        env.accept("alert");
        await settle();
    });

    await step("blank note is rejected and worksheet switches cannot cross windows", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x" });
        env.noteButton(0, 0, "Add note…").click();
        await settle();
        env.input().value = "   ";
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 0, "a blank note sent a request");
        assert.equal(env.grid.cells.get("0,0").note, undefined, "a blank note changed the cell");

        env.noteButton(0, 0, "Add note…").click();
        await settle();
        env.input().value = "Entry";
        env.setActive(1);
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 0, "switching during entry still wrote to the old worksheet");
        assert.equal(env.grid.cells.get("0,0").note, undefined, "switching during entry changed the grid");

        env.setActive(0);
        env.noteButton(0, 0, "Add note…").click();
        await settle();
        env.input().value = "Cross";
        env.accept();
        await settle();
        assert.equal(env.noteRequests.length, 1, "the note was not sent");
        assert.equal(env.noteRequests[0].body.worksheet_index, 0, "the note captured the wrong worksheet index");
        env.setActive(1);
        env.resolveNote(response(true, 200));
        await settle();
        assert.equal(env.grid.cells.get("0,0").note, undefined, "a switched-away save changed the visible grid");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Cross", "the save did not reach the captured worksheet");
        assert.equal(env.state.worksheets[1].data["0,0"], undefined, "the save crossed into the other worksheet");
    });

    await step("the rename adapter distinguishes success, HTTP errors and offline", async () => {
        let reply = {
            ok: false,
            status: 503,
            text: () => Promise.resolve('{"error":"storage unavailable"}'),
        };
        const { api, sandbox } = openRenameApi(() => reply);

        const failure = await api.renameWorksheet(0, "Gamma", { sheetId: "wb-3794" });
        assert.deepEqual([failure.ok, failure.status, failure.error],
            [false, 503, "storage unavailable"], "an HTTP error did not preserve its status and server reason");
        reply = { ok: true, status: 200, text: () => Promise.resolve('{"success":true}') };
        const success = await api.renameWorksheet(0, "Gamma", { sheetId: "wb-3794" });
        assert.deepEqual([success.ok, success.name], [true, "Gamma"], "a successful rename was not reported");

        sandbox.fetch = () => Promise.reject(new Error("offline"));
        const offline = await api.renameWorksheet(0, "Gamma", { sheetId: "wb-3794" });
        assert.deepEqual([offline.ok, offline.offline], [false, true], "an offline rename resolved as success");
    });

    console.log("\n" + passed + " passed, " + failed + " failed");
    process.exit(failed ? 1 : 0);
})();
