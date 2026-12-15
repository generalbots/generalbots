#!/usr/bin/env node
"use strict";

/*
 * #3827 — Forward kept the subject but dropped the selected message body, so a
 * "See below" note arrived without anything below it.
 *
 * Runs the shipped `mail/modules/01_compose.js` and `01c_mail_forward.js` (plus
 * the draft modules that snapshot the composer) in the shared tiny-DOM VM and
 * asserts the real model for both surfaces that expose Forward: the
 * conversation reader (`.thread-message` rows) and the inbox single-message
 * pane (`.mail-content-view`). Coverage: the outgoing payload (`/api/email/
 * send`), the saved draft payload (`/api/email/draft/auto`), the original
 * subject verbatim (#3024), the source message is never mutated, To/Cc/Bcc stay
 * empty, a previous draft's attachments are not inherited (#3826), the original
 * file names are listed on both surfaces (thread names arrive on the rendered
 * message), an original without a readable body is explicit, a message whose
 * body did not load offers Retry/Cancel instead of forwarding empty, and Reply
 * is not claimed by the forward handler.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3827_mail_forward_body_offline.js
 */

var h = require("./shared_ui_harness");
var f = require("./issue_3827_mail_forward_stub_dom");

var assert = h.assert;
var test = h.test;
var MARKER = f.MARKER;
var boot = f.boot;
var add = f.add;
var snapshot = f.snapshot;
var occurrences = f.occurrences;
var findByAttr = f.findByAttr;

function forward(app) {
    return app.click(app.state.forwardButton);
}

test("reader forward quotes the selected message in the outgoing request", function () {
    var app = boot({ pendingAttachments: [{ name: "old-draft.pdf" }] });
    // A previous compose/draft must not survive the new forward.
    app.to.value = "stale@example.com";
    app.cc.value = "stale-cc@example.com";
    app.bcc.value = "stale-bcc@example.com";
    app.subject.value = "Old draft";
    app.thread.value = "<old@example.com>";
    app.body.innerHTML = "<p>old draft body</p>";
    var before = snapshot(app.state.source);
    var bodyBefore = snapshot(app.state.sourceBody);

    var event = forward(app);

    assert(event.prevented === 1, "Forward is claimed before the legacy handler");
    assert(event.stopped === true, "the legacy forward handler cannot reopen an empty composer");
    assert(app.legacyCalls() === 0, "no second forward handler runs");
    assert(app.state.shows === 1, "the composer opens once");
    assert(app.subject.value === "Budget",
        "the subject is carried verbatim (no Fwd: prefix): " + app.subject.value);
    assert(app.body.innerHTML.indexOf(MARKER) >= 0,
        "the selected message body is quoted into the composer");
    assert(occurrences(app.body.innerHTML, MARKER) === 1,
        "the selected message appears exactly once");
    assert(app.body.innerHTML.indexOf("mail-forward-quote") >= 0,
        "the original is a removable quote block");
    assert(app.body.innerHTML.indexOf("Forwarded message") >= 0,
        "the quote identifies the forwarded message");
    assert(app.body.innerHTML.indexOf("ana@example.com") >= 0,
        "the quote names the original sender");
    assert(app.body.innerHTML.indexOf("Dec 14, 2026 10:24") >= 0,
        "the quote carries the original date");
    assert(app.body.innerHTML.indexOf("Subject: Budget") >= 0,
        "the quote carries the original subject");
    assert(app.body.innerHTML.indexOf("old draft body") < 0,
        "the previous draft body is gone");
    assert(app.to.value === "" && app.cc.value === "" && app.bcc.value === "",
        "To, Cc and Bcc start empty");
    assert(app.thread.value === "",
        "a forward does not keep the original Message-ID");
    assert(Array.isArray(app.ctx.__mailPendingAttachments)
        && app.ctx.__mailPendingAttachments.length === 0,
        "a previous draft's attachments are not forwarded silently");
    assert(snapshot(app.state.source) === before && snapshot(app.state.sourceBody) === bodyBefore,
        "building the quote does not mutate the source message");

    // A note typed above the quote and the original reach the saved draft.
    app.to.value = "new@example.com";
    return app.saveDraft().then(function () {
        assert(app.state.saves.length === 1, "one draft save");
        var draft = app.state.saves[0];
        assert(draft.subject === "Budget",
            "the saved draft keeps the original subject: " + draft.subject);
        assert(draft.body.indexOf(MARKER) >= 0,
            "the saved draft carries the original message");
        assert(occurrences(draft.body, MARKER) === 1,
            "the saved draft has the original exactly once");
        assert(draft.body.indexOf("mail-forward-quote") >= 0,
            "the saved draft keeps the removable quote block");
        assert(draft.body.indexOf("Forwarded message") >= 0,
            "the saved draft keeps the quote heading");
        assert(Array.isArray(draft.attachments) && draft.attachments.length === 0,
            "the saved draft carries no inherited file");
        assert(draft.body === app.body.innerHTML,
            "the saved draft snapshot is the composer body");
        var keys = Object.keys(app.store);
        assert(keys.length === 1 && JSON.parse(app.store[keys[0]]).body === draft.body,
            "the local draft copy keeps the same body");
        return app.submit();
    }).then(function () {
        assert(app.state.sends.length === 1, "one send request");
        var payload = app.state.sends[0].body;
        assert(payload.subject === "Budget", "the request keeps the original subject");
        assert(payload.body.indexOf(MARKER) >= 0,
            "the outgoing request includes the original message");
        assert(occurrences(payload.body, MARKER) === 1,
            "the original is not duplicated in the request");
        assert(payload.body.indexOf("Forwarded message") >= 0,
            "the request carries the quoted block, not only the note");
        assert(snapshot(app.state.source) === before,
            "sending does not mutate the source message either");
    });
});

