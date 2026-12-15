#!/usr/bin/env node
"use strict";

/*
 * #3830 — a phone tap on the Insert link / Insert image form landed in the
 * message. The composer is a native modal `<dialog>` in the browser top layer;
 * a GBModal prompt appended to <body> could never paint above it or receive
 * the tap, and raising z-index cannot change that.
 *
 * This regression runs the shipped insert modules in the tiny top-layer world
 * at 320x568 and 390x844. The centre of the address field and of both actions
 * must resolve to that control, not `#compose-body`, for both the link and the
 * image dialog, while the message stays untouched until Insert is confirmed.
 *
 * Run: node botui/ui/suite/tests/issue_3830_mail_insert_hit_offline.js
 */
const assert = require("assert").strict;
const { makeWorld, read, hitTest } = require("./issue_3830_insert_world");

const TOKENS = "botui/ui/suite/identity/tokens.css";
const FORM = "botui/ui/suite/mail/modules/02f_insert_dialog_form.js";
const MODULE = "botui/ui/suite/mail/modules/02e_insert_dialog.js";

function main() {
    const css = read(FORM);
    assert(/\.mail-insert-layer\{[^}]*position:fixed/.test(css) &&
        /\.mail-insert-layer\{[^}]*inset:0/.test(css),
        "the shipped layer is a fixed overlay over the composer");
    assert(/\.mail-insert-layer\{[^}]*z-index:var\(--z-overlay\)/.test(css),
        "the layer declares its own top-layer stacking order");
    assert(/\.mail-insert-field :is\(input\)\{[^}]*min-block-size:44px/.test(css),
        "the address fields are 44px tall");
    assert(/\.mail-insert-actions button\{[^}]*min-block-size:44px/.test(css) &&
        /\.mail-insert-actions button\{[^}]*min-inline-size:44px/.test(css),
        "Insert and Cancel are 44px targets");
    assert(/--z-overlay:\s*1600/.test(read(TOKENS)),
        "the layer ordering token resolves above the composer content");

    const module = read(MODULE);
    assert(module.indexOf("GBModal.prompt") < 0, "the insert module never uses GBModal.prompt");
    assert(module.indexOf("window.prompt") < 0, "the insert module never uses window.prompt");
    assert(/ownerDialog\(/.test(module),
        "the host dialog is resolved from the editor, not only one fixed id");

    for (const [width, height] of [[320, 568], [390, 844]]) {
        for (const kind of ["link", "image"]) {
            makeWorld(width, height, kind);
            console.log(`[PASS] ${width}x${height} ${kind}: field and actions win the overlapping hit test`);
        }
    }

    // Negative control: the old body-hosted prompt could not beat the top
    // layer. Reparenting the same form to <body> must lose the hit and focus.
    const broken = makeWorld(390, 844, "link");
    broken.doc.body.appendChild(broken.layer);
    assert.strictEqual(broken.layer.parentNode, broken.doc.body,
        "the control form is hosted outside the composer");
    assert.strictEqual(hitTest(broken.doc, broken.urlPoint.x, broken.urlPoint.y),
        broken.composeBody, "a body-hosted form loses the hit to #compose-body");
    broken.doc.activeElement = broken.composeBody;
    broken.urlInput.focus();
    assert.strictEqual(broken.doc.activeElement, broken.composeBody,
        "a body-hosted field cannot take focus through the modal");
    console.log("[PASS] negative control: a body-hosted prompt loses the hit and focus");

    console.log("\nAll #3830 hit-test regressions passed.");
}

try {
    main();
} catch (error) {
    console.log("[FAIL] " + (error && error.message ? error.message : error));
    process.exit(1);
}
