#!/usr/bin/env node
"use strict";

/*
 * #3819 — on a phone, Move recipient opened a To/Cc/Bcc menu on <body> while
 * the composer is a modal <dialog> in the browser top layer. The visible menu
 * was painted behind the composer and every tap landed on the field under it.
 *
 * This regression runs the shipped chip module (06b) plus the move-menu module
 * (06c) in the shared tiny DOM (fixture: issue_3819_mail_move_fixture.js) and
 * asserts:
 *   1. the menu is a child of the compose dialog, with its own stacking
 *      context, pointer events and 44px options that hit-test above the
 *      composer at 320, 360 and 390px;
 *   2. choosing a field moves exactly one chip and the outgoing payload reads
 *      the same list (all six directions, duplicates, a very long address);
 *   3. the destination row is revealed before focus and no other chip moves;
 *   4. Escape, phone Back (dialog cancel) and an outside press dismiss only the
 *      menu; Escape/Back return focus to the triggering chip;
 *   5. a press inside the menu does not dismiss it before the click.
 *
 * Run: node botui/ui/suite/tests/issue_3819_mail_move_recipient_offline.js
 */

var fs = require("fs");
var path = require("path");
var assert = require("assert").strict;
var h = require("./shared_ui_harness");
var f = require("./issue_3819_mail_move_fixture");

var test = h.test;
var MAIL_DIR = path.resolve(__dirname, "..", "mail");
var MOVE_SOURCE = fs.readFileSync(path.join(MAIL_DIR, "modules", "06c_recipient_move.js"), "utf8");

function optionsFor(world, menu, target) {
    return f.menuOptions(menu)[target === "to" ? 0 : target === "cc" ? 1 : 2];
}

test("source contract: dialog owner, stacking context, 44px options, dismiss paths", function () {
    assert(MOVE_SOURCE.indexOf('anchor.closest("dialog")') >= 0, "the menu owner is the chip's dialog");
    assert(MOVE_SOURCE.indexOf('menu.style.zIndex = "2147483000"') >= 0,
        "the menu declares its own stacking z-index");
    assert(MOVE_SOURCE.indexOf('menu.style.isolation = "isolate"') >= 0,
        "the menu creates a stacking context");
    assert(MOVE_SOURCE.indexOf('menu.style.pointerEvents = "auto"') >= 0,
        "the menu itself receives pointer events");
    assert(MOVE_SOURCE.indexOf('item.style.minHeight = "44px"') >= 0,
        "menu options are 44px touch targets");
    assert(MOVE_SOURCE.indexOf('document.addEventListener("pointerdown", onOutsidePress, true)') >= 0,
        "an outside pointer press dismisses the menu");
    assert(MOVE_SOURCE.indexOf('document.addEventListener("keydown", onEscape, true)') >= 0,
        "Escape dismisses the menu even when focus moved");
    assert(MOVE_SOURCE.indexOf('modal.addEventListener("cancel", onCancel)') >= 0,
        "phone Back dismisses the menu before the composer");
    assert(MOVE_SOURCE.indexOf("chips.moveChip") >= 0,
        "the menu reuses the chip module's move function");
});

test("stylesheet carries 44px touch targets inside the composer", function () {
    var css = fs.readFileSync(path.join(MAIL_DIR, "mail", "09_recipients.css"), "utf8")
        .replace(/\s+/g, " ");
    assert(css.indexOf("#compose-modal :is(.recipient-chip-move, .recipient-chip-remove)") >= 0,
        "the chip move and remove controls are scoped to the compose dialog");
    assert(css.indexOf("#compose-modal :is(.recipient-chip-move, .recipient-chip-remove) { display: inline-flex; align-items: center; justify-content: center; min-block-size: 44px; min-inline-size: 44px; }") >= 0,
        "the chip move control is a 44px target");
    assert(css.indexOf("#compose-modal .recipient-move-menu button { min-block-size: 44px; min-inline-size: 44px; text-align: start; }") >= 0,
        "the menu rows are 44px targets in the stylesheet");
    assert(css.indexOf("#compose-modal .recipient-move-menu { max-inline-size: calc(100% - 1rem); overflow: auto; overscroll-behavior: contain; }") >= 0,
        "the menu is capped to the composer and scrolls");
});