test("inbox forward carries the individual message and its subject", function () {
    var app = boot({ view: "inbox", pendingAttachments: [{ name: "old-draft.pdf" }] });
    var before = snapshot(app.state.source);

    forward(app);

    assert(app.subject.value === "Budget",
        "the inbox forward keeps the original subject: " + app.subject.value);
    assert(occurrences(app.body.innerHTML, MARKER) === 1,
        "the single-message body is quoted once");
    assert(app.body.innerHTML.indexOf("Attachments: report.pdf, budget.xlsx") >= 0,
        "the quote names the original files explicitly");
    assert(app.to.value === "" && app.cc.value === "" && app.bcc.value === "",
        "To, Cc and Bcc start empty");
    assert(snapshot(app.state.source) === before,
        "the inbox view is not mutated by the forward");

    app.to.value = "new@example.com";
    return app.submit().then(function () {
        var payload = app.state.sends[0].body;
        assert(payload.subject === "Budget",
            "the inbox request keeps the original subject: " + payload.subject);
        assert(payload.body.indexOf(MARKER) >= 0,
            "the inbox request includes the selected body");
        assert(occurrences(payload.body, MARKER) === 1,
            "the inbox request has the body exactly once");
        assert(payload.body.indexOf("mail-forward-quote") >= 0,
            "the inbox request carries the removable quote block");
    });
});

test("thread forward lists the original attachment filenames", function () {
    var app = boot({
        threadAttachments: ["report.pdf", "budget.xlsx"],
        pendingAttachments: [{ name: "old-draft.pdf" }],
    });
    forward(app);
    assert(app.body.innerHTML.indexOf("Attachments: report.pdf, budget.xlsx") >= 0,
        "the thread quote names the files rendered by the server");
    assert(app.body.innerHTML.indexOf("old-draft.pdf") < 0,
        "a previous draft's file is not named as the original");
    assert(occurrences(app.body.innerHTML, MARKER) === 1,
        "the thread body is still quoted once");
    app.to.value = "new@example.com";
    return app.submit().then(function () {
        var payload = app.state.sends[0].body;
        assert(payload.body.indexOf("Attachments: report.pdf, budget.xlsx") >= 0,
            "the outgoing thread forward lists the original files");
        assert(payload.body.indexOf("old-draft.pdf") < 0,
            "the outgoing thread forward does not inherit a file");
    });
});

test("thread forward says a file is included even when its name is unavailable", function () {
    var app = boot({ threadHasAttachments: true });
    forward(app);
    assert(app.body.innerHTML.indexOf(
        "Attachments: included (file names unavailable)") >= 0,
    "a thread attachment with no resolved name is stated, not silently dropped");
    assert(app.body.innerHTML.indexOf("mail-forward-attachments") < 0,
        "no empty attachment label is rendered");
});

test("the middle message of a three-message thread is the one quoted", function () {
    var app = boot({ middle: true });
    forward(app);
    var html = app.body.innerHTML;
    assert(occurrences(html, MARKER) === 1,
        "only the selected (middle) message appears, once");
    assert(html.indexOf("OLDER-ADJACENT") < 0
        && html.indexOf("NEWER-ADJACENT") < 0,
        "the adjacent messages are absent from the quote");
});

test("a message whose body did not load offers Retry or Cancel", function () {
    var app = boot({ missingBody: true });
    forward(app);
    assert(app.state.shows === 0,
        "no composer opens with an empty forward");
    assert(app.state.sends.length === 0, "nothing is sent");
    var message = app.state.source;
    var panel = findByAttr(message, "data-mail-forward-load-error");
    assert(panel, "the load failure is visible on the message");
    assert(panel.getAttribute("role") === "status"
        && panel.getAttribute("aria-live") === "polite",
        "the failure is announced as a status region");
    var retry = findByAttr(panel, "data-mail-forward-retry");
    var cancel = findByAttr(panel, "data-mail-forward-cancel");
    assert(retry && cancel, "both Retry and Cancel are offered");
    assert(panel.getAttribute("data-mail-forward-load-error") === "1"
        && panel.className.indexOf("mail-forward-load-error") >= 0,
        "the panel is the shipped error state");

    // Retry while the body is still missing: the panel stays, nothing opens.
    retry.click();
    assert(app.state.shows === 0, "a failed Retry still does not open the composer");
    assert(findByAttr(message, "data-mail-forward-load-error"),
        "the failure stays visible for another Retry or Cancel");

    // The body arrives (a slow swap or a real Retry): Retry now forwards it.
    app.restoreBody();
    retry.click();
    assert(app.state.shows === 1, "Retry opens the composer once the body is there");
    assert(occurrences(app.body.innerHTML, MARKER) === 1,
        "Retry quotes the selected message exactly once");
    assert(!findByAttr(message, "data-mail-forward-load-error"),
        "a successful Retry clears the failure panel");
});

