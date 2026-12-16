#!/usr/bin/env node
"use strict";

/*
 * #3816 — after a successful Send, "New message" came back with the sent
 * recipient, subject and body already filled, and the sent attachment chips
 * still on screen.
 *
 * The composer clears its fields when it closes, but `02b_drafts.js` snapshots
 * the composer on the dialog `close` event. With a successful send the fields
 * were still populated at that moment, so the snapshot written right after
 * `forget()` cleared the draft store put the sent message back, and the next
 * `begin()` restored it. Attachment chips were never cleared by `openCompose`.
 *
 * Runs the shipped `01_compose.js`, `02a_drafts_attachments.js` and
 * `02b_drafts.js` in the shared tiny-DOM VM and asserts:
 *   1. a successful send empties the model before the dialog closes, so
 *      reopening starts with empty To/Subject/Body, no pending attachments and
 *      no attachment chips;
 *   2. the close-time local snapshot cannot carry the sent message either;
 *   3. a failed send keeps recipient, subject, body and attachments so the
 *      message can be retried.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3816_mail_new_after_send_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var SENT_TO = "ana@example.com";
var SENT_SUBJECT = "Issue 3816 sent subject";
var SENT_BODY = "3816 unique sent body";

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 24); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function element(doc, id, tag) {
    var node = doc.createElement(tag || "div");
    node.id = id;
    doc.body.appendChild(node);
    doc._ids[id] = node;
    return node;
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { sends: [], resolvers: [], closes: 0, notices: [] };
    var store = {};

    var form = element(doc, "compose-form", "form");
    var to = element(doc, "compose-to", "input");
    to.value = SENT_TO;
    var cc = element(doc, "compose-cc", "input");
    var bcc = element(doc, "compose-bcc", "input");
    var subject = element(doc, "compose-subject", "input");
    subject.value = SENT_SUBJECT;
    var inReplyTo = element(doc, "compose-in-reply-to", "input");
    inReplyTo.value = "";
    var body = element(doc, "compose-body");
    body.innerHTML = "<p>" + SENT_BODY + "</p>";
    element(doc, "compose-body-hidden", "input").value = "";
    var account = element(doc, "compose-account", "select");
    account.value = "account-1";
    var status = element(doc, "compose-status");
    element(doc, "compose-recipient-status");
    element(doc, "compose-draft-state");
    var attachments = element(doc, "compose-attachments");
    // The tiny DOM has no replaceChildren; model the browser method so the
    // shipped reset path can clear the chip list.
    attachments.replaceChildren = function () {
        this.children.length = 0;
        this.firstChild = null;
    };
    var modal = element(doc, "compose-modal");
    modal.open = false;

    var sendButton = doc.createElement("button");
    sendButton.setAttribute("type", "submit");
    sendButton.textContent = "Send";
    form.appendChild(sendButton);
    doc.querySelector = function (selector) {
        if (String(selector).indexOf("compose-form") >= 0 &&
            String(selector).indexOf("submit") >= 0) {
            return sendButton;
        }
        return null;
    };
    form.querySelector = function (selector) {
        if (selector === 'button[type="submit"]' || selector === '[type="submit"]') {
            return sendButton;
        }
        return null;
    };

    /* The real dialog fires `close` as a task after close(). Firing the bound
     * listeners here is the same contract `02b_drafts.js` relies on. */
    modal.showModal = function () { modal.open = true; };
    modal.close = function () {
        state.closes += 1;
        modal.open = false;
        (modal._listeners.close || []).slice().forEach(function (handler) {
            handler({ target: modal });
        });
    };

    ctx.location = { origin: "https://mail.example", search: "" };
    ctx.localStorage = {
        setItem: function (key, value) { store[key] = String(value); },
        getItem: function (key) {
            return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
        },
        removeItem: function (key) { delete store[key]; },
    };
    ctx.GBRecipientChips = {
        hasInvalid: function () { return []; },
        valueFor: function (name) {
            var field = doc.getElementById("compose-" + name);
            return field && field.value ? field.value : "";
        },
        setValues: function (values) {
            ["to", "cc", "bcc"].forEach(function (name) {
                var field = doc.getElementById("compose-" + name);
                if (field) field.value = values && values[name] ? values[name] : "";
            });
        },
        reset: function () {
            ["compose-to", "compose-cc", "compose-bcc"].forEach(function (id) {
                var field = doc.getElementById(id);
                if (field) field.value = "";
            });
        },
        syncInput: function () {},
    };
    ctx.GBMailSanitize = { html: function (value) { return String(value || ""); } };
    ctx.GBMailDraftsServer = {
        save: function () { return Promise.resolve({ row: { id: "draft-3816" }, copied: false }); },
        remove: function () { return Promise.resolve(true); },
        headers: function () { return { "Content-Type": "application/json" }; },
    };

    /* Attachment stand-ins: enough for `pendingAttachmentPayload` to encode the
     * selected file and for the composer to mail it. */
    function FakeReader() { this.result = null; this.onload = null; this.onerror = null; }
    FakeReader.prototype.readAsDataURL = function (blob) {
        this.result = "data:" + (blob.type || "application/octet-stream") + ";base64,AAAA";
        var reader = this;
        return Promise.resolve().then(function () {
            if (typeof reader.onload === "function") reader.onload();
        });
    };
    ctx.FileReader = FakeReader;

    ctx.mailSessionReady = function () { return Promise.resolve(); };
    ctx.mailHasSession = function () { return false; };
    ctx.mailAuthHeaders = function () { return {}; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailFetch = function (url, init) {
        var target = String(url);
        if (target.indexOf("/api/email/send") === 0) {
            state.sends.push({
                url: target,
                body: init && init.body ? JSON.parse(init.body) : null,
            });
            return new Promise(function (resolve) { state.resolvers.push(resolve); });
        }
        return Promise.resolve({
            ok: false,
            status: 404,
            json: function () { return Promise.resolve({ data: [] }); },
            text: function () { return Promise.resolve(""); },
        });
    };
    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };
    ctx.refreshMailList = function () {};

    // The composer ships the attachment chip UI; #3816 only needs a chip that
    // is visibly present in the composer's list.
    function renderChip(file) {
        var chip = doc.createElement("div");
        chip.className = "attachment-chip";
        var label = doc.createElement("span");
        label.textContent = file.name;
        chip.appendChild(label);
        attachments.appendChild(chip);
        return chip;
    }

    load("mail/modules/01_compose.js", sandbox);
    load("mail/modules/02a_drafts_attachments.js", sandbox);
    load("mail/modules/02b_drafts.js", sandbox);

    var handlers = doc._listeners.submit || [];
    assert(handlers.length === 1, "the composer binds exactly one submit handler");

    function fire() {
        handlers[0]({
            target: form,
            preventDefault: function () {},
            stopPropagation: function () {},
        });
    }

    function resolveNext(ok, detail) {
        var resolve = state.resolvers.shift();
        assert(resolve, "a send request is in flight");
        resolve({
            ok: ok,
            status: ok ? 200 : 500,
            json: function () { return Promise.resolve({}); },
            text: function () { return Promise.resolve(String(detail || "")); },
        });
        return settle();
    }

    function addAttachment(name) {
        var file = { name: name, type: "application/pdf", size: 4 };
        if (!Array.isArray(ctx.__mailPendingAttachments)) ctx.__mailPendingAttachments = [];
        ctx.__mailPendingAttachments.push(file);
        renderChip(file);
        return file;
    }

    function storedSnapshot() {
        var key = "gb-mail-draft:https://mail.example:account-1";
        return store[key] ? JSON.parse(store[key]) : null;
    }

    return {
        ctx: ctx,
        sandbox: sandbox,
        state: state,
        doc: doc,
        form: form,
        to: to,
        cc: cc,
        bcc: bcc,
        subject: subject,
        body: body,
        status: status,
        attachments: attachments,
        modal: modal,
        store: store,
        sendButton: sendButton,
        fire: fire,
        resolveNext: resolveNext,
        addAttachment: addAttachment,
        storedSnapshot: storedSnapshot,
        settle: settle,
    };
}

