#!/usr/bin/env node
"use strict";

/*
 * #3829 — "Restore draft" replaced a reply that was already being written in
 * one tap. The offer is created while the composer has content, but the reply
 * keeps changing until the button is pressed, so the decision has to be made at
 * click time.
 *
 * Runs the shipped mail draft modules in the shared tiny-DOM VM with an
 * in-memory localStorage and a GBModal double. It proves:
 *   1. a live reply is not replaced while the confirmation is still open;
 *   2. declining keeps the subject, threading, body and the offer in place
 *      (focus restoration is GBModal's contract);
 *   3. accepting restores the draft exactly once;
 *   4. a composer emptied after the offer restores without a dialog;
 *   5. a composer still empty when the page opens restores without a dialog;
 *   6. with no GBModal the reply is kept rather than replaced silently;
 *   7. pending attachments also count as work in progress.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3829_mail_draft_restore_confirm_offline.js
 */

var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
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

function seedDraft(store, subject, body) {
    store.setItem(DRAFT_KEY, JSON.stringify({
        accountId: ACCOUNT,
        to: "ana@example.com",
        cc: "",
        bcc: "",
        recipients: {
            to: { tokens: [{ name: "", email: "ana@example.com", valid: true }], pending: "" },
            cc: { tokens: [], pending: "" },
            bcc: { tokens: [], pending: "" }
        },
        subject: subject || "Original",
        body: body || "<p>Alpha</p>",
        inReplyTo: "",
        draftId: "",
        updatedAt: "2026-12-14T00:00:00.000Z",
        attachments: []
    }));
}

function boot(options) {
    options = options || {};
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var ctx = sandbox.context;
    var store = options.store || makeStore();
    var modal = { calls: [], pending: [] };

    ctx.location = { origin: ORIGIN };
    ctx.localStorage = store;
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
    if (options.modal !== false) {
        ctx.GBModal = {
            confirm: function (message, config) {
                modal.calls.push({ message: message, options: config || {} });
                return new Promise(function (resolve) {
                    modal.pending.push(resolve);
                });
            }
        };
    }
    ctx.GBMailSanitize = { html: function (value) { return String(value || ""); } };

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
    thread.value = options.inReplyTo || "";
    var body = append("compose-body", "div");
    body.innerHTML = options.body || "";
    var account = append("compose-account", "select");
    account.value = ACCOUNT;
    var draftState = append("compose-draft-state", "div");
    append("compose-recipient-status", "div");
    var modalEl = append("compose-modal", "dialog");
    modalEl.close = function () {};
    ctx.closeCompose = function () {};
    ctx.showNotification = function () {};
    ctx.refreshMailList = function () {};
    ctx.__mailPendingAttachments = options.attachments || [];
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailAuthHeaders = function () { return { "Content-Type": "application/json" }; };
    ctx.fetch = function () {
        return Promise.resolve({
            ok: true,
            status: 200,
            json: function () { return Promise.resolve({ id: "draft-3829" }); },
            text: function () { return Promise.resolve(""); }
        });
    };
    ctx.mailFetch = ctx.fetch;

    h.load("mail/modules/06b_recipient_chips.js", sandbox);
    h.load("mail/modules/02a_drafts_attachments.js", sandbox);
    h.load("mail/modules/02e_drafts_recipients.js", sandbox);
    h.load("mail/modules/02d_drafts_server.js", sandbox);
    h.load("mail/modules/02b_drafts.js", sandbox);
    h.load("mail/modules/02b_drafts_restore.js", sandbox);

    function offerButton() {
        var nodes = draftState.children || [];
        for (var i = 0; i < nodes.length; i += 1) {
            if (String(nodes[i].tagName || "").toLowerCase() === "button") return nodes[i];
        }
        return null;
    }

    return {
        doc: doc,
        ctx: ctx,
        store: store,
        modal: modal,
        form: form,
        to: to,
        subject: subject,
        thread: thread,
        body: body,
        draftState: draftState,
        offerButton: offerButton,
        record: function () {
            var raw = store.getItem(DRAFT_KEY);
            return raw ? JSON.parse(raw) : null;
        },
        autosave: function () {
            (form._listeners.input || []).slice().forEach(function (handler) {
                handler({ target: body });
            });
        },
        flush: function (rounds) { h.flush(sandbox, rounds || 2); },
        begin: function () { ctx.GBMailDrafts.begin(); },
        clearComposer: function () {
            subject.value = "";
            thread.value = "";
            body.innerHTML = "";
            ctx.__mailPendingAttachments = [];
        }
    };
}