test("Cancel stops a failed forward without opening an empty composer", function () {
    var app = boot({ missingBody: true });
    forward(app);
    var cancel = findByAttr(app.state.source, "data-mail-forward-cancel");
    assert(cancel, "Cancel is offered");
    cancel.click();
    assert(app.state.shows === 0, "Cancel leaves the composer closed");
    assert(app.state.sends.length === 0, "Cancel sends nothing");
    assert(!findByAttr(app.state.source, "data-mail-forward-load-error"),
        "Cancel removes the failure panel");
});

test("a message still announced as loading is not forwarded empty", function () {
    var app = boot({ missingBody: true });
    app.state.source.setAttribute("aria-busy", "true");
    forward(app);
    assert(app.state.shows === 0, "an aria-busy message does not open a composer");
    assert(findByAttr(app.state.source, "data-mail-forward-load-error"),
        "the busy message shows the Retry/Cancel state");
});

test("an original with no readable body is handled explicitly", function () {
    var app = boot({ bodyText: null, subject: "" });
    forward(app);
    assert(app.subject.value === "", "an empty subject stays empty (verbatim)");
    assert(app.body.innerHTML.indexOf("data-mail-forward-empty") >= 0,
        "the composer says the original had no text instead of silently sending nothing");
    assert(app.body.innerHTML.indexOf("no text body") >= 0,
        "the empty-original explanation is visible");
    assert(app.state.shows === 1,
        "a genuinely empty original is not treated as a load failure");
});

test("whitespace-only original text is treated as an empty body", function () {
    var app = boot({ bodyText: "   \n\t " });
    forward(app);
    assert(app.body.innerHTML.indexOf("data-mail-forward-empty") >= 0,
        "a whitespace-only body does not produce a blank quote");
});

test("a plain-text original keeps literal markup as text", function () {
    var app = boot({ bodyText: "Use <b>care</b> and <img src=x onerror=alert(1)>" });
    forward(app);
    assert(app.body.innerHTML.indexOf("&lt;b&gt;care&lt;/b&gt;") >= 0,
        "literal tags from a plain-text body are escaped, not rendered");
    assert(app.body.innerHTML.indexOf("<b>care") < 0,
        "the plain-text original cannot inject emphasis markup");
    assert(app.body.innerHTML.indexOf("<img") < 0,
        "the plain-text original cannot inject an image element");
});

test("a subject that already has a forward prefix stays verbatim", function () {
    var app = boot({ subject: "Fwd: Budget" });
    forward(app);
    assert(app.subject.value === "Fwd: Budget",
        "the existing prefix is preserved: " + app.subject.value);
    assert(occurrences(app.body.innerHTML, MARKER) === 1,
        "the quote is still present once");
    var german = boot({ subject: "AW: Budget" });
    forward(german);
    assert(german.subject.value === "AW: Budget",
        "the server's AW: prefix is preserved too: " + german.subject.value);
});

test("a formatted original is quoted as readable text when no shared sanitizer is loaded", function () {
    var app = boot({
        bodyClass: "mail-body",
        bodyText: "",
        bodyHtml: "<p>" + MARKER + " approved</p><script>alert(1)</script>",
    });
    forward(app);
    assert(occurrences(app.body.innerHTML, MARKER) === 1,
        "a formatted original is quoted once");
    assert(app.body.innerHTML.indexOf("approved") >= 0,
        "the formatted text survives");
    assert(app.body.innerHTML.indexOf("<script") < 0,
        "the quote is text, not executable markup");
});

test("Reply is not claimed or rewritten by the forward handler", function () {
    var app = boot();
    app.to.value = "ana@example.com";
    app.subject.value = "Re: Budget";
    app.body.innerHTML = "<p>reply text</p>";

    var event = app.click(app.state.replyButton);

    assert(event.prevented === 0, "the forward handler leaves Reply to the reply handler");
    assert(event.stopped === false, "the forward handler does not swallow Reply");
    assert(app.legacyCalls() === 1, "the reply handler still receives the click");
    assert(app.subject.value === "Re: Budget", "Reply keeps its own subject");
    assert(app.body.innerHTML === "<p>reply text</p>",
        "Reply keeps its own body");
    assert(app.state.shows === 0, "the forward handler did not open a composer");
});

h.finish();