function openNewMessage(app) {
    app.ctx.openCompose();
    // `GBMailDrafts.begin()` restores a stored draft 60 ms after opening.
    h.flush(app.sandbox, 2);
    return app.settle();
}

test("successful send: New message starts with empty To/Subject/Body and no attachments", function () {
    var app = boot();
    app.addAttachment("report.pdf");
    app.fire();
    return app.settle().then(function () {
        assert(app.state.sends.length === 1, "the message was sent once");
        var payload = app.state.sends[0].body;
        assert(payload.subject === SENT_SUBJECT, "the sent request carries the subject");
        assert(Array.isArray(payload.attachments) && payload.attachments.length === 1,
            "the sent request carries the attachment");
        return app.resolveNext(true);
    }).then(function () {
        assert(app.state.closes === 1, "the accepted send dismisses the composer");
        return openNewMessage(app);
    }).then(function () {
        assert(app.to.value === "", "reopening shows an empty To");
        assert(app.cc.value === "" && app.bcc.value === "",
            "reopening shows empty Cc/Bcc");
        assert(app.subject.value === "", "reopening shows an empty Subject");
        assert(app.body.innerHTML === "", "reopening shows an empty Body");
        assert((app.ctx.__mailPendingAttachments || []).length === 0,
            "reopening starts with no pending attachments");
        assert((app.attachments.children || []).length === 0,
            "reopening starts with no attachment chips");
        assert(app.modal.open === true, "the new message dialog is open");
        // The composer is emptied before the dialog closes, so the close-time
        // draft snapshot has nothing that could bring the sent message back.
        var snapshot = app.storedSnapshot();
        if (snapshot) {
            assert(!snapshot.to && !snapshot.subject && !snapshot.body,
                "the close-time local snapshot does not keep the sent message");
            assert(!(snapshot.attachments || []).length,
                "the close-time local snapshot does not keep the sent attachments");
        }
    });
});

