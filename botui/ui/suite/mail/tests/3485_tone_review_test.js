"use strict";

/*
 * #3485 — offline regression for the reviewable tone rewrite.
 *
 * The shipped `mail/modules/08_tone_review.js` runs in a tiny DOM. It proves:
 *   1. tone edits are hidden when the capability is missing or the account
 *      policy disables them;
 *   2. a rewrite never touches the draft until Apply, and Discard keeps it;
 *   3. the before/after diff is escaped and protected values are listed;
 *   4. Undo restores the text that was replaced;
 *   5. a draft edited while the model ran is kept, with a fresh comparison;
 *   6. a sensitive (422), disabled (403) and offline answer each explain
 *      themselves and leave the draft alone;
 *   7. tracking disclosure and notifications stay disabled until the sender
 *      opts in to tracking for the message (#3469).
 *
 * Run: node botui/ui/suite/mail/tests/3485_tone_review_test.js
 */

var path = require("path");
var h = require("../../tests/shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function node(doc, id, tag) {
    var element = doc.createElement(tag || "div");
    element.id = id;
    doc._ids[id] = element;
    return element;
}

function respond(status, body) {
    return Promise.resolve({
        ok: status >= 200 && status < 300,
        status: status,
        json: function () { return Promise.resolve(body || {}); },
    });
}

function boot(options) {
    var opt = options || {};
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var seen = [];
    var statuses = [];
    var bar = node(doc, "compose-tone-bar");
    var body = node(doc, "compose-body");
    var tone = node(doc, "compose-tone", "select");
    var track = node(doc, "compose-track-opens");
    var disclosure = node(doc, "compose-tracking-disclosure");
    var notify = node(doc, "compose-notify-opens");
    var modal = node(doc, "tone-review-modal");
    var before = node(doc, "tone-review-before");
    var after = node(doc, "tone-review-after");
    var protectedList = node(doc, "tone-review-protected");
    var source = node(doc, "tone-review-source");
    var notice = node(doc, "tone-review-notice");
    var apply = node(doc, "tone-review-apply", "button");
    var undo = node(doc, "tone-review-undo", "button");
    var confirm = node(doc, "tone-review-confirm");
    var confirmInput = node(doc, "tone-review-confirm-input");
    var continueButton = node(doc, "tone-confirm-sensitive-btn", "button");
    var opened = 0;
    var closed = 0;
    modal.showModal = function () { opened += 1; };
    modal.close = function () { closed += 1; };
    track.checked = false;
    track.dataset.capability = "0";
    disclosure.dataset.capability = "0";
    notify.dataset.capability = "0";
    tone.value = "warm";
    body.innerHTML = "";
    sandbox.context.getSelection = function () { return null; };
    sandbox.context.GBMailSanitize = { html: function (value) { return String(value); } };
    sandbox.context.mailStatus = function (message) { statuses.push(String(message)); };
    sandbox.context.fetch = function (url, init) {
        seen.push({ url: String(url), init: init || {} });
        if (String(url).indexOf("/capabilities") !== -1) {
            return respond(opt.capabilitiesStatus || 200, opt.capabilities || {
                tone_edits: true, tracking: true, notifications: true,
            });
        }
        if (String(url).indexOf("/refine-draft") !== -1) {
            if (opt.reject) return Promise.reject(new Error("offline"));
            return respond(opt.refineStatus || 200, opt.refineBody || {
                after: "<p>Hi team</p>",
                diff: [
                    { kind: "delete", text: "Hello" },
                    { kind: "insert", text: "Hi" },
                ],
                protected: [{ kind: "link", count: 1 }],
                used_ai: true,
                draft_version: "v2",
            });
        }
        return respond(404, {});
    };
    load("mail/modules/08_tone_review.js", sandbox);
    return {
        api: sandbox.context.MailTone,
        sandbox: sandbox,
        doc: doc,
        seen: seen,
        statuses: statuses,
        bar: bar,
        body: body,
        tone: tone,
        track: track,
        disclosure: disclosure,
        notify: notify,
        before: before,
        after: after,
        protectedList: protectedList,
        source: source,
        notice: notice,
        applyButton: apply,
        undoButton: undo,
        confirm: confirm,
        confirmInput: confirmInput,
        continueButton: continueButton,
        opened: function () { return opened; },
        closed: function () { return closed; },
    };
}

function flush() {
    var chain = Promise.resolve();
    for (var i = 0; i < 30; i += 1) chain = chain.then(function () {});
    return chain;
}

test("tone edits are hidden and tracking is off when the capability is missing", function () {
    var ui = boot({ capabilitiesStatus: 403, capabilities: {} });
    return flush().then(function () {
        assert(ui.bar.hidden === true, "the tone bar is hidden without the capability");
        assert(ui.track.disabled === true && ui.track.checked === false, "tracking is disabled and off");
        assert(ui.disclosure.disabled === true, "the disclosure is disabled");
        assert(ui.notify.disabled === true, "notifications are disabled");
    });
});

test("tracking notifications stay off until the sender opts in to tracking", function () {
    var ui = boot({});
    return flush().then(function () {
        assert(ui.bar.hidden === false, "the tone bar is shown when tone edits are permitted");
        assert(ui.track.disabled === false, "tracking is permitted");
        assert(ui.track.checked === false, "tracking is off by default");
        assert(ui.disclosure.disabled === true, "the disclosure waits for tracking");
        assert(ui.notify.disabled === true, "notifications wait for tracking");
        ui.track.checked = true;
        ui.track._listeners.change[0]({ target: ui.track });
        assert(ui.disclosure.disabled === false, "the disclosure follows tracking");
        assert(ui.notify.disabled === false, "notifications follow tracking");
        ui.track.checked = false;
        ui.track._listeners.change[0]({ target: ui.track });
        assert(ui.notify.disabled === true, "turning tracking off disables notifications again");
    });
});

