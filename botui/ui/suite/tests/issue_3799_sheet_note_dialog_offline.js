#!/usr/bin/env node
"use strict";

/*
 * #3799 — Adding or editing a cell note was a one-line prompt. It now opens
 * the shared Office task dialog: the cell is named, the note is a labelled
 * textarea, a blank note is refused next to the field, the write is announced
 * and a failure keeps both the previous note and the typed text.
 *
 *   1. the form names the cell, labels the field and prefills a saved note;
 *   2. a blank note is refused before any request;
 *   3. a valid note writes exactly once and updates the cell;
 *   4. a failed note keeps the old note and the typed text;
 *   5. an offline write names the offline state;
 *   6. Escape dismisses without writing.
 *
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3799_sheet_note_dialog_offline.js
 */

const assert = require("assert").strict;
const path = require("path");
const { boot, settle, response } = require(path.join(__dirname, "lib/issue_3799_sheet_task_fixture.js"));

let passed = 0;
let failed = 0;

async function step(label, fn) {
    try {
        await fn();
        passed += 1;
        console.log("PASS " + label);
    } catch (error) {
        failed += 1;
        console.error("FAIL " + label + " — " + (error && (error.message || String(error))));
    }
}

(async function main() {
    await step("note names the cell, labels the field and prefills a saved note", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x", note: "Old", has_comment: true });
        const pending = env.sandbox.SheetNotes.addNote(0, 0);
        await settle();
        assert(env.dialog(), "the note form did not open the shared task dialog");
        assert.equal(env.heading(), "Note on A1");
        const description = env.description();
        assert(description.indexOf("A1") >= 0, "the form does not name the cell");
        assert(description.indexOf("visible") >= 0, "the form does not say who can see the note");
        assert.equal(env.field().label.textContent, "Note");
        assert.equal(env.field().input.tagName, "TEXTAREA", "a note longer than one line needs a textarea");
        assert.equal(env.field().input.value, "Old", "the field was not prefilled from the saved note");
        assert(env.dialog().textContent.indexOf("Keep it short") >= 0, "the hint is missing");
        assert.equal(env.primary().textContent, "Save note");
        assert.equal(env.cancel().textContent, "Cancel");
        assert.equal(env.document.activeElement, env.field().input, "focus did not start on the note field");
        assert.equal(env.noteRequests.length, 0, "opening the form sent a request");
        assert.equal(env.effects.prompts, 0, "the generic prompt was used while the task shell was loaded");
        env.cancel().click();
        assert.equal(await pending, undefined);
        assert.equal(env.noteRequests.length, 0, "Cancel sent a note");
    });

    await step("a blank note is refused before any request", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x" });
        const pending = env.sandbox.SheetNotes.addNote(0, 0);
        await settle();
        assert.equal(env.field().input.value, "", "the note field was not populated from the empty cell");
        env.field().input.value = "   ";
        env.primary().click();
        await settle();
        assert(env.dialog(), "a blank note closed the dialog");
        assert.equal(env.field().error.textContent, "Enter a note, or use Clear note to remove it.");
        assert.equal(env.field().error.hidden, false);
        assert.equal(env.field().input.getAttribute("aria-invalid"), "true");
        assert.equal(env.status().hidden, false);
        assert.equal(env.noteRequests.length, 0, "a blank note sent a request");
        env.cancel().click();
        assert.equal(await pending, undefined);
    });

    await step("a valid note writes exactly once and updates the cell", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x" });
        const pending = env.sandbox.SheetNotes.addNote(0, 0);
        await settle();
        env.field().input.value = " Note ";
        env.field().input.dispatchEvent({ type: "input", target: env.field().input });
        env.primary().click();
        await settle();
        assert.equal(env.noteRequests.length, 1, "a valid note did not send exactly one request");
        const sent = env.noteRequests[0].body;
        assert.equal(sent.sheet_id, "wb-3799");
        assert.equal(sent.worksheet_index, 0);
        assert.equal(sent.row, 0);
        assert.equal(sent.col, 0);
        assert.equal(sent.note, "Note", "the note was not trimmed");
        assert.equal(env.dialog().getAttribute("aria-busy"), "true", "the busy state is not reported");
        assert.equal(env.primary().disabled, true, "the primary action accepts a duplicate submit");
        assert.equal(env.grid.cells.get("0,0").note, undefined, "the note appeared before the write succeeded");
        env.resolveNote(response(true, 200));
        assert.equal(await pending, undefined);
        await settle();
        assert.equal(env.dialog(), null);
        assert.equal(env.grid.cells.get("0,0").note, "Note", "the saved note did not reach the cell");
        assert.equal(env.grid.cells.get("0,0").has_comment, true, "the cell has no comment marker");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Note", "the note was not kept on the worksheet");
        assert(env.renders() > 0, "the grid was not re-rendered");
    });

    await step("a failed note keeps the previous note and the typed text", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x", note: "Old", has_comment: true });
        env.state.worksheets[0].data["0,0"] = { value: "x", note: "Old", has_comment: true };
        const pending = env.sandbox.SheetNotes.addNote(0, 0);
        await settle();
        assert.equal(env.field().input.value, "Old", "the note field was not populated from the saved note");
        env.field().input.value = "Draft";
        env.primary().click();
        await settle();
        env.resolveNote(response(false, 500, "note write failed"));
        await settle();
        assert(env.dialog(), "a failed note closed the dialog");
        assert.equal(env.status().textContent, "The note could not be saved. Try again.");
        assert.equal(env.field().input.value, "Draft", "the typed note was not kept");
        assert.equal(env.grid.cells.get("0,0").note, "Old", "a failed save overwrote the local note");
        assert.equal(env.state.worksheets[0].data["0,0"].note, "Old");
        env.cancel().click();
        assert.equal(await pending, undefined);
    });

    await step("an offline note failure is named specifically", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x" });
        const pending = env.sandbox.SheetNotes.addNote(0, 0);
        await settle();
        env.field().input.value = "Draft";
        env.primary().click();
        await settle();
        env.rejectNote(new Error("offline"));
        await settle();
        assert(env.dialog(), "an offline note failure closed the dialog");
        assert.equal(env.status().textContent, "You are offline. The note was not saved.");
        assert.equal(env.field().input.value, "Draft", "the typed note was not kept");
        env.cancel().click();
        assert.equal(await pending, undefined);
    });

    await step("Escape dismisses the note dialog without writing", async () => {
        const env = boot();
        env.grid.cells.set("0,0", { value: "x" });
        const pending = env.sandbox.SheetNotes.addNote(0, 0);
        await settle();
        env.field().input.value = "Never sent";
        env.escape();
        await settle();
        assert.equal(env.dialog(), null, "Escape left the note dialog open");
        assert.equal(await pending, undefined);
        assert.equal(env.noteRequests.length, 0, "Escape sent a note");
        assert.equal(env.grid.cells.get("0,0").note, undefined);
    });

    console.log("\n" + passed + " passed, " + failed + " failed");
    process.exit(failed ? 1 : 0);
})();
