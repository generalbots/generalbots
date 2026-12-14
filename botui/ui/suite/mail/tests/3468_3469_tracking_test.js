"use strict";

/*
 * #3468/#3469 — offline regression for the Sent tracking controls.
 *
 * The server half (pixel rules, token scope, scanner classification) is unit
 * tested in Rust. This test drives the shipped `mail/modules/09_thread_context.js`
 * so the browser controls are held to the same promises:
 *   1. revoking a token reloads the detail from an authenticated route;
 *   2. deleting tracking data reports what was deleted, and a failure is an
 *      error instead of a success;
 *   3. notification preferences post mute and quiet hours, and a failure is
 *      reported without claiming they were saved;
 *   4. the rendered wording says "Possible open" and explains the uncertainty
 *      instead of pretending a read receipt.
 *
 * Run: node botui/ui/suite/mail/tests/3468_3469_tracking_test.js
 */

var fs = require("fs");
var path = require("path");
var h = require("../../tests/shared_ui_harness");

var ROOT = path.resolve(__dirname, "../../../../..");
var test = h.test;
var assert = h.assert;
function repo(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function el(doc, id, tag) {
    var element = doc.createElement(tag || "div");
    if (id) {
        element.id = id;
        doc._ids[id] = element;
    }
    return element;
}

function response(status, text) {
    return Promise.resolve({
        ok: status >= 200 && status < 300,
        status: status,
        text: function () { return Promise.resolve(text || ""); },
    });
}

function boot(options) {
    var opt = options || {};
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var calls = [];
    var notices = [];
    sandbox.context.location = { search: "" };
    sandbox.context.showNotification = function (message, kind) {
        notices.push({ message: String(message), kind: kind || "info" });
    };
    sandbox.context.fetch = function (url, init) {
        var request = { url: String(url), init: init || {} };
        calls.push(request);
        if (request.url.indexOf("/revoke/") >= 0) {
            return response(opt.revokeStatus || 200, "");
        }
        if (request.url.indexOf("/notifications") >= 0) {
            return response(opt.prefsStatus || 200, "{}");
        }
        if (request.url.indexOf("/tracking/") >= 0 && request.url.indexOf("/record/") < 0) {
            return response(200, '<div class="mail-tracking-detail" data-token="t">revoked</div>');
        }
        if (request.url.indexOf("/record/") >= 0) {
            return response(opt.deleteStatus || 200, "{}");
        }
        return response(404, "");
    };
    load("mail/modules/09_thread_context.js", sandbox);
    return {
        context: sandbox.context,
        doc: doc,
        calls: calls,
        notices: notices,
    };
}

function flush() {
    var chain = Promise.resolve();
    for (var i = 0; i < 30; i += 1) chain = chain.then(function () {});
    return chain;
}

function click(ui, target) {
    ui.doc._listeners.click[0]({ target: target, preventDefault: function () {} });
}

test("revoking a token reloads the authenticated detail", function () {
    var ui = boot({});
    var button = el(ui.doc, null, "button");
    button.setAttribute("data-tracking-revoke", "opaque-token");
    button.closest = function (selector) {
        return selector === "[data-tracking-revoke]" ? button : null;
    };
    var detail = el(ui.doc, null, "div");
    detail.className = "mail-tracking-detail";
    var replaced = "";
    Object.defineProperty(detail, "outerHTML", {
        get: function () { return replaced; },
        set: function (value) { replaced = String(value); },
    });
    ui.doc.querySelector = function (selector) {
        return selector === ".mail-tracking-detail" ? detail : null;
    };
    click(ui, { closest: function (selector) { return selector === "[data-tracking-revoke]" ? button : null; } });
    return flush().then(function () {
        var revoke = ui.calls.filter(function (call) { return call.url.indexOf("/revoke/") >= 0; })[0];
        assert(revoke.url === "/api/email/tracking/revoke/opaque-token",
            "the revoke route carries the opaque token: " + revoke.url);
        assert(revoke.init.method === "POST", "revocation is a POST");
        var reload = ui.calls.filter(function (call) {
            return call.url.indexOf("/tracking/opaque-token") >= 0 && call.url.indexOf("/revoke/") < 0;
        })[0];
        assert(reload, "the detail is reloaded after revocation");
        assert(replaced.indexOf("revoked") >= 0, "the refreshed fragment replaces the detail");
        assert(ui.notices.length === 0, "a successful revoke does not raise an error");
    });
});

test("deleting tracking data names the result and an error is never success", function () {
    var ui = boot({});
    var content = el(ui.doc, "mail-content");
    var button = el(ui.doc, null, "button");
    button.setAttribute("data-tracking-delete", "opaque-token");
    var target = {
        closest: function (selector) { return selector === "[data-tracking-delete]" ? button : null; },
    };
    click(ui, target);
    return flush().then(function () {
        var call = ui.calls.filter(function (entry) { return entry.url.indexOf("/record/") >= 0; })[0];
        assert(call.url === "/api/email/tracking/record/opaque-token", "the delete route is scoped: " + call.url);
        assert(call.init.method === "DELETE", "deletion is a DELETE");
        assert(content.innerHTML.indexOf("Tracking data deleted") >= 0,
            "the success names what was deleted");
        assert(content.innerHTML.indexOf("no longer reports opens") >= 0,
            "the success explains the effect");

        ui.doc._ids["mail-content"] = el(ui.doc, "mail-content");
        var failing = boot({ deleteStatus: 500 });
        el(failing.doc, "mail-content");
        var failureButton = el(failing.doc, null, "button");
        failureButton.setAttribute("data-tracking-delete", "opaque-token");
        click(failing, {
            closest: function (selector) { return selector === "[data-tracking-delete]" ? failureButton : null; },
        });
        return flush().then(function () {
            assert(failing.notices.length === 1 && failing.notices[0].kind === "error",
                "a failed delete is an error notification");
            assert(failing.notices[0].message.indexOf("could not be deleted") >= 0,
                "the failure names the action");
            assert(failing.doc.getElementById("mail-content").innerHTML.indexOf("deleted") < 0,
                "a failure never claims the data is gone");
        });
    });
});

test("notification preferences post mute and quiet hours", function () {
    var ui = boot({});
    var mute = el(ui.doc, "mail-tracking-mute");
    var start = el(ui.doc, "mail-tracking-quiet-start");
    var end = el(ui.doc, "mail-tracking-quiet-end");
    var status = el(ui.doc, "mail-tracking-prefs-status");
    mute.checked = true;
    start.value = "22";
    end.value = "7";
    var target = {
        closest: function (selector) { return selector === "[data-tracking-prefs]" ? el(ui.doc, null) : null; },
    };
    click(ui, target);
    return flush().then(function () {
        var call = ui.calls.filter(function (entry) { return entry.url.indexOf("/notifications") >= 0; })[0];
        assert(call.url === "/api/email/tracking/notifications", "the preference route is used");
        assert(call.init.method === "POST", "preferences are saved with a POST");
        var body = JSON.parse(call.init.body);
        assert(typeof body.muted_until === "string", "muting sets an end time");
        assert(body.quiet_start === 22 && body.quiet_end === 7, "quiet hours are carried");
        assert(typeof body.quiet_offset_minutes === "number", "the local offset is carried");
        assert(status.textContent.indexOf("saved") >= 0, "the saved state is reported");

        var failing = boot({ prefsStatus: 503 });
        el(failing.doc, "mail-tracking-mute");
        el(failing.doc, "mail-tracking-quiet-start");
        el(failing.doc, "mail-tracking-quiet-end");
        var failureStatus = el(failing.doc, "mail-tracking-prefs-status");
        click(failing, {
            closest: function (selector) { return selector === "[data-tracking-prefs]" ? el(failing.doc, null) : null; },
        });
        return flush().then(function () {
            assert(failureStatus.textContent.indexOf("not saved") >= 0,
                "a failed save never says the settings were saved");
        });
    });
});

test("the tracking views use possible/unknown wording, never a read receipt", function () {
    var views = repo("botserver/crates/botemail/src/handlers/tracking_views.rs");
    assert(views.indexOf('"Possible open"') >= 0, "one eligible load is a possible open");
    assert(views.indexOf('"Activity — unknown"') >= 0, "unattributed activity is unknown");
    assert(views.indexOf("estimates") >= 0, "the detail calls the numbers estimates");
    assert(views.indexOf("does not prove a person read") >= 0,
        "the detail explains what an image load does not prove");
    assert(views.toLowerCase().indexOf("read receipt") < 0,
        "the view never promises a read receipt");
    assert(views.indexOf("Bcc is never included") >= 0,
        "Bcc is excluded from the sender view");

    var guard = repo("botserver/crates/botemail/src/tracking_guard.rs");
    assert(guard.indexOf("fn scanners_and_prefetches_are_not_eligible_signals") >= 0,
        "scanner-only requests are classified as ineligible");
    assert(guard.indexOf("fn a_revoked_or_expired_token_stops_counting") >= 0,
        "revoked and expired tokens stop counting");
    assert(guard.indexOf("fn repeated_loads_from_one_client_are_one_activity") >= 0,
        "repeated eligible loads are deduplicated");
});

h.finish();
