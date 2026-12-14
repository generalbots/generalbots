"use strict";

/*
 * #3486 — offline regression for the conversation context module.
 *
 * The shipped `mail/modules/09_thread_context.js` runs in a tiny DOM. It proves:
 *   1. Ask/Summarize/Commitments/Draft post the editable intent, reference and
 *      exactly the message ids the reader selected — never the whole thread;
 *   2. a failed assistant or follow-up answer is an alert, not a fake result;
 *   3. related records link/unlink by an explicit kind and id, and a failure
 *      reports an error instead of claiming success;
 *   4. "Use draft" writes plain text through textContent, so an answer cannot
 *      inject markup into the composer;
 *   5. search resolves the active related-record tab and leaves an honest
 *      message when the request fails.
 *
 * Run: node botui/ui/suite/mail/tests/3486_thread_context_test.js
 */

var h = require("../../tests/shared_ui_harness");

var test = h.test;
var assert = h.assert;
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

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var calls = [];
    var notices = [];
    var opened = 0;
    var mode = { status: 200, text: "<article class=\"mail-assist-card\">answer</article>", reject: false };
    var follow = { status: 200, text: "<p id=\"mail-followup-done\">created</p>" };
    var link = { status: 200, text: "<div class=\"mail-thread-context\">linked</div>" };
    var search = { status: 200, text: "<p>Ana</p>" };
    var tracking = { revoke: 200, delete: 200, prefs: 200 };
    sandbox.context.location = { search: "" };
    sandbox.context.showNotification = function (message, kind) {
        notices.push({ message: String(message), kind: kind });
    };
    sandbox.context.openCompose = function () { opened += 1; };
    sandbox.context.fetch = function (url, init) {
        var target = String(url);
        var request = { url: target, init: init || {}, body: init && init.body ? JSON.parse(init.body) : null };
        calls.push(request);
        if (target.indexOf("/assist") >= 0) {
            if (mode.reject) return Promise.reject(new Error("offline"));
            return response(mode.status, mode.text);
        }
        if (target.indexOf("/follow-up") >= 0) {
            if (follow.reject) return Promise.reject(new Error("offline"));
            return response(follow.status, follow.text);
        }
        if (target.indexOf("/records?") >= 0) {
            if (search.reject) return Promise.reject(new Error("offline"));
            return response(search.status, search.text);
        }
        if (target.indexOf("/revoke/") >= 0) {
            return response(tracking.revoke, "<div class=\"mail-tracking-detail\">revoked</div>");
        }
        if (target.indexOf("/tracking/") >= 0 && target.indexOf("/record/") < 0) {
            return response(tracking.revoke, "<div class=\"mail-tracking-detail\">revoked</div>");
        }
        if (target.indexOf("/record/") >= 0) {
            return response(tracking.delete, "{}");
        }
        if (target.indexOf("/notifications") >= 0) {
            return response(tracking.prefs, "{}");
        }
        if (target.indexOf("/link") >= 0 || target.indexOf("/unlink") >= 0) {
            if (link.reject) return Promise.reject(new Error("offline"));
            return response(link.status, link.text);
        }
        return response(404, "");
    };
    load("mail/modules/09_thread_context.js", sandbox);
    return {
        api: sandbox.context.MailContext,
        context: sandbox.context,
        doc: doc,
        calls: calls,
        notices: notices,
        opened: function () { return opened; },
        mode: mode,
        follow: follow,
        link: link,
        search: search,
        tracking: tracking,
    };
}

function flush() {
    var chain = Promise.resolve();
    for (var i = 0; i < 30; i += 1) chain = chain.then(function () {});
    return chain;
}

function launcher(doc, thread, kind) {
    var container = el(doc, null, "div");
    container.className = kind || "mail-assist-launcher";
    container.setAttribute("data-thread-id", thread);
    var intent = el(doc, null, "input");
    intent.value = "What did Ana promise?";
    var reference = el(doc, null, "input");
    reference.value = "thread:" + thread;
    container.querySelector = function (selector) {
        if (selector === ".mail-assist-intent") return intent;
        if (selector === ".mail-assist-reference") return reference;
        return null;
    };
    return { container: container, intent: intent, reference: reference };
}