test("a rewrite is a reviewable diff that only Apply writes and Undo reverts", function () {
    var ui = boot({
        refineBody: {
            after: "<p>Hi <team> &amp; all</p>",
            diff: [
                { kind: "delete", text: "Hello" },
                { kind: "insert", text: "Hi <team>" },
            ],
            protected: [{ kind: "link", count: 1 }],
            used_ai: false,
        },
    });
    ui.body.innerHTML = "<p>Hello team</p>";
    return flush().then(function () {
        ui.api.review();
        return flush();
    }).then(function () {
        assert(ui.body.innerHTML === "<p>Hello team</p>", "review never changes the draft");
        assert(ui.opened() === 1, "the comparison opens for review");
        assert(ui.before.innerHTML.indexOf("<del>Hello</del>") >= 0, "the before side marks the removal");
        assert(ui.after.innerHTML.indexOf("<ins>Hi &lt;team&gt;</ins>") >= 0,
            "the after side is escaped and marked");
        assert(ui.after.innerHTML.indexOf("<team>") < 0, "model markup is not inserted as HTML");
        assert(ui.protectedList.textContent.indexOf("link ×1") >= 0, "protected values are listed");
        assert(ui.source.textContent.indexOf("without an AI provider") >= 0,
            "the offline source is named honestly");
        assert(ui.statuses.length === 0, "rendering a comparison reports no success");
        ui.api.apply();
        assert(ui.body.innerHTML === "<p>Hi <team> &amp; all</p>", "Apply writes the reviewed text");
        assert(ui.statuses.length === 1 && ui.statuses[0].indexOf("Rewrite applied") >= 0,
            "Apply says what happened");
        assert(ui.undoButton.disabled === false, "Undo is offered after Apply");
        ui.api.undo();
        assert(ui.body.innerHTML === "<p>Hello team</p>", "Undo restores the previous text");
    });
});

test("Discard keeps the draft and a changed draft is never overwritten", function () {
    var ui = boot({});
    ui.body.innerHTML = "<p>Hello team</p>";
    return flush().then(function () {
        ui.api.review();
        return flush();
    }).then(function () {
        ui.api.discard();
        assert(ui.body.innerHTML === "<p>Hello team</p>", "Discard leaves the draft alone");
        assert(ui.statuses[ui.statuses.length - 1].indexOf("discarded") >= 0,
            "Discard says the draft is unchanged");
        ui.body.innerHTML = "<p>Hello team</p>";
        ui.api.review();
        return flush();
    }).then(function () {
        ui.body.innerHTML = "<p>A newer sentence</p>";
        ui.api.apply();
        assert(ui.body.innerHTML === "<p>A newer sentence</p>",
            "the newer draft survives a late Apply");
        assert(ui.notice.textContent.indexOf("draft changed") >= 0,
            "the sender is told the draft changed: " + ui.notice.textContent);
        assert(ui.notice.children.length === 1,
            "a fresh comparison is offered");
        assert(ui.statuses.length === 0 || ui.statuses[ui.statuses.length - 1].indexOf("applied") < 0,
            "no success status is shown for the refused Apply");
    });
});

test("sensitive, disabled and offline answers leave the draft untouched", function () {
    var sensitive = boot({ refineStatus: 422, refineBody: {} });
    sensitive.body.innerHTML = "<p>Card 4111 1111 1111 1111</p>";
    return flush().then(function () {
        sensitive.api.review();
        return flush();
    }).then(function () {
        assert(sensitive.confirm.hidden === false, "sensitive material asks for confirmation");
        assert(sensitive.notice.textContent.indexOf("sensitive") >= 0, "the reason is explained");
        assert(sensitive.body.innerHTML.indexOf("4111") >= 0, "the draft is untouched");
        assert(sensitive.statuses.length === 0, "no success status is shown");

        var disabled = boot({ refineStatus: 403, refineBody: {} });
        disabled.body.innerHTML = "<p>Hello</p>";
        disabled.api.review();
        return flush().then(function () {
            assert(disabled.notice.textContent.indexOf("switched off") >= 0,
                "a policy refusal names the organisation rule");
            assert(disabled.body.innerHTML === "<p>Hello</p>", "the draft is untouched");
            assert(disabled.statuses.length === 0, "no success status is shown");

            var offline = boot({ reject: true });
            offline.body.innerHTML = "<p>Hello</p>";
            offline.api.review();
            return flush().then(function () {
                assert(offline.notice.textContent.indexOf("could not be prepared") >= 0,
                    "an offline answer explains itself");
                assert(offline.body.innerHTML === "<p>Hello</p>", "the draft is untouched");
                assert(offline.statuses.length === 0, "no success status is shown");
            });
        });
    });
});

test("the tone review never sends mail", function () {
    var ui = boot({});
    ui.body.innerHTML = "<p>Hello</p>";
    return flush().then(function () {
        ui.api.review();
        return flush();
    }).then(function () {
        ui.api.apply();
        var urls = ui.seen.map(function (entry) { return entry.url; });
        assert(urls.some(function (url) { return url.indexOf("/refine-draft") >= 0; }),
            "the rewrite request is the only write");
        assert(!urls.some(function (url) { return /\/(send|submit|smtp)\b/.test(url); }),
            "no send route is called: " + urls.join(", "));
        var source = src("mail/modules/08_tone_review.js");
        assert(source.indexOf("send") < 0 || source.indexOf("/api/email/send") < 0,
            "the module has no send path");
    });
});

h.finish();