test("the menu is a dialog child with 44px options above the composer at 360", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    var menu = f.openMenu(world, "to", "ana@example.com");

    assert.strictEqual(menu.parentNode, world.modal, "the menu lives inside the compose dialog");
    assert.notStrictEqual(menu.parentNode, world.doc.body, "the menu is not appended to <body>");
    assert(Number(menu.style.zIndex) > 1000, "the menu paints above normal composer layers");
    assert.strictEqual(menu.style.isolation, "isolate", "the menu owns a stacking context");
    assert.strictEqual(menu.style.pointerEvents, "auto", "the menu receives the tap");
    assert(menu.children[0].textContent.indexOf("ana@example.com") >= 0,
        "the heading names the recipient being moved");

    var rendered = f.rectsForMenu(menu);
    assert.strictEqual(rendered.options.length, 3, "To, Cc and Bcc are offered");
    assert.strictEqual(rendered.options.filter(function (option) { return !option.disabled; }).length, 2,
        "the current field is disabled");
    rendered.options.forEach(function (option) {
        assert.strictEqual(option.style.minHeight, "44px", "option height is 44px");
        assert.strictEqual(option.style.minWidth, "44px", "option width is at least 44px");
        assert.strictEqual(option.style.pointerEvents, "auto", "the option receives the tap");
        assert(option._rect.left >= 8, "option stays inside the left edge");
        assert(option._rect.right <= 352, "option stays inside the right edge");
        assert(option._rect.top >= 8, "option stays inside the top edge");
        assert(option._rect.bottom <= 836, "option stays inside the bottom edge");
        var x = (option._rect.left + option._rect.right) / 2;
        var y = (option._rect.top + option._rect.bottom) / 2;
        assert.strictEqual(f.hitTest(world.doc, x, y), option,
            "the option is hit-testable above the composer");
        assert.notStrictEqual(f.hitTest(world.doc, x, y), world.subject,
            "the composer field under the menu does not take the tap");
    });
    assert(menu._rect.top < world.anchor.top, "a menu with no room below opens above the chip");
});

test("choosing Cc moves exactly one chip and the payload follows it", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    assert.deepStrictEqual(f.chipEmails(world, "to"), ["ana@example.com"], "the To chip starts in To");
    f.moveTo(world, "to", "cc", "ana@example.com");

    assert.deepStrictEqual(f.chipEmails(world, "to"), [], "the To list no longer holds the chip");
    assert.deepStrictEqual(f.chipEmails(world, "cc"), ["ana@example.com"], "the Cc list holds it once");
    assert.deepStrictEqual(f.chipEmails(world, "bcc"), [], "Bcc was not touched");
    assert.strictEqual(world.ccRow.style.display, "flex", "the destination row is revealed");
    assert.strictEqual(world.doc.activeElement, world.doc.getElementById("compose-cc"),
        "focus lands on the destination input");
    assert.strictEqual(world.doc.getElementById("recipient-move-menu"), null,
        "the menu closes after choosing");
    assert(world.doc.getElementById("compose-recipient-status").textContent.indexOf("ana@example.com") >= 0,
        "the move is announced with the address");

    var data = f.assertPayloadMatches(world, "after To→Cc");
    assert.deepStrictEqual(f.addresses(data.to), [], "To is empty in the payload");
    assert.deepStrictEqual(f.addresses(data.cc), ["ana@example.com"], "Cc is in the payload exactly once");
});

test("all six directions move one chip without duplicating or removing it", function () {
    var email = "ana@example.com";
    [["to", "cc"], ["to", "bcc"], ["cc", "to"], ["cc", "bcc"], ["bcc", "to"], ["bcc", "cc"]]
        .forEach(function (pair) {
            var world = f.boot(360);
            f.setOnly(world, pair[0], email);
            f.moveTo(world, pair[0], pair[1], email);

            assert.deepStrictEqual(f.chipEmails(world, pair[0]), [], pair.join("→") + ": source is empty");
            assert.deepStrictEqual(f.chipEmails(world, pair[1]), [email], pair.join("→") + ": target holds one chip");
            if (pair[1] !== "to") {
                assert.strictEqual(world.ccRow.style.display, "flex",
                    pair.join("→") + ": the Cc/Bcc row is visible to the sender");
            }
            var total = f.chipEmails(world, "to").length + f.chipEmails(world, "cc").length +
                f.chipEmails(world, "bcc").length;
            assert.strictEqual(total, 1, pair.join("→") + ": exactly one chip survives");
            var data = f.assertPayloadMatches(world, pair.join("→"));
            assert.deepStrictEqual(f.addresses(data[pair[1]]), [email], pair.join("→") + ": payload follows the chip");
            assert(!data[pair[0]] || f.addresses(data[pair[0]]).length === 0,
                pair.join("→") + ": the source field left the payload");
        });
});

