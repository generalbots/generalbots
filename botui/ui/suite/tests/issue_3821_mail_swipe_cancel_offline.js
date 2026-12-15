#!/usr/bin/env node
"use strict";

/*
 * #3821 — a cancelled swipe direction or a second finger could still archive
 * a conversation. The shipped `mail/modules/09c_mail_swipe.js` is loaded in
 * the shared tiny-DOM VM with a recording triage double, and the handler-level
 * traces from the issue are replayed against one synthetic row:
 *
 *   1. direction reversal before release      -> no archive
 *   2. a second pointer joining               -> no archive
 *   3. pointercancel                          -> no archive
 *   4. a completed left swipe past threshold  -> exactly one archive
 *   5. lost pointer capture                   -> no archive, next swipe works
 *
 * Also covers excessive vertical travel and a #mail-list swap between down and
 * up. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3821_mail_swipe_cancel_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { archives: [] };

    var list = doc.createElement("div");
    list.id = "mail-list";
    doc.body.appendChild(list);

    var row = doc.createElement("div");
    row.setAttribute("class", "mail-item mail-item-thread");
    row.setAttribute("data-thread-id", "thread-1");
    row.closest = function (selector) {
        return selector === ".mail-item" ? row : null;
    };
    list.appendChild(row);

    doc.querySelectorAll = function (selector) {
        if (selector === "#mail-list .mail-item") return [row];
        return [];
    };

    ctx.GBMailTriage = {
        archiveIds: function (ids, scope) {
            state.archives.push({ ids: ids.slice(), scope: scope });
            return Promise.resolve(true);
        },
        scopeOf: function () { return "thread"; },
        state: {},
    };

    load("mail/modules/09c_mail_swipe.js", sandbox);

    function fire(type, props) {
        var event = {
            type: type,
            pointerType: "touch",
            pointerId: 1,
            clientX: 0,
            clientY: 0,
            target: row,
            currentTarget: list,
            preventDefault: function () {},
            stopPropagation: function () {},
        };
        Object.keys(props || {}).forEach(function (key) { event[key] = props[key]; });
        (list._listeners[type] || []).forEach(function (handler) { handler(event); });
        return event;
    }

    return {
        doc: doc,
        ctx: ctx,
        state: state,
        list: list,
        row: row,
        fire: fire,
    };
}

function swipeTo(app, id, x, y) {
    app.fire("pointermove", { pointerId: id, clientX: x, clientY: y });
}

test("#3821 direction reversal before release does not archive", function () {
    var app = boot();

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100 });
    swipeTo(app, 1, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"),
        "the deliberate left move reveals the Archive affordance");

    swipeTo(app, 1, 239, 103);
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "moving back past the threshold clears the reveal");
    app.fire("pointerup", { pointerId: 1, clientX: 239, clientY: 103 });

    assert(app.state.archives.length === 0,
        "a reversed swipe dispatches no archive call");
});

test("#3821 excessive vertical travel cancels an armed row", function () {
    var app = boot();

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100 });
    swipeTo(app, 1, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"), "the row is armed before the scroll");

    swipeTo(app, 1, 237, 195);
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "vertical travel clears the armed class instead of leaving it stale");
    app.fire("pointerup", { pointerId: 1, clientX: 237, clientY: 195 });

    assert(app.state.archives.length === 0,
        "releasing after a vertical scroll archives nothing");
});

test("#3821 a second pointer cancels the first finger", function () {
    var app = boot();

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100 });
    swipeTo(app, 1, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"), "pointer 1 arms Archive");

    app.fire("pointerdown", { pointerId: 2, clientX: 200, clientY: 120 });
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "the second finger cancels the reveal immediately");

    app.fire("pointerup", { pointerId: 2, clientX: 200, clientY: 120 });
    assert(app.state.archives.length === 0,
        "releasing the second finger does not confirm pointer 1");
    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101 });
    assert(app.state.archives.length === 0,
        "releasing the cancelled first finger dispatches nothing");
});

test("#3821 pointercancel clears the gesture without an action", function () {
    var app = boot();

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100 });
    swipeTo(app, 1, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"), "the swipe reaches the threshold");

    app.fire("pointercancel", { pointerId: 1 });
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "pointercancel clears the armed class");
    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101 });

    assert(app.state.archives.length === 0,
        "a cancelled pointer cannot archive on release");
});

test("#3821 a completed left swipe archives the row exactly once", function () {
    var app = boot();

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100 });
    swipeTo(app, 1, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"),
        "the completed swipe keeps a visible reveal before release");

    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101 });

    assert(app.state.archives.length === 1,
        "one completed swipe dispatches exactly one archive call");
    assert(app.state.archives[0].ids.length === 1 &&
        app.state.archives[0].ids[0] === "thread-1",
        "the call carries the armed row's thread id");
    assert(app.state.archives[0].scope === "thread",
        "the call uses the row's own scope");
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "the reveal is cleared after dispatch");

    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101 });
    assert(app.state.archives.length === 1,
        "a repeated pointerup does not replay the action");
});

test("#3821 losing pointer capture cancels and leaves the next swipe usable", function () {
    var app = boot();

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100 });
    swipeTo(app, 1, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"),
        "the row is armed before capture is lost");

    app.fire("lostpointercapture", { pointerId: 1 });
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "lost capture clears the reveal");
    assert(app.state.archives.length === 0,
        "the pointer that lost capture dispatches nothing");

    // The list never sees that pointer again; a stale id must not make the
    // next real finger look like multitouch.
    app.fire("pointerdown", { pointerId: 3, clientX: 240, clientY: 100 });
    swipeTo(app, 3, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"),
        "a fresh single-pointer swipe still arms after the abandoned pointer");
    app.fire("pointerup", { pointerId: 3, clientX: 140, clientY: 101 });
    assert(app.state.archives.length === 1,
        "the next deliberate swipe archives exactly once");

    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101 });
    assert(app.state.archives.length === 1,
        "a late up for the abandoned pointer does not replay the action");
});

test("#3821 replacing the list between down and up cancels the gesture", function () {
    var app = boot();

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100 });
    swipeTo(app, 1, 140, 101);
    assert(app.row.classList.contains("mail-swipe-armed"), "the row is armed before the swap");

    (app.doc._listeners["htmx:afterSwap"] || []).forEach(function (handler) {
        handler({ detail: { target: app.list } });
    });
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "the list swap clears the stale reveal");
    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101 });

    assert(app.state.archives.length === 0,
        "a row from the replaced list cannot archive");
});

h.finish();
