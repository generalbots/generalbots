#!/usr/bin/env node
"use strict";

/*
 * #3828 — Mail autosave reported success while omitting the address still
 * being typed in To/Cc/Bcc, and Minimize dropped incomplete addresses.
 *
 * Runs the shipped `mail/modules/02b_drafts.js`, `02e_drafts_recipients.js`
 * and `06b_recipient_chips.js` in the shared tiny-DOM VM with an in-memory
 * localStorage and a transport double. It proves:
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
 *   7. snapshots written before this fix (no `recipients` field) stay readable.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3828_mail_autosave_address_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;

var ORIGIN = "https://mail.example";
var ACCOUNT = "account-1";
var DRAFT_KEY = "gb-mail-draft:" + ORIGIN + ":" + ACCOUNT;

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function makeStore(seed) {
    var data = seed || {};
    return {
        data: data,
        setItem: function (key, value) { data[key] = String(value); },
        getItem: function (key) {
            return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
        },
        removeItem: function (key) { delete data[key]; }
    };
}

function boot(options) {
    options = options || {};
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var ctx = sandbox.context;
    var store = options.store || makeStore();
    var state = { calls: [], closes: 0 };

    ctx.location = { origin: ORIGIN };
    ctx.localStorage = store;
    // 06b renders its chips with replaceChildren(); the shared tiny DOM has no
    // such helper, so give every element the same one before the module loads.
    var proto = Object.getPrototypeOf(doc.createElement("div"));
    proto.replaceChildren = function () { this.children = []; this._map = {}; };
    proto.dispatchEvent = function (event) {
        var node = this;
        while (node) {
            var handlers = node._listeners && node._listeners[event.type];
            if (handlers) handlers.slice().forEach(function (handler) { handler(event); });
            node = node.parentNode;
        }
        return true;
    };

    function append(id, tag, parent) {
        var node = doc.createElement(tag || "div");
        node.id = id;
        if (parent) parent.appendChild(node);
        else doc.body.appendChild(node);
        return node;
    }

    var form = append("compose-form", "form");
    var to = append("compose-to", "input");
    var toChips = append("compose-to-chips", "div");
    toChips.className = "recipient-chips";
    var ccRow = append("cc-bcc-row", "div");
    ccRow.className = "cc-bcc";
    ccRow.style.display = "none";
    var cc = append("compose-cc", "input", ccRow);
    var ccChips = append("compose-cc-chips", "div", ccRow);
    ccChips.className = "recipient-chips";
    var bccRow = append("bcc-row", "div");
    bccRow.className = "cc-bcc";
    bccRow.style.display = "none";
    var bcc = append("compose-bcc", "input", bccRow);
    var bccChips = append("compose-bcc-chips", "div", bccRow);
    bccChips.className = "recipient-chips";
    var subject = append("compose-subject", "input");
    subject.value = options.subject || "";
    var thread = append("compose-in-reply-to", "input");
    var body = append("compose-body", "div");
    body.innerHTML = options.body || "";
    var account = append("compose-account", "select");
    account.value = ACCOUNT;
    var draftState = append("compose-draft-state", "div");
    append("compose-recipient-status", "div");
    var modal = append("compose-modal", "dialog");
    modal.close = function () {};
    ctx.closeCompose = function () { state.closes += 1; };
    ctx.showNotification = function () {};
    ctx.refreshMailList = function () {};
    ctx.__mailPendingAttachments = [];
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailAuthHeaders = function () { return { "Content-Type": "application/json" }; };
    ctx.fetch = function (url, init) {
        var call = {
            url: String(url),
            method: (init && init.method) || "GET",
            body: init && init.body ? JSON.parse(init.body) : null
        };
        state.calls.push(call);
        return Promise.resolve({
            ok: true,
            status: 200,
            json: function () { return Promise.resolve({ id: "draft-3828" }); },
            text: function () { return Promise.resolve(""); }
        });
    };
    ctx.mailFetch = ctx.fetch;

    h.load("mail/modules/06b_recipient_chips.js", sandbox);
    h.load("mail/modules/02a_drafts_attachments.js", sandbox);
    h.load("mail/modules/02e_drafts_recipients.js", sandbox);
    h.load("mail/modules/02d_drafts_server.js", sandbox);
    h.load("mail/modules/02b_drafts.js", sandbox);

    function chipNodes(name) {
        var host = doc.getElementById("compose-" + name + "-chips");
        var nodes = host && host.children ? host.children : [];
        var found = [];
        for (var i = 0; i < nodes.length; i += 1) {
            if (nodes[i] && nodes[i].classList && nodes[i].classList.contains("recipient-chip")) {
                found.push(nodes[i]);
            }
        }
        return found;
    }

    function type(input, text) {
        input.value = text;
        (input._listeners.input || []).slice().forEach(function (handler) {
            handler({ target: input });
        });
        (form._listeners.input || []).slice().forEach(function (handler) {
            handler({ target: input });
        });
    }

    function pressEnter(input) {
        (input._listeners.keydown || []).slice().forEach(function (handler) {
            handler({
                key: "Enter",
                target: input,
                preventDefault: function () {},
                stopPropagation: function () {}
            });
        });
        // render() dispatches gb-recipients-changed, which bubbles to the form's
        // debounced autosave in a browser; dispatchEvent above does the same.
    }

    function record() {
        var raw = store.getItem(DRAFT_KEY);
        return raw ? JSON.parse(raw) : null;
    }

    return {
        doc: doc,
        ctx: ctx,
        sandbox: sandbox,
        store: store,
        state: state,
        form: form,
        to: to,
        cc: cc,
        bcc: bcc,
        subject: subject,
        body: body,
        ccRow: ccRow,
        bccRow: bccRow,
        draftState: draftState,
        type: type,
        pressEnter: pressEnter,
        record: record,
        chipCount: function (name) { return chipNodes(name).length; },
        chipEmails: function (name) {
            return chipNodes(name).map(function (node) { return node.getAttribute("data-email"); });
        },
        chipInvalid: function (name) {
            return chipNodes(name).some(function (node) {
                return node.classList.contains("is-invalid");
            });
        },
        flush: function (rounds) { h.flush(sandbox, rounds || 2); }
    };
}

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

h.finish();