test("a duplicate destination keeps one chip and a long address stays reachable", function () {
    var world = f.boot(360);
    world.chips.setValues({ to: "ana@example.com", cc: "ana@example.com" });
    f.moveTo(world, "to", "cc", "ana@example.com");
    assert.deepStrictEqual(f.chipEmails(world, "cc"), ["ana@example.com"], "the duplicate is not doubled");
    assert.deepStrictEqual(f.chipEmails(world, "to"), [], "the source chip is gone");
    f.assertPayloadMatches(world, "duplicate destination");

    var long = "a.very.long.recipient.name.with.dots+tag@example-subdomain.example.com";
    var other = f.boot(360);
    f.setOnly(other, "to", long);
    var menu = f.openMenu(other, "to", long);
    f.rectsForMenu(menu).options.forEach(function (option) {
        assert(option._rect.left >= 8 && option._rect.right <= 352,
            "a long address does not push an option outside 360px");
        assert.strictEqual(option._rect.bottom - option._rect.top, 44, "the long option keeps 44px");
    });
    f.moveTo(other, "to", "bcc", long);
    assert.deepStrictEqual(f.chipEmails(other, "bcc"), [long], "the long address arrives in Bcc");
    assert.deepStrictEqual(f.addresses(f.assertPayloadMatches(other, "long address").bcc), [long],
        "the long address travels in the payload");
});

test("Escape cancels only the menu and returns focus to the move control", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    var button = f.moveButton(world, "to", "ana@example.com");
    button._rect = world.anchor;
    f.fire(world.doc, button, "click");
    assert(world.doc.getElementById("recipient-move-menu"), "the menu is open");

    var escape = f.fire(world.doc, world.doc, "keydown", { key: "Escape" });
    assert.strictEqual(escape.defaultPrevented, true, "Escape does not reach the native dialog close");
    assert.strictEqual(world.doc.getElementById("recipient-move-menu"), null, "Escape removes the menu");
    assert.deepStrictEqual(f.chipEmails(world, "to"), ["ana@example.com"], "the chip stays in To");
    assert.deepStrictEqual(f.chipEmails(world, "cc"), [], "Cc was not changed");
    assert.strictEqual(world.doc.activeElement, button, "focus returns to the triggering chip");
    assert.strictEqual(button.getAttribute("aria-expanded"), "false", "the move control is collapsed again");
    f.assertPayloadMatches(world, "after Escape");
});

test("Escape closes the menu and consumes the dialog cancel it triggers", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    var button = f.moveButton(world, "to", "ana@example.com");
    button._rect = world.anchor;
    f.fire(world.doc, button, "click");
    assert(world.doc.getElementById("recipient-move-menu"), "the menu is open");

    f.fire(world.doc, world.doc, "keydown", { key: "Escape" });
    assert.strictEqual(world.doc.getElementById("recipient-move-menu"), null, "Escape removes the menu");
    var cancel = f.fire(world.doc, world.modal, "cancel");
    assert.strictEqual(cancel.defaultPrevented, true,
        "the cancel request that follows Escape does not close the composer");
    assert.deepStrictEqual(f.chipEmails(world, "to"), ["ana@example.com"], "the chip stays in To");
    f.assertPayloadMatches(world, "after Escape and its cancel");
});

test("Arrow keys move between enabled choices and Home/End reach the edges", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    var menu = f.openMenu(world, "to", "ana@example.com");
    var options = f.rectsForMenu(menu).options;
    var cc = options[1];
    var bcc = options[2];
    assert.strictEqual(world.doc.activeElement, cc, "opening focuses the first enabled choice (Cc)");

    f.fire(world.doc, cc, "keydown", { key: "ArrowDown" });
    assert.strictEqual(world.doc.activeElement, bcc, "ArrowDown reaches Bcc and skips the disabled To");
    f.fire(world.doc, bcc, "keydown", { key: "ArrowDown" });
    assert.strictEqual(world.doc.activeElement, cc, "ArrowDown wraps through the enabled choices");
    f.fire(world.doc, cc, "keydown", { key: "ArrowUp" });
    assert.strictEqual(world.doc.activeElement, bcc, "ArrowUp wraps back to Bcc");
    f.fire(world.doc, bcc, "keydown", { key: "Home" });
    assert.strictEqual(world.doc.activeElement, cc, "Home reaches the first enabled choice");
    f.fire(world.doc, cc, "keydown", { key: "End" });
    assert.strictEqual(world.doc.activeElement, bcc, "End reaches the last choice");
    assert(world.doc.getElementById("recipient-move-menu"), "keyboard navigation keeps the menu open");
});

