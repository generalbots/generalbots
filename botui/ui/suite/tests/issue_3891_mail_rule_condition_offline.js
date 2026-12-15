#!/usr/bin/env node
"use strict";

/*
 * #3891 — "Create" in the New Rule dialog submitted Archive, Star and Delete
 * with a whitespace-only "Sender contains". The trimmed condition became "",
 * the server stored it, and the rule was active with no filter.
 *
 * Runs the shipped `mail/modules/03a_rule_form.js` in the shared tiny-DOM VM
 * with a controlled fetch and asserts:
 *   1. empty and whitespace-only senders send zero writes for every action,
 *      leave a localized reason under the field and keep focus there;
 *   2. a valid sender is trimmed and saved exactly once, even if Create is
 *      clicked again while the request is open;
 *   3. a field-specific server refusal points back at the sender field and
 *      keeps the dialog and the typed input;
 *   4. a generic failure keeps the dialog and shows an error notice;
 *   5. the action change explains what the rule will do.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3891_mail_rule_condition_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var SENDER_REASON = "Enter part of the sender address, e.g. @company.com.";
var NAME_REASON = "Give the rule a name.";

function settle() {
    var promise = Promise.resolve();
    for (var i = 0; i < 20; i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function field(doc, tag, id, value) {
    var el = doc.createElement(tag);
    el.id = id;
    el.value = value || "";
    el._validity = [];
    el._reported = 0;
    el.setCustomValidity = function (message) {
        this._validity.push(String(message || ""));
    };
    el.reportValidity = function () {
        this._reported += 1;
        return true;
    };
    doc.body.appendChild(el);
    return el;
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var raw = sandbox.raw;
    var state = { requests: [], resolvers: [], notices: [], closed: 0, reloads: 0 };

    var name = field(doc, "input", "new-rule-name", "QA");
    var sender = field(doc, "input", "new-rule-condition", "");
    var nameError = field(doc, "p", "new-rule-name-error", "");
    var senderError = field(doc, "p", "new-rule-condition-error", "");
    field(doc, "p", "new-rule-scope", "");
    var effect = field(doc, "p", "new-rule-effect", "");
    var submit = field(doc, "button", "new-rule-submit", "");

    var action = doc.createElement("select");
    action.id = "new-rule-action";
    action.value = "archive";
    action.options = [{ text: "Archive" }, { text: "Star" }, { text: "Delete" }];
    action.selectedIndex = 0;
    doc.body.appendChild(action);

    var modal = doc.createElement("dialog");
    modal.id = "new-rule-modal";
    modal.close = function () { state.closed += 1; };
    doc.body.appendChild(modal);

    raw.mailAuthHeaders = function () {
        return { "Content-Type": "application/json" };
    };
    raw.mailSuiteToken = function () {
        return "test-token";
    };
    raw.fetch = function (url, init) {
        state.requests.push({
            url: String(url),
            method: init && init.method,
            body: init && init.body ? JSON.parse(String(init.body)) : null
        });
        return new Promise(function (resolve) {
            state.resolvers.push(resolve);
        });
    };
    raw.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };

    load("mail/modules/03a_rule_form.js", sandbox);

    return {
        doc: doc,
        raw: raw,
        state: state,
        name: name,
        sender: sender,
        nameError: nameError,
        senderError: senderError,
        effect: effect,
        action: action,
        submit: submit,
        submitNow: function () {
            var prevented = 0;
            raw.GBMailRuleForm.submit({ preventDefault: function () { prevented += 1; } });
            return prevented;
        }
    };
}

function respond(app, status, payload) {
    var resolve = app.state.resolvers.shift();
    assert(resolve, "a create request is in flight");
    resolve({
        ok: status >= 200 && status < 300,
        status: status,
        json: function () {
            return Promise.resolve(payload);
        }
    });
}

function chooseAction(app, index, value) {
    app.action.selectedIndex = index;
    app.action.value = value;
    var handlers = app.action._listeners.change || [];
    handlers.forEach(function (handler) {
        handler({ target: app.action });
    });
}

test("an empty sender sends nothing for Archive, Star and Delete", function () {
    ["archive", "star", "delete"].forEach(function (action, index) {
        var app = boot();
        chooseAction(app, index, action);
        app.sender.value = "";

        assert(app.submitNow() === 1, action + ": the submit is intercepted");
        assert(app.state.requests.length === 0, action + ": no request is written");
        assert(app.sender._validity[app.sender._validity.length - 1] === SENDER_REASON,
            action + ": the field carries the localized reason");
        assert(app.sender._reported === 1, action + ": the field reports its validity");
        assert(app.doc.activeElement === app.sender, action + ": focus stays on the sender");
        assert(app.senderError.textContent === SENDER_REASON,
            action + ": the reason is visible under the field");
        assert(app.senderError.getAttribute("hidden") === null,
            action + ": the reason is not hidden");
        assert(app.state.notices.length === 0, action + ": no success notice appears");
        assert(app.state.closed === 0, action + ": the dialog stays open");
    });
});

test("a whitespace-only sender is rejected", function () {
    var app = boot();
    app.sender.value = "   ";
    app.submitNow();

    assert(app.state.requests.length === 0, "spaces do not count as a sender");
    assert(app.doc.activeElement === app.sender, "focus stays on the sender");
    assert(app.sender._validity[app.sender._validity.length - 1] === SENDER_REASON,
        "the trimmed value is what gets checked");
});

test("a valid sender is trimmed and saved exactly once", function () {
    var app = boot();
    app.name.value = "  QA rule  ";
    app.sender.value = "  @newsletter.com  ";
    chooseAction(app, 2, "delete");

    app.submitNow();
    assert(app.state.requests.length === 1, "one write for one Create");

    app.submitNow();
    assert(app.state.requests.length === 1, "a second Create while saving sends nothing");
    assert(app.submit.disabled === true, "the Create button is disabled while saving");

    var request = app.state.requests[0];
    assert(request.url === "/api/email/rules", "the write targets the rules endpoint");
    assert(request.method === "POST", "the write is a POST");
    assert(request.body.name === "QA rule", "the name is trimmed: " + request.body.name);
    assert(request.body.condition === "@newsletter.com",
        "the sender is trimmed: " + request.body.condition);
    assert(request.body.action === "delete", "the chosen action travels");

    respond(app, 200, { success: true });
    return settle().then(function () {
        assert(app.state.closed === 1, "the dialog closes once the rule is stored");
        assert(app.state.requests.length === 1, "still one write after the reply");
        assert(app.name.value === "", "the name is cleared for the next rule");
        assert(app.sender.value === "", "the sender is cleared for the next rule");
        assert(app.nameError.getAttribute("hidden") !== null, "the name reason is cleared");
        assert(app.senderError.getAttribute("hidden") !== null, "the sender reason is cleared");
        assert(app.state.notices.length === 1 &&
            app.state.notices[0].kind === "success" &&
            app.state.notices[0].message.indexOf("QA rule") >= 0,
            "the created rule is announced with its name");
        assert(app.submit.disabled === false, "the Create button is usable again");
    });
});

test("a server refusal points back at the sender field", function () {
    var app = boot();
    app.sender.value = "@company.com";
    app.submitNow();
    respond(app, 400, {
        success: false,
        field: "condition",
        error: "Sender condition is required"
    });

    return settle().then(function () {
        assert(app.state.closed === 0, "the dialog stays open");
        assert(app.sender.value === "@company.com", "the typed sender is kept");
        assert(app.sender._validity[app.sender._validity.length - 1] === SENDER_REASON,
            "the localized reason is attached to the field");
        assert(app.senderError.textContent === SENDER_REASON,
            "the reason is visible, not the server wording");
        assert(app.doc.activeElement === app.sender, "focus goes back to the sender");
        assert(app.state.notices.length === 0, "no success is announced");
    });
});

test("a server failure keeps the dialog and the input", function () {
    var app = boot();
    app.name.value = "Keep me";
    app.sender.value = "boss@company.com";
    app.submitNow();
    respond(app, 500, { success: false, error: "Database error" });

    return settle().then(function () {
        assert(app.state.closed === 0, "the dialog stays open");
        assert(app.name.value === "Keep me", "the name is kept");
        assert(app.sender.value === "boss@company.com", "the sender is kept");
        assert(app.state.notices.length === 1 &&
            app.state.notices[0].kind === "error",
            "the failure is announced as an error");
        assert(app.submit.disabled === false, "the Create button is usable again");
    });
});

test("an empty name is refused before the sender", function () {
    var app = boot();
    app.name.value = "   ";
    app.sender.value = "@company.com";
    app.submitNow();

    assert(app.state.requests.length === 0, "no request without a name");
    assert(app.doc.activeElement === app.name, "focus goes to the first missing field");
    assert(app.name._validity[app.name._validity.length - 1] === NAME_REASON,
        "the name reason is attached");
    assert(app.nameError.textContent === NAME_REASON, "the name reason is visible");
});

test("the action change explains the effect on new mail", function () {
    var app = boot();
    assert(app.effect.textContent.indexOf("Archive") >= 0,
        "the default action is explained: " + app.effect.textContent);
    assert(app.effect.textContent.indexOf("new mail") >= 0,
        "the explanation names the affected mail");

    chooseAction(app, 1, "star");
    assert(app.effect.textContent.indexOf("Star") >= 0,
        "the chosen action is explained: " + app.effect.textContent);
    assert(app.effect.textContent.indexOf("Archive") < 0,
        "the previous action is gone from the explanation");
});

h.finish();