test("assist posts the editable intent and only the selected messages", function () {
    var ui = boot();
    var scope = launcher(ui.doc, "t1");
    var selected = [
        { value: "m1", className: "mail-assist-scope", checked: true },
        { value: "m2", className: "mail-assist-scope", checked: false },
        { value: "m3", className: "mail-assist-scope", checked: true },
    ];
    scope.container.querySelectorAll = function () {
        return selected.filter(function (input) { return input.checked; });
    };
    var button = el(ui.doc, null, "button");
    button.setAttribute("data-mode", "commitments");
    button.closest = function (selector) { return selector.indexOf("mail-assist-launcher") >= 0 ? scope.container : null; };
    var result = el(ui.doc, "mail-assist-result-t1");
    ui.api.assist(button);
    return flush().then(function () {
        var call = ui.calls.filter(function (entry) { return entry.url.indexOf("/assist") >= 0; })[0];
        assert(call, "the assistant request was sent");
        assert(call.url === "/api/email/thread/t1/assist", "the thread id is encoded into the route: " + call.url);
        assert(call.body.mode === "commitments", "the chosen mode is carried");
        assert(call.body.intent === "What did Ana promise?", "the editable intent is carried");
        assert(call.body.reference === "thread:t1", "the reference is carried");
        assert(JSON.stringify(call.body.message_ids) === JSON.stringify(["m1", "m3"]),
            "only checked messages are in scope: " + JSON.stringify(call.body.message_ids));
        assert(result.innerHTML.indexOf("answer") >= 0, "the server answer is shown in the result region");
        assert(button.disabled === false, "the launcher is usable again");
    });
});

test("a failed assist is an alert and never a fabricated answer", function () {
    var ui = boot();
    ui.mode.status = 503;
    var scope = launcher(ui.doc, "t2");
    scope.container.querySelectorAll = function () { return []; };
    var button = el(ui.doc, null, "button");
    button.setAttribute("data-mode", "ask");
    button.closest = function (selector) { return selector.indexOf("mail-assist-launcher") >= 0 ? scope.container : null; };
    var result = el(ui.doc, "mail-assist-result-t2");
    ui.api.assist(button);
    return flush().then(function () {
        assert(result.innerHTML.indexOf('role="alert"') >= 0, "the failure is an alert");
        assert(result.innerHTML.indexOf("could not answer") >= 0, "the failure explains itself");
        assert(result.innerHTML.indexOf("<article") < 0, "no fake answer is left behind");
    });
});

test("follow-up posts the explicit action and uses one selected message scope", function () {
    var ui = boot();
    var aside = launcher(ui.doc, "t3");
    aside.container.querySelectorAll = function () { return [{ value: "m9" }, { value: "m10" }]; };
    ui.doc.querySelector = function (selector) {
        return selector === '.mail-assist-launcher[data-thread-id="t3"]' ? aside.container : null;
    };
    var follow = launcher(ui.doc, "t3", "mail-followup-launcher");
    var button = el(ui.doc, null, "button");
    button.setAttribute("data-followup", "task");
    button.closest = function (selector) { return selector.indexOf("mail-followup-launcher") >= 0 ? follow.container : null; };
    el(ui.doc, "mail-followup-result-t3");
    ui.api.followUp(button);
    return flush().then(function () {
        var call = ui.calls.filter(function (entry) { return entry.url.indexOf("/follow-up") >= 0; })[0];
        assert(call, "the follow-up request was sent");
        assert(call.url === "/api/email/thread/t3/follow-up", "the thread route is used: " + call.url);
        assert(call.body.action === "task", "the requested action is carried");
        assert(call.body.title, "the destination title is carried");
        assert(JSON.stringify(call.body.attachments) === "[]", "no unselected attachment is sent");
        assert(call.body.note === "m9,m10", "the selected message scope is recorded");
        assert(ui.opened() === 0, "a follow-up does not open the composer");
    });
});

