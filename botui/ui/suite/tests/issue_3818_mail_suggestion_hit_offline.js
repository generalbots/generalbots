#!/usr/bin/env node
"use strict";

/*
 * #3818 — a phone tap on a Mail address suggestion hit the composer beneath.
 *
 * A modal <dialog> lives in the browser top layer, so a suggestion panel owned
 * by <body> can never paint above it or receive its tap. This regression runs
 * the shipped module in the phone world of issue_3818_mail_suggest_world.js and
 * covers every acceptance case: To at 320x568 and 390x844, the Cc field, one /
 * ten / no results, a late response, and a rotation or keyboard resize while
 * the list is open. A centre tap on a row must select exactly one address,
 * clear the query, and never reach the control underneath.
 *
 * Run: node botui/ui/suite/tests/issue_3818_mail_suggestion_hit_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const {
    DATA, ROW, makeWorld, layout, measure, type, answer, tick, flushTimers,
    centre, hitTest, panelDisplay, fire, tap,
} = require("./issue_3818_mail_suggest_world.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/mail/modules/06_recipient_suggest.js";
const CSS = "botui/ui/suite/mail/mail/09_recipients.css";
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

async function caseTo(width, height) {
    const world = makeWorld(width, height);
    type(world, world.to, "an");
    const opened = await answer(world, DATA.to);
    assert(opened.url.indexOf("field=to") > 0, `${width}px: To asks with field=to`);
    assert.strictEqual(opened.rows.length, 2, `${width}px: two suggestions render`);
    assert.strictEqual(opened.panel.parentNode, world.dialog,
        `${width}px: the list belongs to the composer dialog`);
    assert(opened.panel.style.zIndex && Number(opened.panel.style.zIndex) > 1000,
        `${width}px: the list declares its own stacking order`);
    assert.strictEqual(opened.panel.style.pointerEvents, "auto",
        `${width}px: the list receives pointer events`);

    const frame = world.dialog.getBoundingClientRect();
    const panelRect = opened.panel.getBoundingClientRect();
    assert(panelRect.left >= frame.left && panelRect.right <= frame.right,
        `${width}px: the list is clamped inside the composer frame`);
    assert(opened.rows[0]._rect.top >= 250 && opened.rows[0]._rect.left >= 26,
        `${width}px: the row keeps the reported phone geometry`);
    assert.strictEqual(world.to.getAttribute("aria-expanded"), "true",
        `${width}px: the combobox is expanded`);

    const row = opened.rows[0];
    const point = centre(row._rect);
    assert(point.x >= world.status._rect.left && point.x <= world.status._rect.right &&
        point.y >= world.status._rect.top && point.y <= world.status._rect.bottom,
        `${width}px: the tap point overlaps the composer status control`);
    assert.strictEqual(hitTest(world.doc, point.x, point.y), row,
        `${width}px: the overlapping hit test resolves to the suggestion row`);
    assert.notStrictEqual(hitTest(world.doc, point.x, point.y), world.status,
        `${width}px: the hit is not #compose-recipient-status`);

    const bodyFocus = world.body.focusCount || 0;
    const statusFocus = world.status.focusCount || 0;
    const events = tap(world.doc, point.x, point.y);
    events.forEach((entry) => {
        assert(entry.target === row || opened.panel.contains(entry.target),
            `${width}px: the ${entry.type} of the tap stayed on the list`);
    });
    assert.strictEqual(world.selected.length, 1, `${width}px: one address is selected`);
    assert.strictEqual(world.selected[0].email, "ana@x.com", `${width}px: the tapped address wins`);
    assert.strictEqual(world.to.value, "", `${width}px: the query is cleared after the pick`);
    assert(/1 recipients selected/.test(world.status.textContent),
        `${width}px: the polite status region announces the selection`);
    assert.strictEqual(world.body.focusCount || 0, bodyFocus,
        `${width}px: the composer body beneath is never focused`);
    assert.strictEqual(world.status.focusCount || 0, statusFocus,
        `${width}px: the status control beneath is never focused`);
    assert.strictEqual(world.doc.activeElement, world.to,
        `${width}px: focus returns to the recipient field`);

    flushTimers(world.sandbox);
    assert.strictEqual(panelDisplay(world), "none", `${width}px: the list closes after selection`);
    assert.strictEqual(world.to.getAttribute("aria-expanded"), "false",
        `${width}px: the combobox collapses after selection`);
    return world;
}

async function caseCc() {
    const world = makeWorld(390, 844);
    type(world, world.cc, "car");
    const opened = await answer(world, DATA.cc);
    assert(opened.url.indexOf("field=cc") > 0, "Cc asks with field=cc");
    assert.strictEqual(opened.rows.length, 1, "the Cc answer renders one row");
    assert.strictEqual(opened.panel.parentNode, world.dialog, "the Cc list belongs to the dialog");
    assert(opened.rows[0]._rect.top >= world.cc._rect.bottom,
        "the Cc list opens below its own field, not the To field");
    assert.strictEqual(world.cc.getAttribute("aria-expanded"), "true",
        "the Cc field is the expanded combobox");

    const row = opened.rows[0];
    const point = centre(row._rect);
    assert(point.y >= world.subject._rect.top && point.y <= world.subject._rect.bottom,
        "the Cc tap point overlaps the subject input underneath");
    assert.strictEqual(hitTest(world.doc, point.x, point.y), row,
        "the Cc row wins the overlapping hit test");
    const subjectFocus = world.subject.focusCount || 0;
    tap(world.doc, point.x, point.y);
    assert.deepStrictEqual(world.selected, [{ field: "cc", email: "carla@z.com" }],
        "the Cc tap selects one Cc address only");
    assert.strictEqual(world.subject.focusCount || 0, subjectFocus,
        "the subject input underneath is never focused");
    assert.strictEqual(world.to.value, "", "the To field is untouched by a Cc pick");
    assert.strictEqual(world.doc.activeElement, world.cc, "focus stays in the Cc field");
    flushTimers(world.sandbox);
    assert.strictEqual(panelDisplay(world), "none", "the Cc list closes after selection");
    assert.strictEqual(world.cc.getAttribute("aria-expanded"), "false",
        "the Cc combobox collapses after selection");
    return world;
}

async function caseOneResult() {
    const world = makeWorld(390, 844);
    type(world, world.to, "an");
    const opened = await answer(world, [DATA.to[0]]);
    assert.strictEqual(opened.rows.length, 1, "one result renders one row");
    assert(opened.panel._rect.bottom <= world.dialog._rect.bottom - 8,
        "a one-row list stays inside the composer frame");
    assert(opened.panel._rect.top >= world.to._rect.bottom,
        "the one-row list never covers its own field");
    const point = centre(opened.rows[0]._rect);
    assert.strictEqual(hitTest(world.doc, point.x, point.y), opened.rows[0],
        "the single row owns its centre");
    tap(world.doc, point.x, point.y);
    assert.strictEqual(world.selected.length, 1, "one result adds exactly one chip");
    assert.strictEqual(world.selected[0].email, "ana@x.com", "the only address is picked");
    flushTimers(world.sandbox);
    assert.strictEqual(panelDisplay(world), "none", "the one-row list closes after the pick");
    return world;
}

async function caseTenResults() {
    const world = makeWorld(390, 844);
    type(world, world.to, "pe");
    const opened = await answer(world, DATA.ten);
    assert.strictEqual(opened.rows.length, 10, "ten results render ten rows");
    assert(opened.maxHeight <= 280, "the list is capped at 280px");
    assert(opened.panel._rect.bottom <= world.dialog._rect.bottom - 8,
        "a ten-row list never runs past the composer frame");
    assert(opened.panel._rect.bottom <= world.height - 8,
        "a ten-row list never runs past the viewport");
    const visibleRows = opened.rows.filter((row) => row._rect.bottom <= opened.panel._rect.bottom);
    assert(visibleRows.length >= 4, "the capped list still shows several rows");
    assert(opened.rows[9]._rect.bottom > opened.panel._rect.bottom,
        "the last row is scrolled out of the capped box, not painted below it");
    const clippedPoint = centre(opened.rows[9]._rect);
    assert.notStrictEqual(hitTest(world.doc, clippedPoint.x, clippedPoint.y), opened.rows[9],
        "a clipped row cannot receive a tap outside the list");
    const target = visibleRows[visibleRows.length - 1];
    const point = centre(target._rect);
    assert.strictEqual(hitTest(world.doc, point.x, point.y), target,
        "the last visible row owns its centre");
    tap(world.doc, point.x, point.y);
    assert.strictEqual(world.selected.length, 1, "a visible row still adds one chip");
    assert.strictEqual(world.selected[0].email, target.getAttribute("data-email"),
        "the tapped visible row is the one selected");
    return world;
}

async function caseZeroResults() {
    const world = makeWorld(390, 844);
    type(world, world.to, "zz");
    await answer(world, []);
    assert.strictEqual(panelDisplay(world), "none", "no results closes the list");
    assert.strictEqual(world.to.getAttribute("aria-expanded"), "false",
        "no results collapses the combobox");
    const panel = world.doc.getElementById("compose-recipient-suggestions");
    assert.strictEqual(panel.querySelectorAll(".recipient-suggestion").length, 0,
        "no results leaves no stale rows behind");
    const stale = { x: world.to._rect.left + 20, y: world.to._rect.bottom + 4 + ROW / 2 };
    const underneath = hitTest(world.doc, stale.x, stale.y);
    assert.notStrictEqual(underneath, panel, "the hidden panel is not hit-testable");
    assert.strictEqual(underneath && underneath.id, "compose-recipient-status",
        "the tap reaches the control that really sits under the closed list");
    tap(world.doc, stale.x, stale.y);
    assert.strictEqual(world.selected.length, 0, "a tap under the closed list selects nothing");
    return world;
}

async function caseLateResponse() {
    const world = makeWorld(390, 844);
    type(world, world.to, "an");
    assert.strictEqual(world.requests.length, 1, "the first query is in flight");
    const first = world.requests.shift();
    type(world, world.to, "ana");
    assert.strictEqual(world.requests.length, 1, "the second query is in flight too");
    const second = world.requests.shift();

    second.resolve(DATA.to.slice(0, 1));
    await tick(6);
    const opened = measure(world);
    assert.strictEqual(opened.rows.length, 1, "the newer answer renders");
    assert.strictEqual(opened.rows[0].getAttribute("data-email"), "ana@x.com",
        "the newer answer owns the list");

    // The slow answer for the abandoned query arrives last and must be dropped.
    first.resolve(DATA.ten);
    await tick(6);
    const after = measure(world);
    assert.strictEqual(after.rows.length, 1, "a late answer never replaces the live list");
    assert.strictEqual(after.rows[0].getAttribute("data-email"), "ana@x.com",
        "the late answer is discarded");
    assert.strictEqual(panelDisplay(world), "block", "the late response did not close the list");

    // A response that lands after the list was dismissed must not resurrect it.
    fire(world.doc, world.to, "keydown", { key: "Escape" });
    assert.strictEqual(panelDisplay(world), "none", "Escape closed the list");
    type(world, world.to, "an");
    const pending = world.requests.shift();
    tap(world.doc, world.width / 2, world.body._rect.bottom - 20);
    assert.strictEqual(panelDisplay(world), "none", "an outside tap dismissed the list");
    pending.resolve(DATA.to);
    await tick(6);
    assert.strictEqual(panelDisplay(world), "none", "a late answer cannot reopen a dismissed list");
    assert.strictEqual(world.to.getAttribute("aria-expanded"), "false",
        "a late answer leaves the combobox collapsed");
    assert.strictEqual(world.selected.length, 0, "a late answer selects nothing");
    return world;
}

async function caseRotation() {
    const world = makeWorld(390, 844);
    type(world, world.to, "an");
    await answer(world, DATA.to);
    const portrait = measure(world);
    assert(portrait.panel._rect.right <= world.dialog._rect.right,
        "portrait: the list is inside the frame");
    assert.strictEqual(panelDisplay(world), "block", "portrait: the list is open");

    world.width = 844;
    world.height = 390;
    world.sandbox.innerWidth = 844;
    world.sandbox.innerHeight = 390;
    world.doc.documentElement.clientWidth = 844;
    world.doc.documentElement.clientHeight = 390;
    world.visualViewport.width = 844;
    world.visualViewport.height = 390;
    layout(world);
    world.sandbox.fireWindow("resize");

    const landscape = measure(world);
    assert.strictEqual(panelDisplay(world), "block", "rotation keeps the list open");
    assert(landscape.panel._rect.right <= world.dialog._rect.right,
        "landscape: the list is re-clamped inside the widened frame");
    assert(landscape.panel._rect.bottom <= world.dialog._rect.bottom - 8,
        "landscape: the list is re-clamped inside the shorter frame");
    assert(landscape.panel._rect.top >= world.to._rect.bottom - 4,
        "landscape: the list still hangs off its field after the rotation");
    const point = centre(landscape.rows[0]._rect);
    assert.strictEqual(hitTest(world.doc, point.x, point.y), landscape.rows[0],
        "landscape: the row still owns its centre after rotating");
    tap(world.doc, point.x, point.y);
    assert.strictEqual(world.selected.length, 1, "landscape: the tap still selects one address");
    assert.strictEqual(world.selected[0].email, "ana@x.com",
        "landscape: the tappable row is the one picked");
    return world;
}

async function caseKeyboard() {
    const world = makeWorld(390, 844);
    type(world, world.to, "pe");
    await answer(world, DATA.ten);
    const before = measure(world);
    assert(before.panel._rect.bottom > 492,
        "with the keyboard closed the list may use the full height");

    // iOS Safari shrinks only the visual viewport when the keyboard opens.
    world.visualViewport.height = 500;
    world.visualViewport.fire("resize");
    const after = measure(world);
    assert(after.panel._rect.bottom <= 500 - 8,
        "the list is re-clamped above the on-screen keyboard");
    assert(after.maxHeight <= 500 - 8 - world.to._rect.bottom - 4,
        "the capped height fits the space the keyboard left");
    const visibleRows = after.rows.filter((row) => row._rect.bottom <= after.panel._rect.bottom);
    assert(visibleRows.length >= 3, "rows stay reachable above the keyboard");
    const point = centre(visibleRows[0]._rect);
    assert.strictEqual(hitTest(world.doc, point.x, point.y), visibleRows[0],
        "a row above the keyboard owns its centre");
    tap(world.doc, point.x, point.y);
    assert.strictEqual(world.selected.length, 1, "the keyboard-open tap selects one address");
    assert.strictEqual(world.selected[0].email, visibleRows[0].getAttribute("data-email"),
        "the keyboard-open tap picks the row under the finger");
    return world;
}

async function caseDismiss(world) {
    const picked = world.selected.length;
    type(world, world.to, "an");
    await answer(world, DATA.to);
    const reopened = measure(world);
    const outsideY = reopened.panel._rect.bottom + 40;
    assert(outsideY < world.height, "the outside point is inside the viewport");
    tap(world.doc, world.width / 2, outsideY);
    assert.strictEqual(panelDisplay(world), "none", "an outside tap dismisses the list");
    assert.strictEqual(world.selected.length, picked, "an outside tap selects nothing");

    type(world, world.to, "an");
    await answer(world, DATA.to);
    assert.strictEqual(measure(world).rows.length, 2, "the list reopens for the Escape case");
    fire(world.doc, world.to, "keydown", { key: "Escape" });
    assert.strictEqual(panelDisplay(world), "none", "Escape closes the list");
    assert.strictEqual(world.to.getAttribute("aria-expanded"), "false",
        "Escape collapses the combobox");
}

function caseBcc() {
    const world = makeWorld(390, 844);
    type(world, world.bcc, "an");
    assert.strictEqual(world.bcc.getAttribute("aria-expanded"), null, "Bcc is never a combobox");
    assert.strictEqual(world.requests.length, 0, "Bcc never asks for suggestions");
    assert.strictEqual(panelDisplay(world), "none", "Bcc never opens the list");
}

async function main() {
    const css = read(CSS);
    const rule = /\.recipient-suggestion\s*\{([^}]*)\}/.exec(css);
    assert(rule && /min-block-size:\s*44px/.test(rule[1]), "rows are 44px in the shipped CSS");
    const moduleSource = read(MODULE);
    assert(moduleSource.includes("ownerDialog(input)"),
        "the panel host is resolved from the field's own dialog, not <body>");
    assert(/visualViewport/.test(moduleSource),
        "the position is clamped to the visual viewport, so the keyboard cannot hide rows");

    await caseTo(320, 568);
    console.log("[PASS] To 320x568: row wins the overlapping hit test, selects once, closes");
    await caseTo(390, 844);
    console.log("[PASS] To 390x844: row wins the overlapping hit test, selects once, closes");
    await caseTo(360, 640);
    console.log("[PASS] To 360x640: same contract between the two phone sizes");
    await caseCc();
    console.log("[PASS] Cc: the list hangs off the Cc field and the row beats the subject input");
    await caseOneResult();
    console.log("[PASS] one result: a single row is tappable and closes the list");
    await caseTenResults();
    console.log("[PASS] ten results: the capped list clips instead of covering the composer");
    await caseZeroResults();
    console.log("[PASS] no results: the list closes and cannot swallow the next tap");
    await caseLateResponse();
    console.log("[PASS] late response: discarded, never replaces or reopens the live list");
    await caseRotation();
    console.log("[PASS] rotation: the open list is re-clamped and stays tappable");
    await caseKeyboard();
    console.log("[PASS] keyboard: the open list is clamped above the visual viewport");
    await caseDismiss(await caseTo(390, 844));
    console.log("[PASS] outside tap dismisses; Escape closes first");
    caseBcc();
    console.log("[PASS] Bcc: no suggestions, no list, no request");

    console.log("issue #3818 offline: PASS (suggestion tap stays above the composer)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
