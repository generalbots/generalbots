#!/usr/bin/env node
"use strict";

/*
 * #3817 — reopening a draft that carried Cc/Bcc restored the addresses into
 * the chip model, but the composer's `.cc-bcc` row stayed collapsed
 * (`display:none` from mail-templates.js). The recipients were invisible and
 * unremovable, yet `GBRecipientChips.valueFor` still fed the draft snapshot
 * and the send payload — a hidden Cc/Bcc copy.
 *
 * Runs the shipped `mail/modules/06b_recipient_chips.js` against the real
 * composer markup in the shared tiny-DOM harness and asserts:
 *   1. restoring To/Cc/Bcc renders every chip in a visible row, each with a
 *      remove control;
 *   2. the send payload (01_compose's `recipientsFor`) equals the visible
 *      chips exactly — no recipient in the payload without a visible chip;
 *   3. removing a Cc or Bcc chip drops it from the payload immediately;
 *   4. no invisible chip survives anywhere in the composer.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3817_mail_cc_bcc_restore_offline.js
 */

var h = require("./shared_ui_harness");

var assert = require("assert").strict;
var test = h.test;

// The tiny DOM lacks two methods the shipped chip module uses; a browser has
// both. Patching the prototype keeps the harness shared and untouched.
function patchDom(doc) {
    var proto = Object.getPrototypeOf(doc.createElement("div"));
    proto.replaceChildren = function () {
        this.children.forEach(function (child) { child.parentNode = null; });
        this.children = [];
        this._map = {};
    };
    proto.dispatchEvent = function (event) {
        (this._listeners[event.type] || []).forEach(function (handler) { handler(event); });
        return true;
    };
}

function element(doc, id, tag, className, parent) {
    var node = doc.createElement(tag || "div");
    if (id) node.id = id;
    if (id && String(tag) === "input") node.name = id.replace("compose-", "");
    if (className) node.className = className;
    (parent || doc.body).appendChild(node);
    return node;
}

/* The composer markup from mail-templates.js: To is always visible, Cc and Bcc
 * share ONE `.cc-bcc` row that starts collapsed. */
function boot() {
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    patchDom(doc);

    var form = element(doc, "compose-form", "form", "compose-form");
    var toRow = element(doc, null, "div", "compose-row", form);
    var toField = element(doc, null, "div", "recipient-field", toRow);
    element(doc, "compose-to-chips", "div", "recipient-chips", toField);
    element(doc, "compose-to", "input", "compose-input", toField);
    var ccRow = element(doc, null, "div", "cc-bcc", form);
    ccRow.style.display = "none";
    var ccField = element(doc, null, "div", "recipient-field", ccRow);
    element(doc, "compose-cc-chips", "div", "recipient-chips", ccField);
    element(doc, "compose-cc", "input", "compose-input", ccField);
    var bccField = element(doc, null, "div", "recipient-field", ccRow);
    element(doc, "compose-bcc-chips", "div", "recipient-chips", bccField);
    element(doc, "compose-bcc", "input", "compose-input", bccField);
    element(doc, "compose-recipient-status", "div", "recipient-status", form);

    h.load("mail/modules/06b_recipient_chips.js", sandbox);
    var chips = sandbox.context.GBRecipientChips;
    assert(chips && typeof chips.setValues === "function", "the chip module exposes setValues");

    function host(field) {
        return doc.getElementById("compose-" + field + "-chips");
    }

    function chipNodes(field) {
        return host(field).children.filter(function (node) {
            return (" " + node.className + " ").indexOf(" recipient-chip ") >= 0;
        });
    }

    function chipEmails(field) {
        return chipNodes(field).map(function (node) { return node.getAttribute("data-email"); });
    }

    function isVisible(node) {
        for (var current = node; current; current = current.parentNode) {
            if (current.hidden) return false;
            if (current.style && current.style.display === "none") return false;
            if (current.getAttribute && current.getAttribute("hidden") !== null) return false;
        }
        return true;
    }

    function visibleEmails(field) {
        return chipNodes(field).filter(isVisible).map(function (node) {
            return node.getAttribute("data-email");
        });
    }

    function removeControl(email) {
        var fields = ["to", "cc", "bcc"];
        for (var i = 0; i < fields.length; i += 1) {
            var match = chipNodes(fields[i]).filter(function (node) {
                return node.getAttribute("data-email") === email;
            })[0];
            if (!match) continue;
            return match.children.filter(function (node) {
                return (" " + node.className + " ").indexOf(" recipient-chip-remove ") >= 0;
            })[0];
        }
        return null;
    }

    /* Mirrors 01_compose.js recipientsFor(): chips first, raw input only as a
     * fallback. That fallback is what must stay empty after a restore. */
    function payload() {
        function recipientsFor(name, inputId) {
            var value = chips.valueFor(name);
            if (value) return value;
            var input = doc.getElementById(inputId);
            return input ? String(input.value || "").trim() : "";
        }
        var data = { to: recipientsFor("to", "compose-to") };
        var cc = recipientsFor("cc", "compose-cc");
        var bcc = recipientsFor("bcc", "compose-bcc");
        if (cc.trim()) data.cc = cc.trim();
        if (bcc.trim()) data.bcc = bcc.trim();
        return data;
    }

    return {
        doc: doc,
        chips: chips,
        row: ccRow,
        form: form,
        chipNodes: chipNodes,
        chipEmails: chipEmails,
        visibleEmails: visibleEmails,
        isVisible: isVisible,
        removeControl: removeControl,
        payload: payload,
    };
}