test("link and unlink name the related record and report failure honestly", function () {
    var ui = boot();
    var panel = el(ui.doc, null, "div");
    panel.className = "mail-thread-context";
    panel.setAttribute("data-thread-id", "t4");
    var button = el(ui.doc, null, "button");
    button.setAttribute("data-kind", "contact");
    button.setAttribute("data-record-id", "c1");
    button.closest = function (selector) { return selector === ".mail-thread-context" ? panel : null; };
    ui.api.link(button, true);
    return flush().then(function () {
        var call = ui.calls.filter(function (entry) { return entry.url.indexOf("/link") >= 0; })[0];
        assert(call.url === "/api/email/thread/t4/link", "the link route names the thread: " + call.url);
        assert(call.body.record_type === "contact" && call.body.record_id === "c1",
            "the explicit record is carried");
        assert(panel.innerHTML.indexOf("linked") >= 0, "the panel is refreshed from the server");
        ui.link.reject = true;
        ui.api.link(button, false);
        return flush();
    }).then(function () {
        assert(ui.notices.length === 1 && ui.notices[0].kind === "error",
            "an unlink failure is an error notification");
        assert(ui.notices[0].message.indexOf("could not be unlinked") >= 0,
            "the failure names the action");
    });
});

test("search uses the active related-record tab and leaves an honest failure", function () {
    var ui = boot();
    var panel = el(ui.doc, null, "div");
    panel.className = "mail-thread-context";
    panel.setAttribute("data-thread-id", "t5");
    var tab = el(ui.doc, null, "button");
    tab.setAttribute("data-kind", "account");
    panel.querySelector = function (selector) {
        return selector === ".mail-context-tab.is-active" ? tab : null;
    };
    var input = el(ui.doc, null, "input");
    input.value = "Ana & Co";
    input.closest = function (selector) { return selector === ".mail-thread-context" ? panel : null; };
    var results = el(ui.doc, "mail-related-results-t5");
    ui.api.search(input);
    return flush().then(function () {
        var call = ui.calls.filter(function (entry) { return entry.url.indexOf("/records?") >= 0; })[0];
        assert(call.url.indexOf("/api/ui/email/thread/t5/records?kind=account") >= 0,
            "the active tab and thread are used: " + call.url);
        assert(call.url.indexOf("q=Ana%20%26%20Co") >= 0, "the query is encoded: " + call.url);
        assert(results.innerHTML.indexOf("Ana") >= 0, "the result fragment is shown");
        ui.search.reject = true;
        ui.api.search(input);
        return flush();
    }).then(function () {
        assert(results.textContent.indexOf("Search unavailable") >= 0,
            "a failed search says it is unavailable");
    });
});

test("use draft writes plain text and cannot inject markup into the composer", function () {
    var ui = boot();
    var card = el(ui.doc, null, "div");
    card.className = "mail-assist-card";
    var answer = el(ui.doc, null, "div");
    answer.className = "mail-assist-body";
    answer.textContent = "Hi <img src=x onerror=alert(1)>";
    card.querySelector = function (selector) { return selector === ".mail-assist-body" ? answer : null; };
    var button = el(ui.doc, null, "button");
    button.closest = function (selector) { return selector === ".mail-assist-card" ? card : null; };
    var composer = el(ui.doc, "compose-body");
    var target = {
        closest: function (selector) { return selector === ".mail-assist-use" ? button : null; },
    };
    ui.doc._listeners.click[0]({ target: target, preventDefault: function () {} });
    assert(ui.opened() === 1, "the composer is opened for the draft");
    assert(composer.textContent === "Hi <img src=x onerror=alert(1)>",
        "the answer is written as text");
    assert(composer.innerHTML === "", "no markup is written into the composer");
});

test("the context module never sends mail", function () {
    var ui = boot();
    var source = h.src("mail/modules/09_thread_context.js");
    assert(source.indexOf("/api/email/send") < 0, "no send route is present");
    assert(source.indexOf("compose-body") < 0 || source.indexOf("textContent") >= 0,
        "composer writes use textContent");
    assert(ui.calls.length === 0, "loading the module sends no request");
});

h.finish();