function openOffer(store) {
    var app = boot({
        store: store,
        subject: "Re: Invoice 4471",
        body: "<p>Beta reply in progress</p>",
        inReplyTo: "<message-4471@example>"
    });
    app.begin();
    app.flush(3);
    return settle().then(function () {
        assert(app.offerButton(), "the unsent draft is offered");
        assert(app.offerButton().textContent === "Restore draft",
            "the offer names the action: " + app.offerButton().textContent);
        return app;
    });
}

test("the confirmation waits before replacing the live reply", function () {
    var store = makeStore();
    seedDraft(store);
    return openOffer(store).then(function (app) {
        app.body.innerHTML = "<p>Beta reply in progress</p>";
        app.offerButton().click();
        assert(app.modal.calls.length === 1, "one explicit confirmation is asked");
        var call = app.modal.calls[0];
        assert(call.message.indexOf("Original") >= 0,
            "the question identifies the draft by subject: " + call.message);
        assert(call.options.title === "Replace the reply you are writing?",
            "the dialog has a title: " + call.options.title);
        assert(call.options.confirmLabel === "Replace with draft",
            "the accept label names the replacement: " + call.options.confirmLabel);
        assert(call.options.cancelLabel === "Keep writing reply",
            "the cancel label keeps the reply: " + call.options.cancelLabel);
        assert(call.options.destructive === true,
            "the reply-safe choice is the default (GBModal focuses Cancel)");
        assert(app.body.innerHTML.indexOf("Beta reply in progress") >= 0,
            "the reply stays while the question is open");
        assert(app.subject.value === "Re: Invoice 4471", "the reply subject stays");
        assert(app.thread.value === "<message-4471@example>", "the reply thread stays");
        assert(app.draftState.textContent.indexOf("Draft restored") < 0,
            "nothing claims a restore before the choice");
    });
});

test("declining keeps the reply and the offer, then accepting restores once", function () {
    var store = makeStore();
    seedDraft(store);
    var app;
    return openOffer(store).then(function (appRef) {
        app = appRef;
        app.body.innerHTML = "<p>Beta reply in progress</p>";
        app.offerButton().click();
        app.modal.pending.shift()(false);
        return settle();
    }).then(function () {
        assert(app.body.innerHTML.indexOf("Beta reply in progress") >= 0,
            "a declined switch keeps the reply body: " + app.body.innerHTML);
        assert(app.subject.value === "Re: Invoice 4471", "the reply subject is kept");
        assert(app.thread.value === "<message-4471@example>", "the threading is kept");
        assert(!app.to.value, "the reply recipients are untouched");
        assert(app.offerButton(), "the offer remains available for a deliberate switch");
        assert(app.draftState.textContent.indexOf("Draft restored") < 0,
            "a declined switch never claims the draft was restored");

        app.offerButton().click();
        assert(app.modal.calls.length === 2, "a second tap asks again");
        app.modal.pending.shift()(true);
        return settle();
    }).then(function () {
        assert(app.body.innerHTML === "<p>Alpha</p>",
            "only an accepted switch restores the draft body: " + app.body.innerHTML);
        assert(app.subject.value === "Original", "the accepted switch restores the subject");
        assert(app.thread.value === "", "the accepted switch restores its threading");
        assert(app.draftState.textContent === "Draft restored",
            "the restore is reported after the choice: " + app.draftState.textContent);
    });
});

test("a composer emptied after the offer restores without a dialog", function () {
    var store = makeStore();
    seedDraft(store);
    return openOffer(store).then(function (app) {
        app.clearComposer();
        app.offerButton().click();
        return settle().then(function () {
            assert(app.modal.calls.length === 0,
                "an empty composer has nothing to protect, so no question is shown");
            assert(app.body.innerHTML === "<p>Alpha</p>", "the draft is restored immediately");
            assert(app.subject.value === "Original", "the draft subject is restored immediately");
        });
    });
});

test("a composer empty at page open restores without a dialog", function () {
    var store = makeStore();
    seedDraft(store);
    var app = boot({ store: store });
    app.begin();
    app.flush(3);
    return settle().then(function () {
        assert(app.modal.calls.length === 0, "a fresh page never asks to replace nothing");
        assert(app.body.innerHTML === "<p>Alpha</p>", "the draft is restored on open");
        assert(app.draftState.textContent === "Draft restored", "the restore is reported");
    });
});

test("without GBModal the reply is kept instead of replaced", function () {
    var store = makeStore();
    seedDraft(store);
    var app = boot({
        store: store,
        modal: false,
        subject: "Re: Contract",
        body: "<p>Draft answer</p>",
        inReplyTo: "<contract@example>"
    });
    app.begin();
    app.flush(3);
    return settle().then(function () {
        assert(app.offerButton(), "the offer is shown");
        app.offerButton().click();
        return settle();
    }).then(function () {
        assert(app.body.innerHTML.indexOf("Draft answer") >= 0,
            "no modal means no explicit choice, so the reply stays: " + app.body.innerHTML);
        assert(app.subject.value === "Re: Contract", "the reply subject stays");
        assert(app.ctx._nativeConfirm === 0, "the suite never falls back to window.confirm()");
    });
});