function parseAddresses(value) {
    return String(value == null ? "" : value).split(/\s*,\s*/).map(function (token) {
        var matched = token.match(/<([^>]+)>/);
        return (matched ? matched[1] : token).trim();
    }).filter(function (address) { return address.length > 0; });
}

function payloadAddresses(data, field) {
    return parseAddresses(data[field]);
}

/* The core invariant: what Send puts on the wire is exactly what the user can
 * see and remove, per field. */
function assertPayloadMatchesVisible(composer, label) {
    var data = composer.payload();
    ["to", "cc", "bcc"].forEach(function (field) {
        var visible = composer.visibleEmails(field);
        assert.deepStrictEqual(
            composer.chipEmails(field),
            visible,
            label + ": every " + field + " chip is visible (no hidden recipient)"
        );
        assert.deepStrictEqual(
            payloadAddresses(data, field),
            visible,
            label + ": the " + field + " payload equals the visible chips"
        );
        assert.deepStrictEqual(
            parseAddresses(composer.chips.valueFor(field)),
            visible,
            label + ": valueFor(" + field + ") equals the visible chips"
        );
    });
    return data;
}

function restoreWithCcBcc() {
    var composer = boot();
    assert(composer.row.style.display === "none",
        "the Cc/Bcc row starts collapsed, as shipped in mail-templates.js");
    // 02b_drafts.apply() restores a local snapshot through setValues.
    composer.chips.setValues({
        to: "ana@example.com",
        cc: "carla@example.com, dave@example.com",
        bcc: "erik@example.com",
    });
    return composer;
}

test("restoring To/Cc/Bcc renders every chip in the visible Cc/Bcc row", function () {
    var composer = restoreWithCcBcc();
    assert.strictEqual(composer.row.style.display, "flex",
        "the Cc/Bcc row is revealed because it holds restored recipients");
    assert.deepStrictEqual(composer.chipEmails("to"), ["ana@example.com"], "To is restored as a chip");
    assert.deepStrictEqual(
        composer.chipEmails("cc"),
        ["carla@example.com", "dave@example.com"],
        "both Cc recipients are restored as chips"
    );
    assert.deepStrictEqual(composer.chipEmails("bcc"), ["erik@example.com"],
        "the Bcc recipient is restored as a chip");
    ["ana@example.com", "carla@example.com", "dave@example.com", "erik@example.com"].forEach(function (email) {
        var control = composer.removeControl(email);
        assert(control, email + " has a remove control");
        assert(composer.isVisible(control), email + " is visible and therefore removable");
    });
    assert.strictEqual(composer.doc.getElementById("compose-cc").value, "",
        "Cc lives in chips, not in the raw input");
    assert.strictEqual(composer.doc.getElementById("compose-bcc").value, "",
        "Bcc lives in chips, not in the raw input");
});

