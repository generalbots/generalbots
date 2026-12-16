#!/usr/bin/env node
"use strict";

/*
 * #3889 — Automatic Replies must reject an enabled reply with an end before
 * its start, an invalid/partial schedule, or an empty message, before htmx
 * issues any request.
 *
 * Loads the shipped `mail/modules/02_panels_compose.js` (Save handler) and
 * `mail/modules/02g_autoresponder_validation.js` in the shared tiny-DOM VM.
 * The dialog's `htmx.trigger` is a spy, so a blocked save proves zero requests.
 *
 * Run: node botui/ui/suite/tests/issue_3889_mail_autoreply_validation_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;

function append(doc, parent, id, tag) {
    var node = doc.createElement(tag || "input");
    node.id = id;
    parent.appendChild(node);
    return node;
}

function boot(settings) {
    var options = settings || {};
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var ctx = sandbox.context;
    var state = {
        triggers: 0,
        closes: 0,
        notices: [],
    };

    var form = append(doc, doc.body, "autoresponder-form", "form");
    var enabled = append(doc, form, "autoresponder-enabled");
    enabled.type = "checkbox";
    enabled.checked = options.enabled !== false;
    var start = append(doc, form, "autoresponder-start");
    start.value = options.start == null ? "2027-01-14T10:00" : options.start;
    var end = append(doc, form, "autoresponder-end");
    end.value = options.end == null ? "2027-01-20T10:00" : options.end;
    var body = append(doc, form, "autoresponder-body", "textarea");
    body.value = options.body == null ? "I am away until January 20." : options.body;

    var modal = append(doc, doc.body, "autoresponder-modal", "dialog");
    modal.showModal = function () {};
    modal.close = function () { state.closes += 1; };

    ctx.htmx = {
        trigger: function (element, name) {
            state.triggers += 1;
            state.triggerTarget = element;
            state.triggerName = name;
        },
    };
    ctx.FormData = function () { this.entries = []; this.get = function () { return null; }; };
    function syncThen(value) {
        return {
            then: function (fulfilled, rejected) {
                try {
                    return fulfilled ? syncThen(fulfilled(value)) : syncThen(value);
                } catch (error) {
                    if (rejected) return syncThen(rejected(error));
                    throw error;
                }
            },
            "catch": function (rejected) { return syncThen(value); },
        };
    }
    ctx.mailFetch = function () {
        state.requests = (state.requests || 0) + 1;
        var payload = { success: true, persisted: true, responder: { ok: true } };
        var response = {
            ok: true,
            status: 200,
            json: function () {
                return { then: function (cb) { return syncThen(cb(payload)); } };
            },
        };
        return { then: function (fulfilled) { return syncThen(fulfilled(response)); } };
    };
    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message), kind: kind });
    };

    h.load("mail/modules/02_panels_compose.js", sandbox);
    h.load("mail/modules/02g_autoresponder_validation.js", sandbox);

    return {
        context: ctx,
        doc: doc,
        form: form,
        enabled: enabled,
        start: start,
        end: end,
        body: body,
        state: state,
        save: function () { ctx.saveAutoResponder(); },
    };
}

function errorNode(doc, input) {
    return doc.getElementById(input.id + "-error");
}

function assertBlocked(app, input, messagePart) {
    var node = errorNode(app.doc, input);
    assert(app.state.triggers === 0, "no request is issued");
    assert(app.state.closes === 0, "the dialog stays open for correction");
    assert(input.getAttribute("aria-invalid") === "true",
        input.id + " is marked invalid");
    assert(node, input.id + " has an error message node");
    assert(node.hidden === false, input.id + " error is visible");
    assert(node.textContent.indexOf(messagePart) >= 0,
        input.id + " explains the reason: " + node.textContent);
    assert(input.getAttribute("aria-describedby") === node.id,
        input.id + " is described by its error");
    assert(app.doc.activeElement === input,
        "the first invalid field keeps focus: " + input.id);
}

test("an end before the start is rejected without a request", function () {
    var app = boot({ start: "2027-01-14T10:00", end: "2027-01-10T10:00" });
    app.save();
    assertBlocked(app, app.end, "after the start date");
    assert(app.start.value === "2027-01-14T10:00" && app.end.value === "2027-01-10T10:00",
        "the typed schedule stays visible and editable");
});

test("an end equal to the start is rejected without a request", function () {
    var app = boot({ start: "2027-01-14T10:00", end: "2027-01-14T10:00" });
    app.save();
    assertBlocked(app, app.end, "after the start date");
});

test("an enabled reply with a whitespace-only message is rejected", function () {
    var app = boot({ body: "   \n\t  " });
    app.save();
    assertBlocked(app, app.body, "Write the reply");
    assert(app.start.value === "2027-01-14T10:00",
        "a valid schedule is kept while the message is corrected");
});

test("a partially supplied or invalid schedule is rejected", function () {
    var missingEnd = boot({ end: "" });
    missingEnd.save();
    assertBlocked(missingEnd, missingEnd.end, "valid start and end date");

    var missingStart = boot({ start: "" });
    missingStart.save();
    assertBlocked(missingStart, missingStart.start, "valid start and end date");

    var invalidEnd = boot({ end: "not-a-date" });
    invalidEnd.save();
    assertBlocked(invalidEnd, invalidEnd.end, "valid start and end date");
});

test("a valid enabled reply is submitted once", function () {
    var app = boot();
    app.save();
    assert(app.state.requests === 1, "exactly one save request is issued");
    assert(app.state.triggers === 0, "the legacy htmx submit is not used");
    assert(app.state.requests === 1, "the auto-responder form is posted once");
    assert(app.state.closes === 1, "a valid reply closes the dialog");
    assert(app.end.getAttribute("aria-invalid") === null, "no field is marked invalid");
    var node = errorNode(app.doc, app.end);
    assert(!node || node.hidden === true, "no stale error stays visible");
});

test("an invalid native submit is canceled before htmx runs", function () {
    var app = boot({ end: "2027-01-10T10:00" });
    var handlers = app.form._listeners.submit || [];
    assert(handlers.length === 1, "the validation submit listener is bound");
    var prevented = 0;
    var stopped = 0;
    handlers[0]({
        preventDefault: function () { prevented += 1; },
        stopImmediatePropagation: function () { stopped += 1; },
    });
    assert(prevented === 1, "the invalid submit has its default prevented");
    assert(stopped === 1, "remaining submit listeners (htmx) never run");
    assert(app.state.triggers === 0, "no request is issued");
    assertBlocked(app, app.end, "after the start date");
});

test("correcting the invalid field submits and clears its error", function () {
    var app = boot({ end: "2027-01-10T10:00" });
    app.save();
    assert(app.state.triggers === 0, "the reversed schedule is blocked");
    var node = errorNode(app.doc, app.end);
    assert(node.hidden === false, "the reason is visible");
    app.end.value = "2027-01-20T10:00";
    app.save();
    assert(app.state.requests === 1, "the corrected schedule is submitted once");
    assert(node.hidden === true, "the stale reason is hidden");
    assert(app.end.getAttribute("aria-invalid") === null,
        "the corrected field is no longer marked invalid");
});

test("disabling a responder with an expired schedule is allowed", function () {
    var app = boot({
        enabled: false,
        start: "2020-01-01T09:00",
        end: "2020-01-02T09:00",
        body: "",
    });
    app.save();
    assert(app.state.requests === 1, "a disabled responder may still be saved");
    assert(app.state.closes === 1, "the dialog closes");
});

test("both dates empty is an indefinite absence, not an error", function () {
    var app = boot({ start: "", end: "" });
    app.save();
    assert(app.state.requests === 1, "an indefinite reply with a message is valid");
    assert(app.state.closes === 1, "the dialog closes");
});

h.finish();