test("failed send: recipient, subject, body and attachments are preserved", function () {
    var app = boot();
    app.addAttachment("report.pdf");
    app.fire();
    return app.settle().then(function () {
        assert(app.state.sends.length === 1, "the send request started");
        return app.resolveNext(false, "smtp refused the message");
    }).then(function () {
        assert(app.state.closes === 0, "the composer stays open after a failure");
        assert(app.to.value === SENT_TO, "the recipient is kept for a retry");
        assert(app.subject.value === SENT_SUBJECT, "the subject is kept for a retry");
        assert(app.body.innerHTML.indexOf(SENT_BODY) >= 0, "the body is kept for a retry");
        assert((app.ctx.__mailPendingAttachments || []).length === 1,
            "the pending attachment is kept for a retry");
        assert((app.attachments.children || []).length === 1,
            "the attachment chip is kept for a retry");
        assert(app.status.textContent.indexOf("Failed to send email") >= 0,
            "the failure is reported: " + app.status.textContent);
        assert(app.sendButton.disabled === false,
            "Send is usable again after a definite failure");
    });
});

test("a send retried after a failure still clears the composer on success", function () {
    var app = boot();
    app.fire();
    return app.settle().then(function () {
        return app.resolveNext(false, "smtp refused the message");
    }).then(function () {
        app.fire();
        return app.settle();
    }).then(function () {
        assert(app.state.sends.length === 2, "the retry starts exactly one new request");
        return app.resolveNext(true);
    }).then(function () {
        assert(app.state.closes === 1, "the retried send completes once");
        return openNewMessage(app);
    }).then(function () {
        assert(app.to.value === "" && app.subject.value === "",
            "the retry success leaves the next compose empty");
        assert(app.body.innerHTML === "", "the next compose has an empty body");
    });
});

h.finish();