test("the send payload equals the visible To/Cc/Bcc chips after a restore", function () {
    var composer = restoreWithCcBcc();
    var data = assertPayloadMatchesVisible(composer, "restored draft");
    assert.deepStrictEqual(payloadAddresses(data, "cc"),
        ["carla@example.com", "dave@example.com"], "Cc reaches the payload exactly once");
    assert.deepStrictEqual(payloadAddresses(data, "bcc"), ["erik@example.com"],
        "Bcc reaches the payload");
});

test("removing a restored Cc chip drops it from the payload", function () {
    var composer = restoreWithCcBcc();
    var control = composer.removeControl("dave@example.com");
    assert(control, "the restored Cc chip is removable");
    control.click();

    assert.deepStrictEqual(composer.chipEmails("cc"), ["carla@example.com"],
        "the removed Cc chip leaves the composer");
    var data = assertPayloadMatchesVisible(composer, "after removing one Cc");
    assert.deepStrictEqual(payloadAddresses(data, "cc"), ["carla@example.com"],
        "the payload no longer carries the removed Cc address");
    assert.strictEqual(String(data.cc).indexOf("dave@example.com"), -1,
        "the removed address does not survive anywhere in the payload");
});

test("removing the restored Bcc chip removes the Bcc field from the payload", function () {
    var composer = restoreWithCcBcc();
    var control = composer.removeControl("erik@example.com");
    assert(control, "the restored Bcc chip is removable");
    control.click();

    assert.deepStrictEqual(composer.chipEmails("bcc"), [], "the Bcc chip is gone");
    var data = assertPayloadMatchesVisible(composer, "after removing Bcc");
    assert.strictEqual(Object.prototype.hasOwnProperty.call(data, "bcc"), false,
        "an empty Bcc does not travel in the payload");
});

test("removing every restored Cc/Bcc chip leaves no hidden recipient behind", function () {
    var composer = restoreWithCcBcc();
    ["dave@example.com", "carla@example.com", "erik@example.com"].forEach(function (email) {
        var control = composer.removeControl(email);
        assert(control, email + " is removable after the restore");
        control.click();
    });

    assert.deepStrictEqual(composer.chipEmails("cc"), [], "no Cc chip remains");
    assert.deepStrictEqual(composer.chipEmails("bcc"), [], "no Bcc chip remains");
    var data = assertPayloadMatchesVisible(composer, "after clearing Cc/Bcc");
    assert.strictEqual(Object.prototype.hasOwnProperty.call(data, "cc"), false,
        "the payload carries no invisible Cc");
    assert.strictEqual(Object.prototype.hasOwnProperty.call(data, "bcc"), false,
        "the payload carries no invisible Bcc");
    assert.deepStrictEqual(payloadAddresses(data, "to"), ["ana@example.com"],
        "the visible To recipient is still in the payload");
});

test("a fresh composer keeps the Cc/Bcc row collapsed until it holds a chip", function () {
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    patchDom(doc);
    var form = element(doc, "compose-form", "form", "compose-form");
    var row = element(doc, null, "div", "cc-bcc", form);
    row.style.display = "none";
    var field = element(doc, null, "div", "recipient-field", row);
    element(doc, "compose-cc-chips", "div", "recipient-chips", field);
    element(doc, "compose-cc", "input", "compose-input", field);
    element(doc, "compose-bcc-chips", "div", "recipient-chips", field);
    element(doc, "compose-bcc", "input", "compose-input", field);
    element(doc, "compose-to-chips", "div", "recipient-chips", doc.body);
    element(doc, "compose-to", "input", "compose-input", doc.body);
    element(doc, "compose-recipient-status", "div", "recipient-status", doc.body);

    h.load("mail/modules/06b_recipient_chips.js", sandbox);
    assert.strictEqual(row.style.display, "none",
        "an empty composer does not open the Cc/Bcc row on init");
    sandbox.context.GBRecipientChips.addToken(doc.getElementById("compose-cc"), "carla@example.com", "", "manual");
    assert.strictEqual(row.style.display, "flex",
        "adding a Cc chip reveals the row that holds it");
});

h.finish();
