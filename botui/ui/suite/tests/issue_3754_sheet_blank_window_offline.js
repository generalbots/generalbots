#!/usr/bin/env node
"use strict";

/*
 * #3754 — My Sheets showed only the catalogue read at boot, so a workbook
 * saved in this window stayed invisible until the app was closed and reopened.
 *
 * The sibling test (issue_3754_sheet_list_fresh_offline.js) pins the list/cache
 * contract for a window that already holds a real id. This one covers the path
 * every launcher click takes: the Sheets window opens with no workbook, boots
 * the sentinel `current` and used to save that literal id, writing a
 * `current.json` the catalogue hides. It runs the shipped
 * sheet/sheet-inline/01_sidebar_a.js + 01_sidebar_b.js + 02_boot.js through the
 * shared Node harness and pins:
 *   1. opening the app from the launcher asks for a real draft and binds it,
 *      so the default window is not the `current` sentinel;
 *   2. saving that draft inserts the row once (newest first) and a later list
 *      refetch keeps exactly one row with the confirmed name;
 *   3. a list already in flight before the save cannot drop the new row;
 *   4. a workbook opened while the draft call is in flight wins (bind guard);
 *   5. a failed draft call leaves the window usable and never lists the
 *      sentinel; a list containing `current` is filtered;
 *   6. a window opened from Drive does not create a draft.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3754_sheet_blank_window_offline.js
 */

var assert = require("assert");
var harness = require("./lib/sheet_sidebar_app.js");

var createApp = harness.createApp;
var settle = harness.settle;
var seed = harness.seed;
var passed = 0;

function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}

async function launcherOpensARealDraft() {
    var app = createApp();
    var sheets = app.addWindow("sheet-launcher", null, "Untitled Spreadsheet");
    var draft = app.boot(sheets);
    await settle();

    check(!!draft, "the launcher window asks the server for a draft");
    check(sheets.inst.sheetId === "current", "the sentinel holds the window until the draft answers");
    check(app.lists.length === 1, "My Sheets is read at the same time");

    app.respondDraft(0, "draft-3754", "Untitled Spreadsheet");
    await settle();

    check(sheets.inst.sheetId === "draft-3754", "the real draft id is bound before the first save");
    check(app.sandbox.__SHEET_INITIAL_ID === "draft-3754", "the global initial id follows the draft");
    check(sheets.nameInput.value === "Untitled Spreadsheet", "the draft keeps the default title");
    check(app.drafts.length === 1, "one draft per opened window");

    app.respond(0, []);
    await settle();
    check(app.cardIds(sheets).length === 0, "an unsaved draft is not listed");
    check(sheets.sidebar.querySelector(".ss-sidebar-header") !== null, "the + New header is still mounted");
}

