#!/usr/bin/env node
"use strict";

/*
 * #3888 — Automatic Replies announced "saved" before any write finished and
 * closed the dialog even when the request failed. The shipped module now owns
 * the save: it keeps every value, waits for the server, and only closes and
 * announces after a response repeats `persisted: true`.
 *
 * Runs the shipped `mail/modules/02g_autoresponder_validation.js` in the
 * shared tiny-DOM VM with a controlled fetch. No server, browser, database or
 * cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3888_mail_autoreply_save_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function settle() {
    var promise = Promise.resolve();
    for (var i = 0; i < 25; i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function input(doc, id, name, value, type, checked) {
    var el = doc.createElement("input");
    if (id) el.id = id;
    el.name = name;
    el.type = type || "text";
    el.value = value == null ? "" : value;
    el.checked = checked === true;
    return el;
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var raw = sandbox.raw;
    var state = { requests: [], resolvers: [], notices: [], closed: 0 };

    var content = doc.createElement("div");
    content.className = "modal-content";
    doc.body.appendChild(content);

    var form = doc.createElement("form");
    form.id = "autoresponder-form";
    content.appendChild(form);

    var enabled = input(doc, "autoresponder-enabled", "enabled", "on", "checkbox", true);
    var start = input(doc, "autoresponder-start", "start_date", "", "datetime-local");
    var end = input(doc, "autoresponder-end", "end_date", "", "datetime-local");
    var subject = input(doc, null, "subject", "Away", "text");
    var body = doc.createElement("textarea");
    body.id = "autoresponder-body";
    body.name = "body";
    body.value = "I am away until Monday.";
    var internal = input(doc, null, "internal_only", "on", "checkbox", false);

    var fields = [enabled, start, end, subject, body, internal];
    fields.forEach(function (field) {
        form.appendChild(field);
    });
    form._fields = fields;

    raw.FormData = function (owner) {
        this.entries = [];
        (owner._fields || []).forEach(function (field) {
            if (field.type === "checkbox" && !field.checked) return;
            this.entries.push([field.name, field.value]);
        }, this);
        this.get = function (name) {
            for (var i = 0; i < this.entries.length; i += 1) {
                if (this.entries[i][0] === name) return this.entries[i][1];
            }
            return null;
        };
    };
    raw.fetch = function (url, init) {
        state.requests.push({
            url: String(url),
            method: init && init.method,
            body: init && init.body
        });
        return new Promise(function (resolve) {
            state.resolvers.push(resolve);
        });
    };
    raw.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };
    raw.closeAutoResponder = function () {
        state.closed += 1;
    };

    load("mail/modules/02g_autoresponder_validation.js", sandbox);

    return {
        doc: doc,
        form: form,
        fields: { enabled: enabled, start: start, end: end, subject: subject, body: body },
        state: state,
        save: function () {
            return raw.GBMailAutoResponder.save(form);
        },
        status: function () {
            var node = doc.getElementById("autoresponder-status");
            return node ? node.textContent : "";
        }
    };
}

function accepted() {
    return {
        ok: true,
        status: 200,
        json: function () {
            return Promise.resolve({
                success: true,
                persisted: true,
                responder: {
                    enabled: true,
                    subject: "Away",
                    body: "I am away until Monday.",
                    start_date: null,
                    end_date: null,
                    internal_only: false
                }
            });
        }
    };
}

function rejected(status) {
    return {
        ok: false,
        status: status,
        json: function () {
            return Promise.resolve({ success: false, persisted: false });
        }
    };
}

function respond(state, payload) {
    var resolve = state.resolvers.shift();
    assert(resolve, "a save is in flight");
    resolve(payload);
}

test("nothing is announced until the server acknowledges the write", function () {
    var app = boot();
    var pending = app.save();

    assert(app.state.requests.length === 1, "one save sends one request");
    assert(app.state.requests[0].url === "/api/ui/email/auto-responder",
        "the request goes to the auto-responder route");
    assert(app.state.requests[0].method === "POST", "the save is a POST");
    assert(app.state.requests[0].body.get("body") === "I am away until Monday.",
        "the form values travel with the request");
    assert(app.state.notices.length === 0, "no success before the acknowledgement");
    assert(app.state.closed === 0, "the dialog stays open while the write is pending");
    assert(app.status() === "Saving…", "the status line says the save is running");
    var statusNode = app.doc.getElementById("autoresponder-status");
    assert(statusNode && statusNode.getAttribute("role") === "status" &&
        statusNode.getAttribute("aria-live") === "polite",
        "the progress line is a polite status region");

    respond(app.state, accepted());
    return settle().then(function () {
        return pending;
    }).then(function (saved) {
        assert(saved === true, "the save resolves true only after the acknowledgement");
        assert(app.state.notices.length === 1, "one success is announced");
        assert(app.state.notices[0].message === "Automatic reply settings saved.");
        assert(app.state.notices[0].kind === "success", "the announcement is a success");
        assert(app.state.closed === 1, "the dialog closes after the acknowledged save");
        assert(app.status() === "Automatic reply settings saved.");
    });
});

test("a rejected write keeps the form open with every value", function () {
    var app = boot();
    var pending = app.save();

    respond(app.state, rejected(503));
    return settle().then(function () {
        return pending;
    }).then(function (saved) {
        assert(saved === false, "a rejected write does not report success");
        assert(app.state.closed === 0, "the dialog stays open after a failure");
        assert(app.state.notices.length === 1, "the failure is announced once");
        assert(app.state.notices[0].kind === "error", "the announcement is an error");
        assert(app.state.notices[0].message ===
            "Could not save the automatic reply. Try again.");
        assert(app.fields.enabled.checked === true, "the toggle is unchanged");
        assert(app.fields.subject.value === "Away", "the subject is unchanged");
        assert(app.fields.body.value === "I am away until Monday.",
            "the message is unchanged");
        assert(app.status() === "Could not save the automatic reply. Try again.",
            "the dialog explains the failure");
    });
});

test("a success flag without persisted state is not an acknowledgement", function () {
    var app = boot();
    var pending = app.save();

    respond(app.state, {
        ok: true,
        status: 200,
        json: function () {
            return Promise.resolve({ success: true });
        }
    });
    return settle().then(function () {
        return pending;
    }).then(function (saved) {
        assert(saved === false, "an unconfirmed write is a failure");
        assert(app.state.closed === 0, "the dialog stays open");
        assert(app.state.notices.length === 1 && app.state.notices[0].kind === "error",
            "the absent acknowledgement shows an error");
    });
});

test("a second save while the first is pending sends nothing", function () {
    var app = boot();
    var first = app.save();
    var second = app.save();

    assert(app.state.requests.length === 1, "the second activation is ignored");
    respond(app.state, accepted());
    return settle().then(function () {
        return Promise.all([first, second]);
    }).then(function (results) {
        assert(results[0] === true, "the first save completes");
        assert(results[1] === false, "the duplicate reports no second save");
        assert(app.state.closed === 1, "the dialog closes once");
    });
});

test("a late reply cannot close a reopened dialog", function () {
    var app = boot();
    var first = app.save();
    app.form.removeAttribute("data-autoresponder-saving");
    var second = app.save();

    assert(app.state.requests.length === 2, "the reopened dialog starts its own save");
    respond(app.state, accepted());
    return settle().then(function () {
        assert(app.state.closed === 0, "the stale acknowledgement closes nothing");
        assert(app.state.notices.length === 0, "the stale acknowledgement announces nothing");
        respond(app.state, accepted());
        return settle();
    }).then(function () {
        return Promise.all([first, second]);
    }).then(function (results) {
        assert(results[0] === false, "the stale save stays unacknowledged");
        assert(results[1] === true, "the current save completes");
        assert(app.state.closed === 1, "only the current dialog closes");
    });
});

test("Enter sends one request and never reaches htmx", function () {
    var app = boot();
    var prevented = 0;
    var stopped = 0;
    var handler = (app.form._listeners.submit || [])[0];
    assert(handler, "the module binds the form submit");

    handler({
        preventDefault: function () { prevented += 1; },
        stopImmediatePropagation: function () { stopped += 1; }
    });

    assert(app.state.requests.length === 1, "one submit sends one request");
    assert(prevented === 1, "the native submit is prevented");
    assert(stopped === 1, "htmx's own listener never sees the event");
    respond(app.state, accepted());
    return settle();
});

h.finish();
