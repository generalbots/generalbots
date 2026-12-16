#!/usr/bin/env node
"use strict";

/*
 * #3805 — Mail Schedule must submit the time the sender confirmed and must
 * never fall through to an immediate send.
 *
 * The shipped `mail/modules/01b_compose_schedule.js` runs in the shared
 * tiny-DOM VM with a spy send adapter. It proves:
 *   1. the edited date/time is the instant posted, not the initial/default;
 *   2. a second, corrected attempt posts the corrected instant (the old helper
 *      appended one hidden input per attempt and the composer read the first);
 *   3. a past or invalid time is blocked with a visible error and no request;
 *   4. scheduling posts to `/api/email/schedule` only — never `/api/email/send`;
 *   5. an unsupported deployment preserves the draft instead of sending now.
 *
 * Run: node botui/ui/suite/tests/issue_3805_mail_schedule_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;

function settle() {
    var promise = Promise.resolve();
    for (var i = 0; i < 40; i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function append(doc, id, tag) {
    var node = doc.createElement(tag || "input");
    node.id = id;
    doc.body.appendChild(node);
    return node;
}

function reply(status) {
    return {
        ok: status >= 200 && status < 300,
        status: status,
        text: function () {
            return Promise.resolve(status === 404 ? "not found" : "refused");
        },
    };
}

function boot(options) {
    var settings = options || {};
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var ctx = sandbox.context;
    var state = {
        calls: [],
        notices: [],
        sendFailures: [],
        attachmentFailures: [],
        draftSaves: 0,
        closes: 0,
        refreshes: 0,
        formSubmits: 0,
        status: settings.status || 200,
    };

    var form = append(doc, "compose-form", "form");
    // The composer's submit listener is what posts to the immediate send
    // route; scheduling must never trigger it (#3805).
    form.requestSubmit = function () { state.formSubmits += 1; };
    var date = append(doc, "schedule-date");
    date.value = "2099-04-03";
    var time = append(doc, "schedule-time");
    time.value = "08:00";
    var modal = append(doc, "schedule-modal", "dialog");
    modal.showModal = function () {};
    modal.close = function () {};
    append(doc, "schedule-menu").className = "schedule-menu";
    append(doc, "compose-account", "select").value = "acct-1";
    append(doc, "compose-to").value = "ana@example.com";
    append(doc, "compose-cc").value = "";
    append(doc, "compose-bcc").value = "";
    append(doc, "compose-subject").value = "Pilot";
    append(doc, "compose-body").innerHTML = "<p>Hello</p>";
    var hiddenBody = append(doc, "compose-body-hidden");
    append(doc, "compose-in-reply-to");
    var track = append(doc, "compose-track-opens");
    track.checked = false;
    append(doc, "compose-tracking-disclosure").checked = false;
    append(doc, "compose-notify-opens").checked = false;
    var statusRegion = append(doc, "compose-status", "div");

    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message), kind: kind });
    };
    ctx.prepareSubmit = function () {
        hiddenBody.value = doc.getElementById("compose-body").innerHTML;
    };
    ctx.currentAccountId = function () { return "acct-1"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAuthHeaders = function (token) {
        return { "Content-Type": "application/json", Authorization: "Bearer " + token };
    };
    ctx.mailFetch = function (url, init) {
        var request = {
            url: String(url),
            method: (init && init.method) || "GET",
            body: init && init.body ? JSON.parse(init.body) : null,
        };
        state.calls.push(request);
        return Promise.resolve(reply(state.status));
    };
    ctx.pendingAttachmentPayload = function () { return Promise.resolve([]); };
    ctx.connectAccountOAuth = function () { return Promise.resolve(true); };
    ctx.notifySendFailure = function (detail) {
        state.sendFailures.push(String(detail || ""));
    };
    ctx.notifyAttachmentFailure = function (error) {
        state.attachmentFailures.push(error);
    };
    ctx.closeCompose = function () { state.closes += 1; };
    ctx.refreshMailList = function () { state.refreshes += 1; };
    ctx.GBMailDrafts = {
        forget: function () { return Promise.resolve(true); },
        clear: function () {},
        save: function () {
            state.draftSaves += 1;
            return Promise.resolve(true);
        },
    };

    h.load("mail/modules/01b_compose_schedule.js", sandbox);

    return {
        context: ctx,
        doc: doc,
        form: form,
        date: date,
        time: time,
        status: statusRegion,
        state: state,
        lastNotice: function () {
            return state.notices[state.notices.length - 1] || null;
        },
    };
}

function confirmAt(app, day, clock) {
    app.date.value = day;
    app.time.value = clock;
    app.context.confirmSchedule();
    return settle();
}

test("the edited confirm time is the instant submitted", function () {
    var app = boot();
    var initial = new Date("2099-04-03T08:00:00").toISOString();
    var edited = new Date("2099-04-04T13:00:00").toISOString();
    return confirmAt(app, "2099-04-04", "13:00").then(function () {
        assert(app.state.calls.length === 1, "one scheduled request is made");
        assert(app.state.calls[0].url === "/api/email/schedule",
            "the scheduled endpoint is used: " + app.state.calls[0].url);
        assert(app.state.calls[0].body.scheduled_at === edited,
            "the edited instant is submitted: " + app.state.calls[0].body.scheduled_at);
        assert(app.state.calls[0].body.scheduled_at !== initial,
            "the initial/default instant is not submitted");
        assert(app.state.formSubmits === 0,
            "scheduling never submits the compose form (the immediate send path)");
        assert(app.state.closes === 1, "a confirmed schedule closes the composer");
        var notice = app.lastNotice();
        assert(notice && notice.kind === "success", "the accepted schedule is acknowledged");
        assert(notice.message.indexOf("Scheduled for") >= 0,
            "the acknowledgement names the scheduled instant: " + notice.message);
    });
});

test("a corrected second attempt submits the new instant, not the first", function () {
    var app = boot();
    var first = new Date("2099-04-03T08:00:00").toISOString();
    var corrected = new Date("2099-04-04T13:00:00").toISOString();
    return confirmAt(app, "2099-04-03", "08:00").then(function () {
        return confirmAt(app, "2099-04-04", "13:00");
    }).then(function () {
        assert(app.state.calls.length === 2, "each attempt posts exactly once");
        assert(app.state.calls[0].body.scheduled_at === first,
            "the first attempt used its own instant");
        assert(app.state.calls[1].body.scheduled_at === corrected,
            "the corrected attempt used the corrected instant");
        assert(app.state.calls[1].body.scheduled_at !== app.state.calls[0].body.scheduled_at,
            "the corrected time did not reuse the first attempt");
        var hidden = app.form.children.filter(function (child) {
            return child.name === "scheduled_at";
        });
        assert(hidden.length === 0, "no hidden schedule input is appended to the composer");
        assert(app.state.formSubmits === 0,
            "neither attempt submits the compose form");
    });
});

test("a past time is blocked with a visible error and no request", function () {
    var app = boot();
    return confirmAt(app, "2020-01-01", "09:00").then(function () {
        assert(app.state.calls.length === 0, "a past time posts nothing");
        assert(app.status.textContent.indexOf("future") >= 0,
            "the composer shows the future-time error: " + app.status.textContent);
        var notice = app.lastNotice();
        assert(notice && notice.kind === "error",
            "a visible error notification is shown");
        assert(notice.message.indexOf("future") >= 0,
            "the notification explains the future-time requirement: " + notice.message);
        assert(app.state.closes === 0, "the composer stays open for correction");
        assert(app.date.value === "2020-01-01" && app.time.value === "09:00",
            "the rejected choice stays visible and editable");
    });
});

test("an empty or invalid time is blocked with a visible error", function () {
    var app = boot();
    app.date.value = "";
    app.context.confirmSchedule();
    return settle().then(function () {
        assert(app.state.calls.length === 0, "a missing date posts nothing");
        assert(app.status.textContent.indexOf("select a date") >= 0,
            "the composer explains the missing date: " + app.status.textContent);
        return confirmAt(app, "not-a-date", "10:00");
    }).then(function () {
        assert(app.state.calls.length === 0, "an invalid date posts nothing");
        assert(app.status.textContent.indexOf("valid date") >= 0,
            "the composer explains the invalid date: " + app.status.textContent);
        assert(app.state.closes === 0, "the composer stays open for correction");
    });
});

test("scheduling never calls the immediate send endpoint", function () {
    var app = boot();
    return confirmAt(app, "2099-04-04", "13:00").then(function () {
        app.context.scheduleSend("tomorrow-morning");
        return settle();
    }).then(function () {
        assert(app.state.calls.length === 2, "the preset also posts one request");
        app.state.calls.forEach(function (call) {
            assert(call.url === "/api/email/schedule",
                "only the scheduled endpoint is called: " + call.url);
            assert(call.url !== "/api/email/send", "the immediate send route is never used");
        });
        assert(app.state.formSubmits === 0,
            "no preset submits the compose form");
        var source = h.src("mail/modules/01b_compose_schedule.js");
        assert(source.indexOf("/api/email/send") < 0,
            "the schedule module carries no immediate send route");
        assert(source.indexOf("requestSubmit") < 0,
            "the schedule module cannot submit the compose form");
        assert(source.indexOf("createElement") < 0,
            "the schedule module does not append hidden inputs");
    });
});

test("an unsupported schedule preserves the draft instead of sending now", function () {
    var app = boot({ status: 404 });
    return confirmAt(app, "2099-04-04", "13:00").then(function () {
        assert(app.state.calls.length === 1, "one schedule request is attempted");
        assert(app.state.calls[0].url === "/api/email/schedule",
            "the request still targets the scheduled endpoint");
        assert(app.state.calls.every(function (call) {
            return call.url !== "/api/email/send";
        }), "no fallback to the immediate send route");
        assert(app.state.formSubmits === 0,
            "the unsupported schedule does not submit the compose form");
        assert(app.state.draftSaves === 1, "the draft is preserved for the sender");
        assert(app.state.closes === 0, "the composer stays open");
        var notice = app.lastNotice();
        assert(notice && notice.kind === "error", "the sender sees an error");
        assert(notice.message.indexOf("unavailable") >= 0,
            "the error says scheduling is unavailable: " + notice.message);
        return confirmAt(app, "2099-04-05", "09:00");
    }).then(function () {
        assert(app.state.calls.length === 1,
            "after the option is disabled, another attempt posts nothing");
        assert(app.state.draftSaves >= 2,
            "each refused attempt keeps the draft");
        assert(app.state.calls.every(function (call) {
            return call.url !== "/api/email/send";
        }), "still no immediate send after the refusal");
    });
});

h.finish();
