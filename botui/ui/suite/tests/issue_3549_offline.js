#!/usr/bin/env node
"use strict";

/*
 * #3549 — Recycle Bin restore review and safe Empty Trash, offline contract.
 *
 * Loads the shipped helpers through a tiny DOM and pins the rest of the flow in
 * source: the original folder is readable text, same-name restores ask before
 * overwriting, Empty Trash uses the shared asynchronous dialog (Escape cancels
 * with no request), and a partial delete keeps the unresolved items visible.
 *
 * Run: node botui/ui/suite/tests/issue_3549_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

const sandbox = {
    window: {},
    document: {
        getElementById() { return null; },
        createElement(tag) {
            return {
                tagName: String(tag).toUpperCase(),
                className: "",
                textContent: "",
                hidden: false,
                children: [],
                listeners: {},
                addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
                appendChild(child) { this.children.push(child); return child; },
            };
        },
    },
    console,
    Promise,
    Object,
    Array,
    String,
    Error,
    JSON,
};
sandbox.window.document = sandbox.document;
const context = vm.createContext(sandbox);
vm.runInContext(read("recycle/modules/01_helpers.js"), context, { filename: "01_helpers.js" });

const H = sandbox.window.GBRecycleHelpers;
assert(H, "recycle helpers are exported");

/* 1. The readable secondary text is the original folder/file, not an id. */
assert.strictEqual(H.itemName({ original_path: "/reports/2026/q4.pdf", path: "/trash/a" }), "q4.pdf");
assert.strictEqual(H.itemName({ path: "/photos/me.png" }), "me.png");
assert.strictEqual(H.itemName({ original_path: "/reports/" }), "reports");
assert.strictEqual(H.itemName({}), "");

/* 2. Missing/denied preview never blocks: the item keeps its own destination. */
const recycle = read("recycle/recycle.js");
assert(/preview \? preview\.destination : item\.original_path \|\| item\.path/.test(recycle),
    "the restore destination falls back to the item's original path");
assert(/recycle-restore-to/.test(recycle) && /node\.title = preview\.destination/.test(recycle),
    "the destination is readable text with a title");
assert(/recycle-restore-conflict-badge/.test(recycle), "a conflict is marked before the action");

/* 3. Same filename from two folders: the dialog names the actual target and the
 *    conflict copy says what is replaced; nothing is silently overwritten. */
assert(/recycle-restore-conflict-folder/.test(recycle) && /recycle-restore-conflict"/.test(recycle));
assert(/will replace/.test(recycle), "the conflict copy explains the replacement");
assert(/if \(ok\) doRestore\(id, button\)/.test(recycle),
    "the restore request only runs after confirmation");

/* 4. Empty Trash is separate from Restore and uses the shared async dialog. */
assert(/function restore\(/.test(recycle) && /function empty\(/.test(recycle) &&
    /function runEmpty\(/.test(recycle), "restore and empty are distinct operations");
assert(!/window\.confirm\(/.test(recycle) && !/\bconfirm\(message\)/.test(recycle),
    "no blocking native confirm remains");
assert(/confirmDialog\(question\)\.then\(function \(ok\)/.test(recycle),
    "Empty Trash awaits the shared dialog");

/* 5. The helper is fail-closed when the themed dialog cannot open: cancel,
 *    report, and never fall back to window.confirm. */
assert(!/window\.confirm/.test(read("recycle/modules/01_helpers.js")));

(async function () {
    const denied = await H.confirmDialog("Empty trash?");
    assert.strictEqual(denied, false, "without GBModal the answer is 'no'");

    sandbox.window.GBModal = {
        confirm(message, title, onYes, onNo) { this.message = message; this.onNo = onNo; },
    };
    const pending = H.confirmDialog("Empty trash?");
    sandbox.window.GBModal.onNo();
    assert.strictEqual(await pending, false, "Escape/cancel resolves false and sends nothing");

    console.log("issue_3549_offline: all checks passed (readable destination, conflict review, safe empty)");
})().catch((error) => { console.error(error); process.exit(1); });

/* 6. Escape closes the shared dialog before any request is issued. */
const modal = read("js/gb-modal.js");
assert(/event\.key === "Escape"/.test(modal) && /cancel\(dialog\)/.test(modal),
    "gb-modal cancels on Escape");
assert(!/empty-cancelled/.test(modal), "the dialog itself does not call the API");

/* 7. A partial empty keeps unresolved items and offers retry; the countdown is
 *    cancellable without deleting anything. */
assert(/currentItems = currentItems\.filter\(function \(item\) \{\s*return failedSet\[item\.id\]/.test(recycle),
    "failed items stay in the list");
assert(/recycle-empty-retry/.test(recycle) && /runEmpty\(failures\.slice\(\)\)/.test(recycle));
assert(/recycle-empty-countdown/.test(recycle) && /recycle-empty-cancelled/.test(recycle),
    "the countdown states that nothing was deleted and can be cancelled");
assert(/function cancelEmpty\(/.test(recycle) && /clearPending\(\)/.test(recycle));
assert(/recycle-empty-done/.test(recycle) && /toast\("recycle-empty-done"/.test(recycle),
    "the real result is confirmed after the operation");
assert(/load\(\);\s*return;/.test(recycle), "the list reloads after a partial result");

/* 8. Touch/desktop: the restore action is a real button, not a hover-only row. */
const html = read("recycle/recycle.html");
assert(/class="recycle-restore"/.test(recycle) && /type="button"/.test(recycle));
assert(/id="recycleEmpty"/.test(html) && /id="recycleRefresh"/.test(html));

