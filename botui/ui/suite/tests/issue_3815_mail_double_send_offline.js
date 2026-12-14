#!/usr/bin/env node
"use strict";

/*
 * #3815 — two taps on Send 80 ms apart produced two outgoing requests for the
 * same draft. A slow `/api/email/send` left the Send control enabled and every
 * submit event started its own asynchronous chain.
 *
 * Runs the shipped `mail/modules/01_compose.js` in the shared tiny-DOM VM with
 * a delayed transport double and asserts:
 *   1. rapid repeated submits produce exactly one `/api/email/send`;
 *   2. a failed send re-enables Send, reports the error and keeps the draft
 *      text so the user can send again;
 *   3. a new compose instance can send (the guard is per instance, not global).
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3815_mail_double_send_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var UNIQUE = "3815 unique newest text";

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
    return node;
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { sends: [], resolvers: [], closes: 0, notices: [], draftsBegun: 0 };

    var form = element(doc, "compose-form", "form");
    var to = element(doc, "compose-to", "input");
    to.value = "ana@example.com";
    var subject = element(doc, "compose-subject", "input");
    subject.value = "Issue 3815 subject";
    var body = element(doc, "compose-body");
    body.innerHTML = "<p>" + UNIQUE + "</p>";
    element(doc, "compose-body-hidden", "input").value = "";
    element(doc, "compose-in-reply-to", "input").value = "";
    var account = element(doc, "compose-account", "select");
    account.value = "account-1";
    var status = element(doc, "compose-status");
    var modal = element(doc, "compose-modal");
    modal.close = function () { state.closes += 1; };

    // The real template renders `<button type="submit">Send</button>`.
    var sendButton = doc.createElement("button");
    sendButton.setAttribute("type", "submit");
    sendButton.textContent = "Send";
    form.appendChild(sendButton);
    doc.querySelector = function (selector) {
        if (String(selector).indexOf('compose-form') >= 0 &&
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

    ctx.mailSessionReady = function () { return Promise.resolve(); };
    ctx.mailHasSession = function () { return false; };
    ctx.mailAuthHeaders = function () { return {}; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailFetch = function (url, init) {
        var target = String(url);
        if (target.indexOf("/api/email/send") === 0) {
            state.sends.push({ url: target, body: init && init.body ? JSON.parse(init.body) : null });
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
    ctx.GBRecipientChips = {
        hasInvalid: function () { return []; },
        valueFor: function (name) { return name === "to" ? "ana@example.com" : ""; },
        reset: function () {},
    };
    ctx.GBMailDrafts = {
        begin: function () { state.draftsBegun += 1; },
        forget: function () {},
        clear: function () {},
    };
    ctx.__mailPendingAttachments = [];

    load("mail/modules/01_compose.js", sandbox);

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

    return {
        ctx: ctx,
        state: state,
        form: form,
        to: to,
        subject: subject,
        body: body,
        status: status,
        sendButton: sendButton,
        fire: fire,
        settle: settle,
        resolveNext: resolveNext,
        sends: function () { return state.sends; },
    };
}

test("rapid submits during one pending send post exactly one /api/email/send", function () {
    var app = boot();
    app.fire();
    assert(app.sendButton.disabled === true,
        "Send is disabled as soon as the first attempt starts");
    return app.settle().then(function () {
        assert(app.state.sends.length === 1, "the first activation starts the request");
        // Second and third taps arrive while the transport is still pending.
        app.fire();
        app.fire();
        return app.settle();
    }).then(function () {
        assert(app.state.sends.length === 1,
            "repeated taps during the pending send do not add a request");
        assert(app.state.sends[0].body.subject === "Issue 3815 subject",
            "the single request carries the intended message");
        assert(app.sendButton.disabled === true,
            "Send stays disabled until the request resolves");
        return app.resolveNext(true);
    }).then(function () {
        assert(app.state.closes === 1, "the accepted send dismisses the composer once");
        assert(app.sendButton.disabled === false,
            "the control is usable again for the next compose instance");
    });
});

test("a failed send re-enables Send and keeps the message intact", function () {
    var app = boot();
    app.fire();
    return app.settle().then(function () {
        assert(app.state.sends.length === 1, "the send request started");
        app.fire();
        return app.settle();
    }).then(function () {
        assert(app.state.sends.length === 1,
            "the second tap is still ignored while the first request is pending");
        return app.resolveNext(false, "smtp refused the message");
    }).then(function () {
        assert(app.sendButton.disabled === false,
            "a definite failure re-enables the Send control");
        assert(app.sendButton.getAttribute("aria-busy") === null,
            "the pending aria state is cleared");
        assert(app.state.closes === 0, "the composer stays open after a failure");
        assert(app.status.textContent.indexOf("Failed to send email") >= 0,
            "the failure is reported: " + app.status.textContent);
        assert(app.body.innerHTML.indexOf(UNIQUE) >= 0,
            "the body is still in the composer");
        assert(app.subject.value === "Issue 3815 subject",
            "the subject is still in the composer");
        assert(app.to.value === "ana@example.com",
            "the recipient is still in the composer");
        // The content survived, so the same message can be retried.
        app.fire();
        return app.settle();
    }).then(function () {
        assert(app.state.sends.length === 2,
            "a new submit after the failure starts exactly one new request");
        return app.resolveNext(true);
    }).then(function () {
        assert(app.state.closes === 1, "the retried send completes once");
    });
});

test("a new compose instance can send again", function () {
    var app = boot();
    app.fire();
    return app.settle().then(function () {
        return app.resolveNext(true);
    }).then(function () {
        assert(app.state.closes === 1, "the first message was sent once");
        app.ctx.openCompose();
        return app.settle();
    }).then(function () {
        assert(app.sendButton.disabled === false,
            "opening a new compose clears the previous send state");
        app.subject.value = "Issue 3815 second subject";
        app.body.innerHTML = "<p>second message</p>";
        app.fire();
        return app.settle();
    }).then(function () {
        assert(app.state.sends.length === 2,
            "the new compose instance starts its own send request");
        assert(app.state.sends[1].body.subject === "Issue 3815 second subject",
            "the second request is the new message, not a replay of the first");
        return app.resolveNext(true);
    }).then(function () {
        assert(app.state.closes === 2, "each intentional send completes once");
    });
});

h.finish();
