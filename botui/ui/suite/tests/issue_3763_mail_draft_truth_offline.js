#!/usr/bin/env node
"use strict";

/*
 * #3763 — Mail reported "Draft kept on this device" after localStorage threw.
 *
 * The debounce path treated the in-memory snapshot as proof of persistence:
 * `writeLocal` swallowed a quota error and `scheduleLocalSave` overwrote the
 * error with the success status. Save/minimize could then close the composer
 * with no durable copy anywhere. This runs the shipped draft module in the
 * shared tiny-DOM VM and asserts:
 *   1. a throwing storage never reports "kept"; it shows an error + retry;
 *   2. the retry reports success only after the write actually succeeds;
 *   3. Save Draft and Minimize keep the composer when neither the device nor
 *      the server has the text;
 *   4. a real server save is still a durable success even if storage fails.
 *
 * Run: node botui/ui/suite/tests/issue_3763_mail_draft_truth_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var UNIQUE = "3763 unique newest text";

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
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

function boot(options) {
    var settings = options || {};
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = {
        failWrites: settings.failWrites !== false,
        failServer: settings.failServer !== false,
        writes: 0,
        storedKey: null,
        storedValue: null,
        serverSaves: [],
        closes: 0,
    };

    ctx.location = { origin: "https://mail.example" };
    ctx.console = {
        debug: function () {},
        warn: function () {},
        error: console.error,
        log: console.log,
    };
    ctx.localStorage = {
        setItem: function (key, value) {
            if (state.failWrites) {
                var error = new Error("QuotaExceededError");
                error.name = "QuotaExceededError";
                throw error;
            }
            state.writes += 1;
            state.storedKey = key;
            state.storedValue = String(value);
        },
        getItem: function (key) {
            return state.storedKey === key ? state.storedValue : null;
        },
        removeItem: function (key) {
            if (state.storedKey === key) {
                state.storedKey = null;
                state.storedValue = null;
            }
        },
    };

    var form = element(doc, "compose-form", "form");
    element(doc, "compose-to", "input").value = "";
    var account = element(doc, "compose-account", "select");
    account.value = "account-1";
    element(doc, "compose-subject", "input").value = "Issue 3763 subject";
    element(doc, "compose-in-reply-to", "input").value = "";
    var body = element(doc, "compose-body");
    body.innerHTML = "<p>" + UNIQUE + "</p>";
    var draftState = element(doc, "compose-draft-state");
    element(doc, "compose-modal");

    ctx.GBRecipientChips = {
        valueFor: function (name) {
            return name === "to" ? "ana@example.com" : "";
        },
        setValues: function () {},
        reset: function () {},
        syncInput: function () {},
    };
    ctx.GBMailDraftAttachments = {
        meta: function () { return Promise.resolve([]); },
        restore: function () {},
    };
    ctx.GBMailSanitize = { html: function (value) { return value; } };
    ctx.GBMailDraftsServer = {
        save: function (data) {
            state.serverSaves.push(data);
            if (state.failServer) return Promise.reject({ status: 0 });
            form.setAttribute("data-draft-id", "draft-1");
            return Promise.resolve({ row: { id: "draft-1" }, copied: false });
        },
        remove: function () { return Promise.resolve(true); },
    };
    ctx.closeCompose = function () { state.closes += 1; };

    load("mail/modules/02e_drafts_recipients.js", sandbox);
    load("mail/modules/02b_drafts.js", sandbox);

    function debounce() {
        var handlers = form._listeners.input || [];
        assert(handlers.length === 1, "the composer binds one input handler");
        handlers[0]({ target: form });
        h.flush(sandbox, 1);
        return settle();
    }

    function retryButton() {
        return (draftState.children || []).filter(function (child) {
            return child.getAttribute && child.getAttribute("data-mail-draft-retry") === "1";
        })[0] || null;
    }

    return {
        ctx: ctx,
        state: state,
        form: form,
        body: body,
        status: draftState,
        debounce: debounce,
        retryButton: retryButton,
        stored: function () {
            return state.storedValue ? JSON.parse(state.storedValue) : null;
        },
    };
}

test("failed local storage shows an error and retry, never a kept status", function () {
    var app = boot({ failWrites: true });
    return app.debounce().then(function () {
        assert(app.status.dataset.kind === "error", "the status stays an error after the debounce");
        assert(app.status.textContent.indexOf("not kept") >= 0,
            "the message says the draft was not kept: " + app.status.textContent);
        assert(app.status.textContent.indexOf("Draft kept") < 0,
            "the false kept message is gone");
        assert(app.retryButton(), "a retry action is offered");
        assert(app.state.writes === 0, "no write was recorded by the throwing storage");
        assert(app.body.innerHTML.indexOf(UNIQUE) >= 0,
            "the newest composer text is still present");
    });
});

test("retry reports kept only after the storage write succeeds", function () {
    var app = boot({ failWrites: true });
    return app.debounce().then(function () {
        var retry = app.retryButton();
        assert(retry, "the failure exposes a retry action");
        assert(app.status.textContent.indexOf("Draft kept") < 0,
            "the first failure did not claim the draft was kept");

        app.state.failWrites = false;
        retry.click();
        return settle().then(function () {
            assert(app.status.dataset.kind === "saved", "the retry reports the saved state");
            assert(app.status.textContent.indexOf("Draft kept on this device") >= 0,
                "the retry reports the confirmed local copy");
            assert(app.retryButton() === null, "the retry action disappears after success");
            assert(app.state.writes === 1, "exactly one real write happened");
            var saved = app.stored();
            assert(saved && saved.body.indexOf(UNIQUE) >= 0,
                "the stored snapshot contains the newest body");
            assert(saved && saved.subject === "Issue 3763 subject",
                "the stored snapshot keeps the subject");
            assert(app.form.getAttribute("data-draft-id") === null,
                "the local snapshot is not mistaken for a server draft id");
        });
    });
});

test("Save Draft and Minimize keep the composer when nothing was stored", function () {
    var app = boot({ failWrites: true, failServer: true });
    return app.ctx.GBMailDrafts.save(true).then(function (saved) {
        assert(saved === false, "Save Draft reports that no server copy exists");
        assert(app.state.closes === 0, "Save Draft does not close the composer");
        assert(app.status.dataset.kind === "error", "Save Draft leaves the error visible");
        assert(app.status.textContent.indexOf("not kept") >= 0,
            "Save Draft names the missing durable copy: " + app.status.textContent);
        assert(app.retryButton(), "Save Draft offers the storage retry");
        assert(app.body.innerHTML.indexOf(UNIQUE) >= 0,
            "Save Draft keeps the newest text in the composer");
        return app.ctx.GBMailDrafts.minimize();
    }).then(function () {
        assert(app.state.closes === 0,
            "Minimize does not hide the only copy of the text");
        assert(app.status.dataset.kind === "error",
            "Minimize leaves the not-kept error visible");
        assert(app.body.innerHTML.indexOf(UNIQUE) >= 0,
            "Minimize keeps the newest text available");
    });
});

test("a real server save is durable even when local storage throws", function () {
    var app = boot({ failWrites: true, failServer: false });
    return app.ctx.GBMailDrafts.save(true).then(function (saved) {
        assert(saved === true, "the acknowledged server save reports success");
        assert(app.status.dataset.kind === "success",
            "the status is the server-save success, not a local failure");
        assert(app.status.textContent.indexOf("Draft saved") >= 0,
            "the acknowledged server copy is named: " + app.status.textContent);
        assert(app.retryButton() === null, "no storage retry is shown for a server success");
        assert(app.state.serverSaves.length === 1, "the draft was sent to the server once");
        assert(app.state.closes === 0, "Save Draft still does not close the composer");
        return app.ctx.GBMailDrafts.minimize();
    }).then(function () {
        assert(app.state.closes === 1,
            "Minimize may close once the server holds the draft");
        assert(app.body.innerHTML.indexOf(UNIQUE) >= 0,
            "the composer content is unchanged by the save");
    });
});

h.finish();
