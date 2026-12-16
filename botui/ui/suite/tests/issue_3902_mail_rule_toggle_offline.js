#!/usr/bin/env node
"use strict";

/*
 * #3902 — the switch on a saved mail rule only changed the checkbox. Flipping
 * it never wrote the rule, so the next list render put it back.
 *
 * Runs the shipped `mail/modules/03_bulk_actions.js` in the shared tiny-DOM VM
 * with a controlled fetch and asserts:
 *   1. on -> off sends one update for the clicked rule (not its neighbour);
 *   2. off -> on sends one update and shows the acknowledged value;
 *   3. a rejected update restores the confirmed value, re-enables the switch
 *      and leaves a visible reason;
 *   4. a second event while the first write is in flight is ignored.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3902_mail_rule_toggle_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var RULE_ONE = "11111111-1111-4111-8111-111111111111";
var RULE_TWO = "22222222-2222-4222-8222-222222222222";

function settle() {
    var promise = Promise.resolve();
    for (var i = 0; i < 20; i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function rule(doc, list, id, name, active) {
    var item = doc.createElement("div");
    item.className = "rule-item";
    item.setAttribute("data-rule-id", id);

    var header = doc.createElement("div");
    header.className = "rule-header";
    var title = doc.createElement("span");
    title.className = "rule-name";
    title.textContent = name;
    header.appendChild(title);

    var toggle = doc.createElement("label");
    toggle.className = "toggle-label";
    var box = doc.createElement("input");
    box.setAttribute("type", "checkbox");
    box.className = "rule-toggle";
    box.setAttribute("role", "switch");
    box.dataset.ruleId = id;
    box.dataset.ruleActive = active ? "1" : "0";
    box.checked = active;
    toggle.appendChild(box);
    header.appendChild(toggle);
    item.appendChild(header);

    var status = doc.createElement("p");
    status.className = "rule-status";
    status.setAttribute("data-rule-status", "");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    item.appendChild(status);

    list.appendChild(item);
    return { item: item, box: box };
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var raw = sandbox.raw;
    var state = { requests: [], resolvers: [], notices: [], handler: null };

    var list = doc.createElement("div");
    list.className = "rules-list";
    doc.body.appendChild(list);
    var first = rule(doc, list, RULE_ONE, "Vendor", true);
    var second = rule(doc, list, RULE_TWO, "Vendor", true);

    raw.fetch = function (url, init) {
        state.requests.push({
            url: String(url),
            method: init && init.method,
            body: init && init.body ? JSON.parse(String(init.body)) : null,
        });
        return new Promise(function (resolve) {
            state.resolvers.push(resolve);
        });
    };
    raw.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };

    load("mail/modules/03_bulk_actions.js", sandbox);

    var handlers = doc.body._listeners.change || [];
    assert(handlers.length === 1, "the module binds one rule change listener");
    state.handler = handlers[0];

    return {
        doc: doc,
        first: first,
        second: second,
        state: state,
        fire: function (box) {
            state.handler({ target: box });
        },
    };
}

function respond(state, payload) {
    var resolve = state.resolvers.shift();
    assert(resolve, "an update is in flight");
    resolve(payload);
}

function acknowledged(isActive) {
    return {
        ok: true,
        status: 200,
        json: function () {
            return Promise.resolve({ success: true, is_active: isActive });
        },
    };
}

function rejected(status) {
    return {
        ok: false,
        status: status,
        json: function () {
            return Promise.resolve({ success: false, error: "write rejected" });
        },
    };
}

test("on -> off writes once for the clicked rule", function () {
    var app = boot();
    var box = app.second.box;
    app.second.box.checked = false;
    app.second.box.focus();
    app.fire(box);

    assert(app.state.requests.length === 1, "one write for one flip");
    assert(app.state.requests[0].url === "/api/email/rules/" + RULE_TWO + "/enabled",
        "the write names the clicked rule: " + app.state.requests[0].url);
    assert(app.state.requests[0].method === "POST", "the update is a POST");
    assert(app.state.requests[0].body.is_active === false, "the payload carries the off state");
    assert(box.disabled === true, "the switch is disabled while the write is in flight");
    assert(app.first.box.checked === true && app.first.box.disabled === false,
        "the similarly named neighbour is untouched");

    app.fire(box);
    assert(app.state.requests.length === 1, "a second event during the write sends nothing");

    respond(app.state, acknowledged(false));
    return settle().then(function () {
        assert(box.checked === false, "the row keeps the acknowledged off state");
        assert(box.dataset.ruleActive === "0", "the confirmed state is remembered");
        assert(box.disabled === false, "the switch is usable again");
        assert(app.doc.activeElement === box, "keyboard focus returns to the switch");
        assert(app.state.notices.length === 1 &&
            app.state.notices[0].message === "Rule disabled" &&
            app.state.notices[0].kind === "success", "the off state is announced");
    });
});

test("off -> on writes the enabled flag", function () {
    var app = boot();
    var box = app.first.box;
    app.first.box.checked = false;
    app.first.box.dataset.ruleActive = "0";
    box.disabled = false;
    box.checked = true;
    app.fire(box);

    assert(app.state.requests.length === 1, "one write for one flip");
    assert(app.state.requests[0].url === "/api/email/rules/" + RULE_ONE + "/enabled",
        "the write names the first rule");
    assert(app.state.requests[0].body.is_active === true, "the payload carries the on state");

    respond(app.state, acknowledged(true));
    return settle().then(function () {
        assert(box.checked === true, "the row keeps the acknowledged on state");
        assert(box.dataset.ruleActive === "1", "the confirmed state is remembered");
        assert(app.state.notices.length === 1 &&
            app.state.notices[0].message === "Rule enabled", "the on state is announced");
    });
});

test("a failed update restores the confirmed value with a reason", function () {
    var app = boot();
    var box = app.first.box;
    box.checked = false;
    app.fire(box);

    assert(app.state.requests.length === 1, "the flip attempted one write");
    respond(app.state, rejected(503));
    return settle().then(function () {
        assert(box.checked === true, "the checkbox rolls back to the confirmed on state");
        assert(box.dataset.ruleActive === "1", "the confirmed state is unchanged");
        assert(box.disabled === false, "the switch is usable again after failure");
        var line = app.first.item.querySelector(".rule-status");
        assert(line && line.textContent === "Could not update the rule. Try again.",
            "the row shows the failure reason");
        assert(app.state.notices.length === 1 &&
            app.state.notices[0].kind === "error" &&
            app.state.notices[0].message === "Could not update the rule. Try again.",
            "the failure is visible and announced");
    });
});

h.finish();