test("phone Back (dialog cancel) closes only the menu", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    var button = f.moveButton(world, "to", "ana@example.com");
    button._rect = world.anchor;
    f.fire(world.doc, button, "click");
    assert(world.doc.getElementById("recipient-move-menu"), "the menu is open");

    var cancel = f.fire(world.doc, world.modal, "cancel");
    assert.strictEqual(cancel.defaultPrevented, true, "Back is consumed before the composer closes");
    assert.strictEqual(world.doc.getElementById("recipient-move-menu"), null, "Back removes only the menu");
    assert.deepStrictEqual(f.chipEmails(world, "to"), ["ana@example.com"], "the chip stays in To");
    assert.strictEqual(world.doc.activeElement, button, "focus returns to the triggering chip");
    f.assertPayloadMatches(world, "after Back");
});

test("an outside press dismisses only the menu; a press inside does not", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    var menu = f.openMenu(world, "to", "ana@example.com");
    var options = f.rectsForMenu(menu).options;

    f.fire(world.doc, options[1], "pointerdown", { clientX: 100, clientY: 100 });
    assert(world.doc.getElementById("recipient-move-menu"), "a press inside the menu keeps it open");
    f.fire(world.doc, options[1], "click");
    assert.deepStrictEqual(f.chipEmails(world, "cc"), ["ana@example.com"], "the inside press selects Cc");

    var second = f.boot(360);
    f.setOnly(second, "to", "ana@example.com");
    f.openMenu(second, "to", "ana@example.com");
    f.fire(second.doc, second.subject, "pointerdown", { clientX: 100, clientY: 500 });
    assert.strictEqual(second.doc.getElementById("recipient-move-menu"), null,
        "an outside press dismisses the menu");
    assert.deepStrictEqual(f.chipEmails(second, "to"), ["ana@example.com"], "the chip is unchanged");
    assert.deepStrictEqual(f.chipEmails(second, "cc"), [], "no move happened");
    f.assertPayloadMatches(second, "after outside dismiss");
});

test("no option is unreachable at 320, 360 and 390px", function () {
    [320, 360, 390].forEach(function (width) {
        var world = f.boot(width);
        f.setOnly(world, "to", "ana@example.com");
        var menu = f.openMenu(world, "to", "ana@example.com");
        f.rectsForMenu(menu).options.forEach(function (option) {
            assert(option._rect.left >= 8, width + "px: option left edge is reachable");
            assert(option._rect.right <= width - 8, width + "px: option right edge is reachable");
            assert(option._rect.top >= 8, width + "px: option top edge is reachable");
            assert(option._rect.bottom <= 836, width + "px: option bottom edge is reachable");
            var x = (option._rect.left + option._rect.right) / 2;
            var y = (option._rect.top + option._rect.bottom) / 2;
            assert.strictEqual(menu.parentNode, world.modal,
                width + "px: the menu is owned by the compose dialog");
            assert(y > world.subject._rect.top && y < world.subject._rect.bottom,
                width + "px: the option overlaps the composer field that used to win the tap");
            var hit = f.hitTest(world.doc, x, y);
            assert.strictEqual(hit, option, width + "px: the option wins the hit test");
            assert.notStrictEqual(hit, world.subject,
                width + "px: the overlapping composer field does not receive the tap");
        });
    });
});

test("choosing a disabled source option is a no-op", function () {
    var world = f.boot(360);
    f.setOnly(world, "to", "ana@example.com");
    var menu = f.openMenu(world, "to", "ana@example.com");
    var source = optionsFor(world, menu, "to");
    assert.strictEqual(source.disabled, true, "the source field is disabled");
    f.fire(world.doc, source, "click");
    assert.deepStrictEqual(f.chipEmails(world, "to"), ["ana@example.com"], "the chip stays where it was");
    f.assertPayloadMatches(world, "after the disabled option");
});

h.finish();
