#!/usr/bin/env node
"use strict";

/*
 * #3828 — Mail autosave reported success while omitting the address still
 * being typed in To/Cc/Bcc, and Minimize dropped incomplete addresses.
 *
 * Runs the shipped `mail/modules/02b_drafts.js`, `02e_drafts_recipients.js`
 * and `06b_recipient_chips.js` in the shared tiny-DOM VM (`mail-draft-stub-dom.js`)
 * with an in-memory localStorage and a transport double. It proves:
 *   1. the autosaved snapshot carries the text still in To (pending), while the
 *      strict `to` field stays empty and the status only claims a save that
 *      includes it;
 *   2. a committed address is always written to the snapshot;
 *   3. Minimize keeps committed chips plus partial text, and a fresh page
 *      restore brings the exact text back into the input (editable, not a
 *      sendable chip) with the prior chips, without duplicates;
 *   4. a draft that consists only of a pending address can be restored;
 *   5. an explicit save keeps the pending text out of the server payload and
 *      out of the delivery projection while committed addresses still reach it;
 *   6. an invalid committed chip survives Minimize and still blocks Send after
 *      restore;
 *   7. snapshots written before this fix (no `recipients` field) stay readable;
 *   8. To, Cc and Bcc pending text all survive Minimize and a fresh load;
 *   9. an autosave whose device write fails reports the failure, never "kept";
 *  10. Minimize does not close when the typed address has no durable copy.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3828_mail_autosave_address_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;

var fixture = require("./mail-draft-stub-dom");

var ORIGIN = fixture.ORIGIN;
var ACCOUNT = fixture.ACCOUNT;
var DRAFT_KEY = fixture.DRAFT_KEY;
var settle = fixture.settle;
var makeStore = fixture.makeStore;
var makeFailingStore = fixture.makeFailingStore;
var boot = fixture.boot;

test("autosave keeps the address still being typed and the status includes it", function () {
    var app = boot();
    app.subject.value = "Budget";
    app.type(app.to, "bia@example.invalid");
    app.flush();
    return settle().then(function () {
        var data = app.record();
        assert(data, "the autosave wrote a snapshot");
        assert(data.subject === "Budget", "the subject is in the snapshot");
        assert(data.recipients && data.recipients.to.pending === "bia@example.invalid",
            "the typed address is in the editable recipient state: " +
            JSON.stringify(data.recipients && data.recipients.to));
        assert(data.to === "", "the strict To projection does not invent a recipient");
        assert(app.to.value === "bia@example.invalid", "the text is still editable in To");
        assert(app.chipCount("to") === 0, "a partial address does not become a chip");
        assert(app.draftState.textContent === "Draft kept on this device",
            "the status reports the kept draft: " + app.draftState.textContent);
        assert(app.draftState.dataset.kind === "saved", "the kept status is a success");
    });
});

test("a committed address is always written to the snapshot", function () {
    var app = boot();
    app.subject.value = "Budget";
    app.type(app.to, "ana@example.com");
    app.pressEnter(app.to);
    app.flush();
    return settle().then(function () {
        var data = app.record();
        assert(data, "the autosave wrote a snapshot");
        assert(data.to === "ana@example.com", "the committed address is in the strict To field");
        assert(data.recipients.to.pending === "", "the input is empty after committing");
        assert(data.recipients.to.tokens.length === 1, "one committed chip token is stored");
        assert(data.recipients.to.tokens[0].email === "ana@example.com",
            "the stored chip is the committed address");
        assert(data.recipients.to.tokens[0].valid === true, "the committed chip is valid");
        assert(app.draftState.dataset.kind === "saved", "the save is reported as successful");
    });
});

test("Minimize keeps chips plus partial text and a fresh page restores both", function () {
    var store = makeStore();
    var first = boot({ store: store });
    first.subject.value = "Meeting";
    first.type(first.to, "ana@example.com");
    first.pressEnter(first.to);
    first.type(first.cc, "name@");
    return first.ctx.GBMailDrafts.minimize().then(function (result) {
        assert(result && result.durable, "Minimize only closes with a durable copy");
        assert(first.state.closes === 1, "Minimize closed the composer after the save");
        var saved = first.record();
        assert(saved.recipients.to.tokens[0].email === "ana@example.com",
            "the prior chip is in the snapshot");
        assert(saved.recipients.cc.pending === "name@",
            "the incomplete Cc address is in the snapshot");
        assert(saved.cc === "", "the incomplete address is not in the delivery projection");

        var fresh = boot({ store: store });
        fresh.ctx.GBMailDrafts.begin();
        fresh.flush(3);
        return settle().then(function () {
            assert(fresh.to.value === "", "the committed To chip leaves the input empty");
            assert(fresh.chipCount("to") === 1, "the prior To chip is restored exactly once");
            assert(fresh.chipEmails("to")[0] === "ana@example.com",
                "the restored To chip is the same address");
            assert(fresh.cc.value === "name@",
                "the exact incomplete text is back in the input: " + fresh.cc.value);
            assert(fresh.chipCount("cc") === 0,
                "the incomplete address is editable text, not a sendable chip");
            assert(fresh.ccRow.style.display === "flex",
                "the restored Cc row is visible for correction");
            assert(fresh.draftState.textContent === "Draft restored",
                "the restore is reported: " + fresh.draftState.textContent);
        });
    });
});

test("a draft made only of a pending address is restorable", function () {
    var store = makeStore();
    store.setItem(DRAFT_KEY, JSON.stringify({
        accountId: ACCOUNT,
        to: "",
        cc: "",
        bcc: "",
        recipients: {
            to: { tokens: [], pending: "name@" },
            cc: { tokens: [], pending: "" },
            bcc: { tokens: [], pending: "" }
        },
        subject: "",
        body: "",
        inReplyTo: "",
        draftId: "",
        updatedAt: "2026-12-14T00:00:00.000Z",
        attachments: []
    }));
    var fresh = boot({ store: store });
    fresh.ctx.GBMailDrafts.begin();
    fresh.flush(3);
    return settle().then(function () {
        assert(fresh.to.value === "name@",
            "the pending-only draft restores its address: " + fresh.to.value);
        assert(fresh.chipCount("to") === 0, "it is not promoted to a recipient");
        assert(fresh.draftState.textContent === "Draft restored",
            "the pending-only draft is not ignored");
    });
});

test("explicit save keeps pending text out of the server payload", function () {
    var app = boot();
    app.subject.value = "Plan";
    app.type(app.to, "ana@example.com");
    app.pressEnter(app.to);
    app.type(app.to, "bia@");
    app.type(app.cc, "cc@");
    app.type(app.bcc, "carol@example.com");
    app.pressEnter(app.bcc);
    return app.ctx.GBMailDrafts.save(true).then(function (saved) {
        assert(saved === true, "the draft reached the server");
        var data = app.record();
        assert(data.recipients.to.pending === "bia@", "the To text is kept in the snapshot");
        assert(data.recipients.cc.pending === "cc@", "the Cc text is kept in the snapshot");
        assert(data.to === "ana@example.com", "the committed To chip is in the delivery projection");
        assert(data.cc === "", "the pending Cc text is not in the delivery projection");
        assert(data.bcc === "carol@example.com", "the committed Bcc chip is in the delivery projection");
        var post = app.state.calls.filter(function (call) {
            return call.url.indexOf("/api/email/draft/auto") === 0;
        })[0];
        assert(post, "the draft was posted");
        assert(post.body.to === "ana@example.com", "the server gets the committed To address");
        assert(post.body.bcc === "carol@example.com", "the server gets the committed Bcc address");
        assert(!post.body.cc, "the server gets no pending Cc address");
        var payload = JSON.stringify(post.body);
        assert(payload.indexOf("bia@") < 0 && payload.indexOf("cc@") < 0,
            "no unvalidated text reaches the server payload");
        assert(app.draftState.textContent === "Draft saved",
            "the save is reported: " + app.draftState.textContent);
    });
});

test("an invalid committed chip survives Minimize and still blocks Send", function () {
    var store = makeStore();
    var first = boot({ store: store });
    first.subject.value = "Correction";
    first.type(first.to, "broken@");
    first.pressEnter(first.to);
    assert(first.chipCount("to") === 1, "the invalid token became a chip");
    assert(first.chipInvalid("to"), "the chip is visibly invalid");
    return first.ctx.GBMailDrafts.minimize().then(function () {
        var saved = first.record();
        assert(saved.recipients.to.tokens[0].valid === false,
            "the snapshot keeps the invalid token for correction");
        assert(saved.to === "", "the invalid token is not a delivery recipient");
        var fresh = boot({ store: store });
        fresh.ctx.GBMailDrafts.begin();
        fresh.flush(3);
        return settle().then(function () {
            assert(fresh.chipCount("to") === 1, "the invalid chip is restored");
            assert(fresh.chipInvalid("to"), "it is still marked invalid after restore");
            assert(fresh.ctx.GBRecipientChips.hasInvalid().length === 1,
                "Send remains blocked until the address is fixed or removed");
        });
    });
});

test("legacy snapshots without editable recipient state stay readable", function () {
    var store = makeStore();
    store.setItem(DRAFT_KEY, JSON.stringify({
        accountId: ACCOUNT,
        to: "old@example.com",
        cc: "",
        bcc: "",
        subject: "Legacy",
        body: "",
        inReplyTo: "",
        draftId: "",
        updatedAt: "2026-12-13T00:00:00.000Z",
        attachments: []
    }));
    var fresh = boot({ store: store });
    fresh.ctx.GBMailDrafts.begin();
    fresh.flush(3);
    return settle().then(function () {
        assert(fresh.chipCount("to") === 1, "the legacy To value becomes a chip");
        assert(fresh.chipEmails("to")[0] === "old@example.com",
            "the legacy recipient is preserved");
        assert(fresh.to.value === "", "the legacy value does not stay duplicated in the input");
        assert(fresh.draftState.textContent === "Draft restored",
            "a legacy snapshot is still restored");
    });
});

test("To, Cc and Bcc partial addresses survive Minimize and a reload", function () {
    var store = makeStore();
    var first = boot({ store: store });
    first.subject.value = "Mixed";
    first.type(first.to, "ana@example.com");
    first.pressEnter(first.to);
    first.type(first.to, "bia@");
    first.type(first.cc, "cc@");
    first.type(first.bcc, "carol@");
    return first.ctx.GBMailDrafts.minimize().then(function (result) {
        assert(result && result.durable, "Minimize keeps a durable copy of the typed text");
        var saved = first.record();
        assert(saved.recipients.to.pending === "bia@",
            "the To text is in the snapshot: " + saved.recipients.to.pending);
        assert(saved.recipients.cc.pending === "cc@",
            "the Cc text is in the snapshot: " + saved.recipients.cc.pending);
        assert(saved.recipients.bcc.pending === "carol@",
            "the Bcc text is in the snapshot: " + saved.recipients.bcc.pending);
        assert(saved.to === "ana@example.com", "only the committed chip is a recipient");

        var fresh = boot({ store: store });
        fresh.ctx.GBMailDrafts.begin();
        fresh.flush(3);
        return settle().then(function () {
            assert(fresh.to.value === "bia@", "the To text is restored exactly: " + fresh.to.value);
            assert(fresh.cc.value === "cc@", "the Cc text is restored exactly: " + fresh.cc.value);
            assert(fresh.bcc.value === "carol@", "the Bcc text is restored exactly: " + fresh.bcc.value);
            assert(fresh.chipCount("to") === 1 && fresh.chipEmails("to")[0] === "ana@example.com",
                "the committed chip comes back once, without duplicates");
            assert(fresh.chipCount("cc") === 0 && fresh.chipCount("bcc") === 0,
                "pending text is never promoted to a sendable chip");
            assert(fresh.ctx.GBRecipientChips.valueFor("cc") === "" &&
                fresh.ctx.GBRecipientChips.valueFor("bcc") === "",
                "the delivery projection stays empty for the typed addresses");
            assert(fresh.bccRow.style.display === "flex",
                "the restored Bcc row is visible for correction");
        });
    });
});

test("an autosave that cannot write the device copy never claims success", function () {
    var app = boot({ store: makeFailingStore() });
    app.subject.value = "Quota";
    app.type(app.to, "bia@example.invalid");
    app.flush();
    return settle().then(function () {
        assert(app.record() === null, "nothing reached device storage");
        assert(app.draftState.dataset.kind === "error", "the status is an error, not a save");
        assert(app.draftState.textContent.indexOf("Draft kept on this device") < 0,
            "a failed write is never reported as kept: " + app.draftState.textContent);
        assert(app.draftState.textContent.indexOf("not kept") >= 0,
            "the failure names the missing device copy: " + app.draftState.textContent);
        assert(app.to.value === "bia@example.invalid", "the text stays editable in the window");
        var retry = (app.draftState.children || []).filter(function (child) {
            return child.getAttribute && child.getAttribute("data-mail-draft-retry") === "1";
        });
        assert(retry.length === 1, "the failure offers a retry");
    });
});

test("Minimize does not close when the typed address has no durable copy", function () {
    var app = boot({ store: makeFailingStore() });
    app.subject.value = "Meeting";
    app.type(app.to, "name@");
    return app.ctx.GBMailDrafts.minimize().then(function (result) {
        assert(result && result.serverSaved === true, "the committed part reached the server");
        assert(result.durable === false,
            "a server row without the typed address is not a durable copy of it");
        assert(app.state.closes === 0, "the composer stays open so the text is not dropped");
        assert(app.to.value === "name@", "the partial address is still editable");
        assert(app.draftState.dataset.kind === "error", "the failed device copy is reported");
    });
});

test("a composer holding only a typed address is still snapshotted", function () {
    var app = boot();
    app.type(app.to, "bia@");
    app.flush();
    return settle().then(function () {
        var data = app.record();
        assert(data, "a partial address alone counts as draft work");
        assert(data.recipients.to.pending === "bia@",
            "the typed address is in the snapshot: " + JSON.stringify(data.recipients.to));
        assert(data.to === "", "it is still not a delivery recipient");
        assert(app.draftState.dataset.kind === "saved", "the kept status is reported");
    });
});

h.finish();
