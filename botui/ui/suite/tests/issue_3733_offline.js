#!/usr/bin/env node
"use strict";

/*
 * #3733 — Mail sent the message without any attachments when one selected file
 * became unreadable before Send. The compose path caught the FileReader failure
 * with `.catch(function () { return []; })`, so every attachment was dropped and
 * `/api/email/send` received no `attachments` key.
 *
 * Runs the shipped `mail/modules/01_compose.js` in a tiny DOM/VM. A mixed
 * selection (one readable file plus one whose FileReader fires `onerror`) must:
 *   1. block the send — no `/api/email/send` request;
 *   2. keep the composer open and the pending attachments in place;
 *   3. surface an error that names the unreadable file and says it was not sent.
 *
 * A control case with only readable files proves the normal attachment payload
 * still travels. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3733_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 60); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function boot(files) {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { sends: [], closes: 0, notices: [] };

    function element(id, tag) {
        var node = doc.createElement(tag || "div");
        node.id = id;
        doc.body.appendChild(node);
        return node;
    }

    var form = element("compose-form", "form");
    var body = element("compose-body");
    body.innerHTML = "<p>hello</p>";
    element("compose-body-hidden", "input");
    element("compose-subject", "input").value = "Subject";
    var account = element("compose-account", "select");
    account.value = "account-1";
    var status = element("compose-status");
    var modal = element("compose-modal");
    modal.close = function () { state.closes += 1; };

    ctx.FileReader = function () {
        this.result = null;
        this.error = null;
        this.onload = null;
        this.onerror = null;
    };
    ctx.FileReader.prototype.readAsDataURL = function (file) {
        var reader = this;
        return Promise.resolve().then(function () {
            if (file && file.unreadable) {
                reader.error = new Error("NotReadableError");
                if (typeof reader.onerror === "function") reader.onerror();
                return;
            }
            reader.result = "data:" + (file.type || "application/octet-stream") +
                ";base64," + (file.base64 || "aGk=");
            if (typeof reader.onload === "function") reader.onload();
        });
    };

    ctx.mailSessionReady = function () { return Promise.resolve(); };
    ctx.mailHasSession = function () { return false; };
    ctx.mailFetch = function (url, init) {
        state.sends.push({
            url: String(url),
            body: init && init.body ? JSON.parse(init.body) : null,
        });
        return Promise.resolve({
            ok: true,
            status: 200,
            text: function () { return Promise.resolve(""); },
        });
    };
    ctx.mailAuthHeaders = function () { return {}; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };
    ctx.refreshMailList = function () {};
    ctx.GBRecipientChips = {
        hasInvalid: function () { return []; },
        valueFor: function (field) { return field === "to" ? "ana@example.com" : ""; },
    };
    ctx.__mailPendingAttachments = files;

    load("mail/modules/01_compose.js", sandbox);

    var handlers = doc._listeners.submit || [];
    assert(handlers.length === 1, "the composer binds exactly one submit handler");

    function submit() {
        handlers[0]({
            target: form,
            preventDefault: function () {},
            stopPropagation: function () {},
        });
        return settle().then(function () { return state; });
    }

    return { ctx: ctx, state: state, status: status, submit: submit };
}

test("one unreadable file among valid ones blocks the send and is named", function () {
    var valid = { name: "report.pdf", type: "application/pdf", size: 11, base64: "cmVwb3J0" };
    var broken = { name: "gone.pdf", type: "application/pdf", size: 12, unreadable: true };
    var compose = boot([valid, broken]);
    return compose.submit().then(function (state) {
        assert(state.sends.length === 0, "no send request is made without the attachments");
        assert(state.closes === 0, "the composer stays open for the user to fix it");
        assert(compose.status.textContent.indexOf("gone.pdf") >= 0,
            "the error names the unreadable file");
        assert(compose.status.textContent.indexOf("not sent") >= 0,
            "the error says the message was not sent");
        assert(compose.ctx.__mailPendingAttachments.length === 2,
            "both selected files stay in the composer");
        assert(state.notices.length > 0 && state.notices[state.notices.length - 1].kind === "error",
            "the failure is surfaced as an error notification");
    });
});

test("readable attachments still travel with the send", function () {
    var first = { name: "report.pdf", type: "application/pdf", size: 11, base64: "cmVwb3J0" };
    var second = { name: "photo.png", type: "image/png", size: 8, base64: "aW1n" };
    var compose = boot([first, second]);
    return compose.submit().then(function (state) {
        assert(state.sends.length === 1, "the message is sent once");
        var payload = state.sends[0].body;
        assert(Array.isArray(payload.attachments) && payload.attachments.length === 2,
            "both readable attachments are in the payload");
        assert(payload.attachments[0].filename === "report.pdf" &&
            payload.attachments[1].filename === "photo.png",
            "each attachment keeps its file name");
        assert(compose.ctx.__mailPendingAttachments.length === 0,
            "a successful send clears the pending attachments");
    });
});

h.finish();
