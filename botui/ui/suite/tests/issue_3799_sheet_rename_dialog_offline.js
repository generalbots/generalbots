#!/usr/bin/env node
"use strict";

/*
 * #3799 — Renaming a worksheet was a one-line prompt. It now opens the shared
 * Office task dialog: the worksheet and spreadsheet are named, the field is
 * labelled, validation is announced next to it, the primary action is disabled
 * while saving, and Entered values survive a failure.
 *
 *   1. the form names the worksheet and spreadsheet, prefills and focuses;
 *   2. blank, duplicate and over-long names are refused before any request;
 *   3. a valid name writes exactly once and marks the dialog aria-busy;
 *   4. HTTP and offline failures keep the dialog, the typed name and the old
 *      name, and the primary is usable again;
 *   5. switching worksheet keeps the captured worksheet, not the visible one.
 *
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3799_sheet_rename_dialog_offline.js
 */

const assert = require("assert").strict;
const path = require("path");
const { boot, settle } = require(path.join(__dirname, "lib/issue_3799_sheet_task_fixture.js"));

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
    await step("rename names the worksheet and spreadsheet, prefills and focuses the field", async () => {
        const env = boot();
        const pending = env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        assert(env.dialog(), "the rename form did not open the shared task dialog");
        assert.equal(env.heading(), "Rename worksheet");
        const description = env.description();
        assert(description.indexOf("Alpha") >= 0, "the form does not name the worksheet");
        assert(description.indexOf("Budget") >= 0, "the form does not name the spreadsheet");
        assert(description.indexOf("cells, notes and formatting stay") >= 0,
            "the form does not state what is preserved");
        assert.equal(env.field().label.textContent, "Worksheet name");
        assert.equal(env.field().input.value, "Alpha", "the field was not prefilled");
        assert.equal(env.field().input.required, true);
        assert(env.dialog().textContent.indexOf("Up to 31 characters") >= 0, "the hint is missing");
        assert.equal(env.primary().textContent, "Rename");
        assert.equal(env.cancel().textContent, "Cancel");
        assert.equal(env.document.activeElement, env.field().input, "focus did not start on the name field");
        assert.equal(env.renames.length, 0, "opening the form sent a rename");
        env.primary().click();
        assert.equal(await pending, undefined);
        assert.equal(env.dialog(), null, "an unchanged name kept the dialog open");
        assert.equal(env.renames.length, 0, "an unchanged name sent a rename");
        assert.equal(env.effects.prompts, 0, "the generic prompt was used while the task shell was loaded");
    });

    await step("blank, duplicate and over-long names are refused before any request", async () => {
        const env = boot();
        const pending = env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        const input = env.field().input;
        input.value = "   ";
        env.primary().click();
        await settle();
        assert(env.dialog(), "a blank name closed the dialog");
        assert.equal(env.field().error.textContent, "Enter a name for the worksheet.");
        assert.equal(env.field().error.hidden, false);
        assert.equal(input.getAttribute("aria-invalid"), "true");
        assert.equal(env.status().hidden, false);
        assert.equal(env.renames.length, 0, "a blank name sent a rename");

        input.value = "Beta";
        input.dispatchEvent({ type: "input", target: input });
        env.primary().click();
        await settle();
        assert(env.dialog(), "a duplicate name closed the dialog");
        assert(env.field().error.textContent.indexOf("Beta") >= 0, "the duplicate message does not name the conflict");
        assert(env.field().error.textContent.indexOf("already exists") >= 0);
        assert.equal(env.renames.length, 0, "a duplicate name sent a rename");

        input.value = "x".repeat(32);
        input.dispatchEvent({ type: "input", target: input });
        env.primary().click();
        await settle();
        assert.equal(env.field().error.textContent, "Use 31 characters or fewer.");
        assert.equal(env.renames.length, 0, "an over-long name sent a rename");
        assert.equal(env.state.worksheets[0].name, "Alpha");

        input.value = " Gamma ";
        input.dispatchEvent({ type: "input", target: input });
        env.primary().click();
        await settle();
        assert.equal(env.renames.length, 1, "a valid name did not send exactly one rename");
        assert.equal(env.renames[0].name, "Gamma", "the entered name was not trimmed");
        assert.equal(env.renames[0].index, 0);
        assert.equal(env.renames[0].instance, env.sheet, "the rename did not capture the originating workbook");
        assert.equal(env.dialog().getAttribute("aria-busy"), "true", "the busy state is not reported");
        assert.equal(env.primary().disabled, true, "the primary action accepts a duplicate submit");
        assert.equal(env.cancel().disabled, true, "Cancel is active while the rename is saving");
        env.resolveRename({ ok: true, status: 200 });
        assert.equal(await pending, undefined);
        await settle();
        assert.equal(env.dialog(), null);
        assert.equal(env.state.worksheets[0].name, "Gamma", "the successful rename was not applied");
        assert(env.tabLabels().indexOf("Gamma") >= 0, "the tab label was not refreshed");
    });

    await step("an HTTP failure keeps the dialog, the typed name and the old name", async () => {
        const env = boot();
        const pending = env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        env.field().input.value = "Delta";
        env.primary().click();
        await settle();
        env.resolveRename({ ok: false, status: 500, error: "storage unavailable" });
        await settle();
        assert(env.dialog(), "a failed rename closed the dialog and lost the typed name");
        assert.equal(env.status().textContent, "The worksheet could not be renamed. Try again.");
        assert.equal(env.field().input.value, "Delta", "the typed name was not kept");
        assert.equal(env.primary().disabled, false, "the retry button stayed disabled");
        assert.equal(env.primary().textContent, "Rename");
        assert.equal(env.state.worksheets[0].name, "Alpha", "a failed rename changed the worksheet");
        assert.equal(env.effects.alerts, 0, "the failure was reported outside the dialog");
        env.cancel().click();
        assert.equal(await pending, undefined);
        assert.equal(env.renames.length, 1);
    });

    await step("an offline failure names the offline state and a retry succeeds", async () => {
        const env = boot();
        const pending = env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        env.field().input.value = "Epsilon";
        env.primary().click();
        await settle();
        env.resolveRename({ ok: false, offline: true, status: 0 });
        await settle();
        assert.equal(env.status().textContent, "You are offline. The worksheet was not renamed.");
        env.primary().click();
        await settle();
        assert.equal(env.renames.length, 2, "the retry did not send a rename");
        env.resolveRename({ ok: true, status: 200 });
        assert.equal(await pending, undefined);
        await settle();
        assert.equal(env.state.worksheets[0].name, "Epsilon");
    });

    await step("switching worksheet keeps the captured worksheet, not the visible one", async () => {
        const env = boot();
        const pending = env.sandbox.SheetTabs.renameWorksheet(0);
        await settle();
        env.field().input.value = "Zeta";
        env.setActive(1);
        env.primary().click();
        await settle();
        assert.equal(env.renames.length, 1, "the rename was dropped or duplicated after switching");
        assert.equal(env.renames[0].index, 0, "the rename crossed into the visible worksheet");
        assert.equal(env.renames[0].instance, env.sheet, "the rename lost its originating workbook");
        env.resolveRename({ ok: true, status: 200 });
        assert.equal(await pending, undefined);
        await settle();
        assert.equal(env.state.worksheets[0].name, "Zeta", "the captured worksheet was not renamed");
        assert.equal(env.state.worksheets[1].name, "Beta", "the visible worksheet was renamed");
    });

    console.log("\n" + passed + " passed, " + failed + " failed");
    process.exit(failed ? 1 : 0);
})();
