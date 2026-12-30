#!/usr/bin/env node
"use strict";
/*
 * #4282 — offline regressions for the office toolbar usability fixes:
 *  - Mail compose formatting keeps the editor selection across real toolbar
 *    clicks (mousedown capture + remembered range);
 *  - Save Draft auto posts with a timeout and pending/disabled UI feedback,
 *    and both draft insert paths provide the NOT NULL branch_id;
 *  - Sheet formatting records a one-step undo/redo entry and restores style
 *    through /api/sheet/format;
 *  - Sheet reopen resets the per-window cell node pool;
 *  - Docs command sheet keeps aria-expanded and returns focus to its toggle.
 * Run: node botui/ui/suite/tests/issue_4282_office_toolbar_fixes_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const has = (rel, token, label) => assert.ok(read(rel).includes(token), `${label}: missing ${token}`);

// 1. Mail selection/focus preservation across toolbar clicks.
has("botui/ui/suite/mail/modules/01_compose.js", "function rememberMailFormatRange(body)", "mail format remembers range");
has("botui/ui/suite/mail/modules/01_compose.js", "function restoreMailFormatRange(body)", "mail format restores range");
has("botui/ui/suite/mail/modules/01_compose.js", "window.__gbMailFormatPointerBound", "mail toolbar pointer guard");
has("botui/ui/suite/mail/modules/01_compose.js", "#compose-modal [data-gb-command]", "mail toolbar click target");
has("botui/ui/suite/mail/modules/01_compose.js", "event.preventDefault();", "mail toolbar mousedown preserves selection");
has("botui/ui/suite/mail/modules/01_compose.js", "restoreMailFormatRange(body);selection=mailSelection();", "mail format restores selection after focus");

// 2. Save Draft prompt transport + UI feedback + branch-scoped inserts.
const server = read("botui/ui/suite/mail/modules/02d_drafts_server.js");
for (const token of [
    'fetch("/api/email/draft/auto"',
    "SAVE_TIMEOUT_MS = 12000",
    'controller.abort()',
    "timeout: !!(error && error.name === \"AbortError\")",
]) assert.ok(server.includes(token), `draft transport: missing ${token}`);
const drafts = read("botui/ui/suite/mail/modules/02b_drafts.js");
for (const token of [
    "function setSavingBusy(busy)",
    'aria-busy',
    'status(mailT("status-saving", "Saving..."), "saving")',
    "if (explicit) setSavingBusy(false)",
]) assert.ok(drafts.includes(token), `draft UI: missing ${token}`);

const draftHandler = read("botserver/crates/botemail/src/draft_handler.rs");
assert.ok(draftHandler.includes("let default_bot = state.get_default_bot.clone();"), "draft_handler resolves default bot");
assert.ok(draftHandler.includes("crate::models::workspace_ids(&mut db, &default_bot)?"), "draft_handler resolves workspace ids");
assert.ok(draftHandler.includes("attachments, branch_id)") && draftHandler.includes("VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"), "draft_handler inserts branch_id");
// #4282 regression — QueryableByName maps the column name to `ts`; both
// timestamp reads must alias so the INSERT/UPDATE answer 200 with a draft id
// instead of committing and returning "Column `ts` was not present in query".
assert.ok(draftHandler.includes("SELECT updated_at AS ts FROM email_drafts WHERE id = $1"), "draft_handler aliases updated_at to ts");
assert.ok(draftHandler.includes("SELECT created_at AS ts FROM email_drafts WHERE id = $1"), "draft_handler aliases created_at to ts");
assert.ok(!/SELECT (?:updated_at|created_at) FROM email_drafts WHERE id = \$1/.test(draftHandler), "draft_handler has no unaliased timestamp select");
const legacyDraft = read("botserver/crates/botemail/src/handlers/messages/decrypt_password.rs");
assert.ok(legacyDraft.includes("state.get_default_bot.clone()"), "save_draft resolves default bot");
assert.ok(legacyDraft.includes("crate::models::workspace_ids(&mut db_conn, &default_bot)?"), "save_draft resolves workspace ids");
assert.ok(legacyDraft.includes("attachments, branch_id)") && legacyDraft.includes("VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"), "save_draft inserts branch_id");

// 3. Sheet formatting undo/redo snapshot and format API restore.
assert.ok(read("botui/ui/suite/sheet/sheet.html").includes("/suite/sheet/js/modules-sheet-advanced/04c_undo_format.js"), "sheet loads format undo module");
const undoSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js");
for (const token of [
    'top.kind === "format"',
    'formatStep("undo", entry, undoStack)',
    'formatStep("redo", entry, redoStack)',
    "recordFormat: function (label, before, after, owner)",
]) assert.ok(undoSource.includes(token), `sheet undo: missing ${token}`);
assert.ok(read("botui/ui/suite/sheet/js/constants/04_grid_editing.js").includes('undo.recordFormat("Format", before, undo.formatSnapshot(keys))'), "formatSelectedCell records undo");
assert.ok(read("botui/ui/suite/sheet/js/constants/06_boot.js").includes('undo.recordFormat("Format", before, undo.formatSnapshot([rangeKey]))'), "formatSelectedRange records undo");

// Functional test of the text + format stacks and local/server restore.
const ctx = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite,
    setTimeout, clearTimeout,
    document: { getElementById: () => null },
    SheetCore: { colName: (i) => "ABCDEFGHIJKLMNOPQRSTUVWXYZ"[i] || "A" },
    SheetAPI: { format: (body) => { ctx.formatCalls.push(body); return Promise.resolve({ success: true }); } },
};
ctx.window = ctx;
ctx.globalThis = ctx;
ctx.formatCalls = [];
const cell = { value: "42", style: null };
const node = { style: {} };
const grid = {
    cells: new Map([["0,0", cell]]),
    instance: { windowId: "sheet", worksheetIndex: 0 },
    bodyInner: { querySelector: () => node },
    applyCellStyle: (n, data) => { if (data.style && data.style.font_weight) n.style.fontWeight = data.style.font_weight; },
    requestRange: () => {},
    lastRenderedRange: null,
};
ctx.SheetDefaults = {
    WORKSHEET_INDEX: 0,
    currentSheetId: () => "sheet-1",
    getActiveSheetInstance: () => grid.instance,
    getSheetInstance: () => grid.instance,
    SheetAPI: ctx.SheetAPI,
};
grid.instance.grid = grid;
vm.createContext(ctx);
vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js"), ctx, { filename: "04_undo.js" });
vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04c_undo_format.js"), ctx, { filename: "04c_undo_format.js" });

const before = ctx.SheetUndo.formatSnapshot(["0,0"]);
assert.strictEqual(before["0,0"].style, null);
cell.style = { font_weight: "bold", text_align: "center" };
node.style.fontWeight = "bold";
const after = ctx.SheetUndo.formatSnapshot(["0,0"]);
ctx.SheetUndo.recordFormat("Format", before, after);
assert.strictEqual(ctx.SheetUndo.canUndo(), true, "formatting is undoable");
assert.strictEqual(ctx.SheetUndo.undo(), true, "undo accepts format entry");
assert.strictEqual(ctx.formatCalls.length, 1, "undo sends one /api/sheet/format request");
assert.strictEqual(ctx.formatCalls[0].style.font_weight, "normal", "undo neutrally clears bold");
assert.strictEqual(ctx.formatCalls[0].style.text_align, "left", "undo neutrally clears centre alignment");
assert.strictEqual(grid.cells.get("0,0").style, undefined, "local model style cleared");
assert.strictEqual(node.style.fontWeight, "", "visible cell style cleared");
assert.strictEqual(ctx.SheetUndo.canRedo(), true, "undo offers redo");
assert.strictEqual(ctx.SheetUndo.redo(), true, "redo accepts format entry");
assert.strictEqual(ctx.formatCalls.length, 2, "redo sends a format request");
assert.strictEqual(ctx.formatCalls[1].style.font_weight, "bold", "redo restores bold");
assert.strictEqual(JSON.stringify(grid.cells.get("0,0").style), JSON.stringify({ font_weight: "bold", text_align: "center" }), "redo restores local style");
ctx.SheetHistoryRemote = { request: () => true };
const before2 = ctx.SheetUndo.formatSnapshot(["0,0"]);
grid.cells.get("0,0").style = { font_weight: "normal" };
ctx.SheetUndo.recordFormat("Format", before2, ctx.SheetUndo.formatSnapshot(["0,0"]));
assert.strictEqual(ctx.SheetUndo.undo(), true, "local format entry wins over remote history");
assert.strictEqual(ctx.formatCalls.length, 3, "online undo still persists the format inverse");

// 4. Sheet reopen resets the grid node pool before re-rendering.
const renderSource = read("botui/ui/suite/sheet/js/constants/03_grid_render.js");
const initStart = renderSource.indexOf("VirtualGrid.init = function (host) {");
assert.ok(initStart >= 0, "grid init present");
const initHead = renderSource.slice(initStart, initStart + 700);
assert.ok(initHead.includes("this.pool = [];") && initHead.includes("this.usedCount = 0;"), "reopen resets stale node pool");
assert.ok(initHead.includes("this.lastSuccessRange = null;") && initHead.includes("this.rangeInFlight = null;"), "reopen resets cached range state");

// 5. Docs format sheet toggle ARIA/focus contract.
const docsOverflow = read("botui/ui/suite/docs/modules/18_toolbar_overflow.js");
for (const token of [
    "function bindCommandSheet(toggle, sheet)",
    'toggle.setAttribute("aria-expanded"',
    'toggle.setAttribute("aria-controls"',
    "toggle.focus()",
    "bindCommandSheets()",
]) assert.ok(docsOverflow.includes(token), `docs command sheet: missing ${token}`);

// 6. #4282 wave2 — localization, overlay, command sheet, unique IDs, Ctrl+Z,
// retry body preservation and server-persisted Mail draft wording.
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const DOC_COMMAND_KEYS = [
    "docs-command-page-break", "docs-command-font-colour", "docs-command-highlight",
    "docs-command-alignment", "docs-command-align-justify", "docs-command-lists",
    "docs-command-bulleted-list", "docs-command-numbered-list", "docs-command-insert",
    "docs-command-insert-table", "docs-command-insert-image", "docs-command-insert-link",
    "docs-command-ai-assistant", "docs-command-page-layout", "docs-command-font-placeholder",
    "docs-command-superscript", "docs-command-subscript", "docs-command-increase-indent",
    "docs-command-decrease-indent", "docs-command-citations", "docs-command-header-footer",
    "docs-command-insert-footnote", "docs-command-insert-endnote", "docs-command-from-template",
    "docs-command-track-changes", "docs-command-present", "docs-command-clear-formatting",
];
function ftlValue(locale, key) {
    const source = read(`botlib/locales/${locale}/docs-nav.ftl`);
    const match = new RegExp("^" + key + " = (.*)$", "m").exec(source);
    return match ? match[1] : "";
}
for (const key of DOC_COMMAND_KEYS) {
    const english = ftlValue("en", key);
    assert.ok(english, `English catalog has ${key}`);
    for (const locale of LOCALES) {
        const value = ftlValue(locale, key);
        assert.ok(value, `${locale} catalog has ${key}`);
        if (locale === "pt-BR") assert.notStrictEqual(value, english, `pt-BR translates ${key}`);
    }
}
const docsMarkup = read("botui/ui/suite/docs/docs.html");
assert.ok(docsMarkup.includes("data-gb-ai=\"off\""), "docs toolbar disables field wizard anchors");
assert.ok(docsMarkup.includes('id="docsUndoBtn"') && docsMarkup.includes('id="docsRedoBtn"'),
    "docs undo/redo IDs are window-scoped");
assert.ok(!/id="undoBtn"/.test(docsMarkup) && !/id="redoBtn"/.test(docsMarkup), "docs has no shared undo IDs");
assert.ok(docsMarkup.includes('data-i18n-title="docs-command-font-colour"') &&
    docsMarkup.includes('data-i18n-title="docs-command-align-justify"'), "docs toolbar commands use locale keys");
assert.ok(read("botui/ui/suite/docs/docs-startup.css").includes(".docs-toolbar .gb-field-wizard-anchor { display: none"),
    "docs toolbar anchor overlay is suppressed");
const docsMobile = read("botui/ui/suite/docs/docs-mobile.css");
assert.ok(!/#docs-app \.gb-command-sheet-toggle \{ display: none; \}/.test(docsMobile),
    "docs command-sheet toggle is not hidden on desktop");
assert.ok(docsMobile.includes("#docs-app .docs-toolbar .gb-command-sheet:popover-open"), "desktop command sheet opens");
const sheetMarkup = read("botui/ui/suite/sheet/sheet.html");
assert.ok(sheetMarkup.includes('id="sheetUndoBtn"') && sheetMarkup.includes('id="sheetRedoBtn"'),
    "sheet undo/redo IDs are unique");
assert.ok(!/id="undoBtn"/.test(sheetMarkup) && !/id="redoBtn"/.test(sheetMarkup), "sheet has no shared undo IDs");
assert.ok(/id="boldBtn"[^>]*aria-pressed="false"/.test(sheetMarkup) &&
    /id="alignCenterBtn"[^>]*aria-pressed="false"/.test(sheetMarkup), "sheet formatting toggles expose aria-pressed");
assert.ok(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js").includes("buttonFor: undoButton"),
    "sheet undo resolves window-scoped buttons");
assert.ok(read("botui/ui/suite/sheet/js/constants/06_boot.js").includes("window.SheetFormatUndo.syncButtons"),
    "sheet format clicks sync aria-pressed");

const historySource = read("botui/ui/suite/docs/modules/11_history_server.js");
assert.ok(historySource.includes("docsWriteRequest(\"/api/docs/history\"") &&
    historySource.includes("localHistory(action)"), "Docs Ctrl+Z uses session request and local fallback");
const saveSource = read("botui/ui/suite/docs/modules/02_save.js");
const conflictSource = read("botui/ui/suite/docs/modules/02a_save_conflict.js");
assert.ok(saveSource.includes("entry.failedBody = failedBody") &&
    saveSource.includes("entry.failedBody !== undefined ? entry.failedBody : failedBody"),
    "Docs retry pins the exact failed body");
assert.ok(conflictSource.includes("docs_acl_denied") && conflictSource.includes("doc_save_read_only") &&
    conflictSource.includes("keep the failed body recoverable"), "Docs classifies generic vs ACL 403");
assert.ok(drafts.includes("serverSaved = true") && drafts.includes("mail-draft-saved"),
    "Mail preserves server-saved status wording");
assert.ok(drafts.includes("mail-draft-kept") && drafts.includes("mail-draft-offline"),
    "Mail keeps device-only wording for local/failed saves");

console.log("issue 4282 office toolbar fixes: PASS");