test("an attachment in the reply also requires the confirmation", function () {
    var store = makeStore();
    seedDraft(store);
    var app = boot({
        store: store,
        subject: "Re: Files",
        body: "<p>See attached</p>",
        inReplyTo: "<files@example>",
        attachments: [{ name: "quote.pdf", type: "application/pdf", size: 12 }]
    });
    app.begin();
    app.flush(3);
    return settle().then(function () {
        app.clearComposer();
        app.ctx.__mailPendingAttachments = [{ name: "quote.pdf", type: "application/pdf", size: 12 }];
        app.offerButton().click();
        assert(app.modal.calls.length === 1,
            "files already chosen for the reply are work in progress");
        app.modal.pending.shift()(false);
        return settle();
    }).then(function () {
        assert(app.ctx.__mailPendingAttachments.length === 1,
            "declining keeps the attached file with the reply");
        assert(app.body.innerHTML === "", "the reply text was already empty and stays so");
    });
});

test("an autosave queued while the composer opens cannot overwrite the offered draft", function () {
    var store = makeStore();
    seedDraft(store);
    var app = boot({ store: store });
    var modal = app.doc.getElementById("compose-modal");
    // openCompose() resets the chips before GBMailDrafts.begin() runs; that
    // reset dispatches gb-recipients-changed and queues the autosave.
    modal.setAttribute("open", "");
    app.autosave();
    app.begin();
    app.subject.value = "Re: Invoice 4471";
    app.thread.value = "<message-4471@example>";
    app.body.innerHTML = "<p>Beta reply in progress</p>";
    app.flush(4);
    return settle().then(function () {
        assert(app.offerButton(), "the earlier draft is offered promptly");
        var record = app.record();
        assert(record && record.subject === "Original",
            "the queued autosave did not replace the offered draft: " + (record && record.subject));
        assert(app.draftState.textContent.indexOf("Draft restored") < 0,
            "the queued autosave did not claim a restore");
    });
});

test("the restore offer survives the autosave timer without overwriting the stored draft", function () {
    var store = makeStore();
    seedDraft(store);
    var app;
    return openOffer(store).then(function (appRef) {
        app = appRef;
        app.body.innerHTML = "<p>Beta reply in progress</p>";
        // The recipient chips and the form dispatch this while a reply fills.
        app.autosave();
        app.flush(4);
        return settle();
    }).then(function () {
        var record = app.record();
        assert(record, "the offered draft is still stored");
        assert(record.subject === "Original",
            "opening the reply did not overwrite the offered draft: " + record.subject);
        assert(app.offerButton(), "the restore offer survives the autosave timer");
        assert(app.offerButton().textContent === "Restore draft",
            "the surviving offer keeps its action: " + app.offerButton().textContent);
        assert(app.draftState.textContent.indexOf("Draft restored") < 0,
            "autosave did not claim the offer was restored");
    });
});

test("the restore decision ships with the composer and all locale catalogs", function () {
    var root = path.resolve(__dirname, "../../../..");
    var html = fs.readFileSync(path.join(root, "botui/ui/suite/mail/mail.html"), "utf8");
    assert(html.indexOf("02b_drafts_restore.js") >= 0, "the composer loads the decision module");
    assert(html.indexOf("02b_drafts.js?v=6") >= 0, "the changed draft module is cache-busted");
    assert(html.indexOf("gb-modal.js") >= 0, "the suite confirmation dialog is loaded");
    assert(html.indexOf("02b_drafts.js") < html.indexOf("02b_drafts_restore.js"),
        "the decision module loads after the draft module");
    assert(html.indexOf("gb-modal.js") < html.indexOf("02b_drafts_restore.js"),
        "the dialog is available before the draft modules run");

    var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    var keys = ["mail-draft-replace-title", "mail-draft-replace-message",
        "mail-draft-replace-confirm", "mail-draft-replace-cancel"];
    locales.forEach(function (locale) {
        var catalog = fs.readFileSync(path.join(root, "botlib/locales", locale, "email.ftl"), "utf8");
        keys.forEach(function (key) {
            assert(catalog.indexOf(key + " =") >= 0, locale + " carries " + key);
        });
    });

    var source = fs.readFileSync(
        path.join(root, "botui/ui/suite/mail/modules/02b_drafts.js"), "utf8");
    assert(source.indexOf("window.GBMailDraftRestore") >= 0 &&
        source.indexOf("restore.request(data, function ()") >= 0,
        "the offer button delegates the click-time decision");
    assert(source.indexOf("button.addEventListener(\"click\", function () {\n            apply(data);") < 0,
        "the offer button no longer applies the draft directly");
});

h.finish();
