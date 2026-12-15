#!/usr/bin/env node
"use strict";

/*
 * #3827 — Forward kept the subject but dropped the selected message body, so a
 * "See below" note arrived without anything below it.
 *
 * Runs the shipped `mail/modules/01_compose.js` and `01c_mail_forward.js` in
 * the shared tiny-DOM VM and asserts the real outgoing payload (`/api/email/
 * send`) for both surfaces that expose Forward: the conversation reader
 * (`.thread-message` rows) and the inbox single-message pane
 * (`.mail-content-view`). Also: the original subject is carried verbatim
 * (#3024), the source message is never mutated, To/Cc/Bcc stay empty, a
 * previous draft's attachments are not inherited (#3826) and the original
 * file names are listed, an original without a readable body is explicit, and
 * Reply is not claimed by the forward handler.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3827_mail_forward_body_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var MARKER = "QA-DECISION-42";

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 30); i += 1) {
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

function add(parent, className, text, tag) {
    var node = parent.ownerDocument.createElement(tag || "div");
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    parent.appendChild(node);
    return node;
}

function snapshot(node) {
    return JSON.stringify({
        html: String(node.innerHTML || ""),
        text: String(node.textContent || ""),
        children: (node.children || []).length,
        attrs: JSON.stringify(node.attributes || {}),
    });
}

function occurrences(value, needle) {
    return String(value || "").split(needle).length - 1;
}

function boot(options) {
    options = options || {};
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { sends: [], notices: [], closes: 0, shows: 0, draftsBegun: 0 };

    var form = element(doc, "compose-form", "form");
    var to = element(doc, "compose-to", "input");
    var cc = element(doc, "compose-cc", "input");
    var bcc = element(doc, "compose-bcc", "input");
    var subject = element(doc, "compose-subject", "input");
    var thread = element(doc, "compose-in-reply-to", "input");
    var body = element(doc, "compose-body");
    var hidden = element(doc, "compose-body-hidden", "input");
    var attachments = element(doc, "compose-attachments");
    var account = element(doc, "compose-account", "select");
    account.value = "account-1";
    element(doc, "compose-status");
    var modal = element(doc, "compose-modal");
    modal.showModal = function () { state.shows += 1; };
    modal.close = function () { state.closes += 1; };

    var sendButton = doc.createElement("button");
    sendButton.setAttribute("type", "submit");
    sendButton.textContent = "Send";
    form.appendChild(sendButton);
    function querySubmit(selector) {
        return /submit/.test(String(selector)) ? sendButton : null;
    }
    doc.querySelector = querySubmit;
    form.querySelector = querySubmit;

    var content = element(doc, "mail-content");
    var originalSubject = options.subject == null ? "Budget" : options.subject;

    function makeForward(parent) {
        var button = doc.createElement("button");
        button.setAttribute("data-forward-from", "ana@example.com");
        button.setAttribute("data-forward-subject", originalSubject);
        parent.appendChild(button);
        return button;
    }

    if (options.view === "inbox") {
        /* list_emails_htmx.rs — the individual message opened from the inbox:
         * .mail-actions with the Forward button, then h2, meta and .mail-body. */
        var view = add(content, "mail-content-view");
        state.forwardButton = makeForward(add(view, "mail-actions"));
        add(view, "", originalSubject, "h2");
        var meta = add(view, "");
        var person = add(meta, "");
        add(person, "", "Ana");
        add(person, "", "to: me@example.com");
        add(meta, "text-sm text-gray", "Dec 14, 2026 10:24");
        var inboxBody = add(view, "mail-body");
        inboxBody.innerHTML = "<p>" + (options.bodyText == null
            ? MARKER + " approve the budget" : options.bodyText) + "</p>";
        var files = add(view, "mail-attachments");
        (options.files || ["report.pdf", "budget.xlsx"]).forEach(function (name) {
            add(add(files, "mail-attachment", null, "button"), "mail-attachment-name", name, "span");
        });
        state.source = view;
        state.sourceBody = inboxBody;
    } else if (options.withMessage !== false) {
        /* The shipped thread renderer nests body, sender, date and Forward in
         * the same .thread-message element. */
        var message = add(content, "thread-message", null, "details");
        add(message, "thread-from", "<ana@example.com>");
        add(message, "thread-date", "Dec 14, 2026 10:24");
        if (options.bodyText !== null) {
            var bodyNode = add(message, options.bodyClass || "mail-body-plain",
                options.bodyText == null ? MARKER + " approve the budget" : options.bodyText);
            if (options.bodyHtml != null) bodyNode.innerHTML = options.bodyHtml;
            state.sourceBody = bodyNode;
        }
        state.forwardButton = makeForward(message);
        var reply = doc.createElement("button");
        reply.setAttribute("data-reply-from", "ana@example.com");
        reply.setAttribute("data-reply-subject", "Re: " + originalSubject);
        reply.setAttribute("data-in-reply-to", "<message-1@example.com>");
        message.appendChild(reply);
        state.replyButton = reply;
        state.source = message;

        /* Middle of a three-message thread: the forward action and the quote
         * must resolve to this message only, never its neighbours. */
        if (options.middle) {
            function adjacent(text) {
                var sibling = add(content, "thread-message", null, "details");
                add(sibling, "thread-from", "<other@example.com>");
                add(sibling, "thread-date", "Dec 13, 2026 09:00");
                add(sibling, "mail-body-plain", text);
                makeForward(sibling);
                return sibling;
            }
            var older = adjacent("OLDER-ADJACENT old decision");
            content.children.pop();
            older.parentNode = content;
            content.children.unshift(older);
            content.appendChild(adjacent("NEWER-ADJACENT later reply"));
        }
    }

    ctx.mailSessionReady = function () { return Promise.resolve(); };
    ctx.mailHasSession = function () { return false; };
    ctx.mailAuthHeaders = function () { return {}; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailFetch = function (url, init) {
        state.sends.push({
            url: String(url),
            body: init && init.body ? JSON.parse(init.body) : null,
        });
        return Promise.resolve({
            ok: true,
            status: 200,
            json: function () { return Promise.resolve({ data: [] }); },
            text: function () { return Promise.resolve(""); },
        });
    };
    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };
    ctx.refreshMailList = function () {};
    function setRecipient(name, value) {
        var field = doc.getElementById("compose-" + name);
        if (field) field.value = String(value || "");
    }
    ctx.GBRecipientChips = {
        hasInvalid: function () { return []; },
        valueFor: function (name) {
            var field = doc.getElementById("compose-" + name);
            return field ? String(field.value || "") : "";
        },
        setValues: function (values) {
            ["to", "cc", "bcc"].forEach(function (name) {
                setRecipient(name, values && values[name]);
            });
        },
        reset: function () {
            ["to", "cc", "bcc"].forEach(function (name) { setRecipient(name, ""); });
        },
    };
    ctx.GBMailDrafts = {
        begin: function () { state.draftsBegun += 1; },
        forget: function () {},
        clear: function () {},
    };
    ctx.__mailPendingAttachments = options.pendingAttachments || [];

    load("mail/modules/01_compose.js", sandbox);
    load("mail/modules/01c_mail_forward.js", sandbox);

    var legacyCalls = 0;
    doc.addEventListener("click", function () { legacyCalls += 1; }, true);

    function click(target) {
        var event = {
            target: target,
            prevented: 0,
            propagated: 0,
            stopped: false,
            preventDefault: function () { this.prevented += 1; },
            stopPropagation: function () { this.propagated += 1; },
            stopImmediatePropagation: function () { this.stopped = true; },
        };
        var handlers = (doc._listeners.click || []).slice();
        for (var i = 0; i < handlers.length; i += 1) {
            if (event.stopped) break;
            handlers[i](event);
        }
        return event;
    }

    function submit() {
        var handlers = doc._listeners.submit || [];
        assert(handlers.length === 1, "the composer binds exactly one submit handler");
        handlers[0]({
            target: form,
            preventDefault: function () {},
            stopPropagation: function () {},
        });
        return settle();
    }

    return {
        ctx: ctx, state: state, doc: doc, form: form, to: to, cc: cc, bcc: bcc,
        subject: subject, thread: thread, body: body, hidden: hidden,
        attachments: attachments, modal: modal, sendButton: sendButton,
        click: click, submit: submit,
        legacyCalls: function () { return legacyCalls; },
    };
}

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

    // A note typed above the quote is sent together with the original.
    app.to.value = "new@example.com";
    return app.submit().then(function () {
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

test("an original with no readable body is handled explicitly", function () {
    var app = boot({ bodyText: null, subject: "" });
    forward(app);
    assert(app.subject.value === "", "an empty subject stays empty (verbatim)");
    assert(app.body.innerHTML.indexOf("data-mail-forward-empty") >= 0,
        "the composer says the original had no text instead of silently sending nothing");
    assert(app.body.innerHTML.indexOf("no text body") >= 0,
        "the empty-original explanation is visible");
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