async function aSavedDraftAppearsImmediately() {
    var app = createApp();
    var sheets = app.addWindow("sheet-launcher", null, "Untitled Spreadsheet");
    app.boot(sheets);
    await settle();
    app.respondDraft(0, "draft-3754");
    app.respond(0, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    await settle();
    check(app.cardIds(sheets).join(",") === "old-a", "the window starts with its own catalogue");

    sheets.nameInput.value = "Synthetic 3754";
    app.saveResponse = {
        ok: true,
        body: { id: "draft-3754", success: true, model_saved: true, message: "Saved", write_back: { state: "no_target" } }
    };
    var saved = await app.sandbox.saveSheet({ body: sheets.body });
    await settle();

    check(saved === true, "the draft save is acknowledged");
    check(app.saves[0].id === "draft-3754", "the save names the draft id, never the sentinel");
    check(app.cardIds(sheets)[0] === "draft-3754", "the saved workbook is the newest card immediately");
    check(app.cardIds(sheets).filter(function (id) { return id === "draft-3754"; }).length === 1,
        "the saved workbook appears exactly once");
    check(app.cardNames(sheets)[0] === "Synthetic 3754", "the card carries the confirmed display name");

    app.sandbox.loadSidebar({ body: sheets.body });
    check(app.cardIds(sheets)[0] === "draft-3754", "the optimistic row survives while the refetch is pending");
    app.respond(1, [
        seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" }),
        seed({ id: "draft-3754", name: "Synthetic 3754", updated_at: "2020-01-01T00:00:00Z" })
    ]);
    await settle();
    check(app.cardIds(sheets)[0] === "draft-3754", "the refetched list keeps the newest row first");
    check(app.cardIds(sheets).filter(function (id) { return id === "draft-3754"; }).length === 1,
        "the refetched list does not duplicate the saved workbook");
}

async function aStaleListCannotDropTheSavedDraft() {
    var app = createApp();
    var sheets = app.addWindow("sheet-launcher", null, "Untitled Spreadsheet");
    app.boot(sheets);
    await settle();
    app.respondDraft(0, "draft-3754");
    app.respond(0, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    await settle();

    // This list request starts before the save and answers with the pre-save
    // catalogue. The acknowledged save must win.
    app.sandbox.loadSidebar({ body: sheets.body });
    sheets.nameInput.value = "Synthetic 3754";
    await app.sandbox.saveSheet({ body: sheets.body });
    await settle();
    check(app.cardIds(sheets).indexOf("draft-3754") >= 0, "the save inserts the row before the stale list answers");

    app.respond(1, [seed({ id: "old-a", name: "Budget", updated_at: "2026-01-01T00:00:00Z" })]);
    await settle();
    check(app.cardIds(sheets)[0] === "draft-3754", "the stale list cannot displace the saved row");
    check(app.cardIds(sheets).filter(function (id) { return id === "draft-3754"; }).length === 1,
        "the stale list cannot duplicate the saved row");
    check(app.cardIds(sheets).indexOf("old-a") >= 0, "the rest of the catalogue remains available");
}

async function aLateOpenedWorkbookWinsOverTheDraft() {
    var app = createApp();
    var sheets = app.addWindow("sheet-launcher", null, "Untitled Spreadsheet");
    app.boot(sheets);
    await settle();
    app.respond(0, []);
    await settle();

    // loadSheet (deep link / list click) binds its target synchronously before
    // its read resolves; the draft reply must not steal that window.
    app.sandbox.SheetDefaults.bindSheet(sheets.inst, "real-b", null);
    app.sandbox.__SHEET_INITIAL_ID = "real-b";
    app.respondDraft(0, "draft-3754");
    await settle();

    check(sheets.inst.sheetId === "real-b", "the workbook opened while the draft was in flight stays bound");
    check(app.cardIds(sheets).indexOf("draft-3754") === -1, "the abandoned draft is not listed");
}

async function aFailedDraftKeepsTheWindowUsable() {
    var app = createApp();
    var sheets = app.addWindow("sheet-launcher", null, "Untitled Spreadsheet");
    app.boot(sheets);
    await settle();
    // The boot catch logs the refusal; that is the behaviour under test.
    var loud = app.sandbox.console;
    app.sandbox.console = { log: console.log, warn: function () {}, error: function () {}, debug: function () {} };
    app.failDraft(0);
    await settle();
    app.sandbox.console = loud;

    check(sheets.inst.sheetId === "current", "a failed draft leaves the scratch window intact");
    app.respond(0, [
        seed({ id: "current", name: "Ghost scratch", updated_at: "2026-12-15T10:00:01Z" }),
        seed({ id: "old-a", name: "Budget", updated_at: "2026-12-15T10:00:02Z" })
    ]);
    await settle();
    check(app.cardIds(sheets).join(",") === "old-a", "the catalogue never lists the current sentinel");
    check(sheets.sidebar.querySelector(".ss-sidebar-header") !== null, "the sidebar still renders after a failed draft");
}

async function anExistingWorkbookDoesNotAskForADraft() {
    var app = createApp();
    var sheets = app.addWindow("sheet-file", null, "Budget");
    // A window opened from Drive arrives with its workbook already resolved.
    app.dataMap["sheet-file"] = {
        loadedSheet: { id: "real-a", name: "Budget", worksheets: [{ name: "Sheet1", data: {} }] }
    };
    app.boot(sheets);
    await settle();

    check(app.drafts.length === 0, "opening an existing workbook does not create a draft");
    check(sheets.inst.sheetId === "real-a", "the opened workbook stays bound");
    check(sheets.nameInput.value === "Budget", "the opened workbook keeps its title");
}

(async function main() {
    await launcherOpensARealDraft();
    console.log("[PASS] launcher opens a real draft; unsaved draft is not listed");
    await aSavedDraftAppearsImmediately();
    console.log("[PASS] save from the draft inserts the row once; refetch keeps it");
    await aStaleListCannotDropTheSavedDraft();
    console.log("[PASS] a list in flight before the save cannot drop the saved row");
    await aLateOpenedWorkbookWinsOverTheDraft();
    console.log("[PASS] a workbook opened during the draft call wins the window");
    await aFailedDraftKeepsTheWindowUsable();
    console.log("[PASS] a failed draft keeps the window usable and never lists the sentinel");
    await anExistingWorkbookDoesNotAskForADraft();
    console.log("[PASS] an existing workbook does not create a draft");
    console.log("\n" + passed + " checks passed, 0 failed");
})().catch(function (error) {
    console.error("[FAIL] " + (error && error.stack ? error.stack : error));
    process.exitCode = 1;
});
