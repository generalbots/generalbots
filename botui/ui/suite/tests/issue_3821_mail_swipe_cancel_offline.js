#!/usr/bin/env node
"use strict";

/*
 * #3821 — a cancelled swipe direction or a second finger could still archive
 * a conversation. The shipped `mail/modules/09c_mail_swipe.js` is loaded in
 * the shared tiny-DOM VM with a recording triage double, and the handler-level
 * traces from the issue are replayed against a synthetic list:
 *
 *   1. direction reversal before release      -> no archive
 *   2. a second pointer joining               -> no archive
 *   3. pointercancel                          -> no archive
 *   4. a completed left swipe past threshold  -> exactly one archive
 *   5. lost pointer capture                   -> no archive, next swipe works
 *
 * The hardened cases keep two or three rows so a gesture can be resolved
 * against a row that was removed, replaced or rewritten in place for another
 * conversation, and snapshot the whole list to prove a cancelled swipe leaves
 * its order, classes and binding untouched. No server, browser, database or
 * cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3821_mail_swipe_cancel_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function makeRow(doc, threadId) {
    var row = doc.createElement("div");
    row.setAttribute("class", "mail-item mail-item-thread");
    if (threadId) row.setAttribute("data-thread-id", threadId);
    row.closest = function (selector) {
        return selector === ".mail-item" ? row : null;
    };
    return row;
}

function boot(ids) {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { archives: [] };

    var list = doc.createElement("div");
    list.id = "mail-list";
    doc.body.appendChild(list);

    var rows = (ids || ["thread-1"]).map(function (threadId) {
        var row = makeRow(doc, threadId);
        list.appendChild(row);
        return row;
    });
    var row = rows[0];

    doc.querySelectorAll = function (selector) {
        if (selector === "#mail-list .mail-item") {
            return rows.filter(function (candidate) {
                return candidate.parentNode === list;
            });
        }
        return [];
    };

    ctx.GBMailTriage = {
        archiveIds: function (ids, scope) {
            state.archives.push({ ids: ids.slice(), scope: scope });
            return Promise.resolve(true);
        },
        scopeOf: function (target) {
            return target && target.getAttribute("data-message-id") &&
                !target.getAttribute("data-thread-id") ? "message" : "thread";
        },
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

    // Replace one row at `index` with a fresh node for another conversation,
    // exactly what an HTMX innerHTML swap leaves behind.
    function swap(index, threadId) {
        var old = rows[index];
        if (old && old.parentNode === list) list.removeChild(old);
        var next = makeRow(doc, threadId);
        list.appendChild(next);
        rows[index] = next;
        return next;
    }

    // Replace the #mail-list element itself, as a parent-container swap does.
    function replaceList(threadId) {
        var previous = list;
        var fresh = doc.createElement("div");
        fresh.id = "mail-list";
        if (previous.parentNode) previous.parentNode.removeChild(previous);
        doc.body.appendChild(fresh);
        list = fresh;
        var freshRow = makeRow(doc, threadId);
        fresh.appendChild(freshRow);
        rows = [freshRow];
        row = freshRow;
        return fresh;
    }

    function snapshot() {
        return {
            order: list.children.map(function (candidate) {
                return candidate.getAttribute("data-thread-id") || "";
            }),
            state: rows.map(function (candidate) {
                return {
                    id: candidate.getAttribute("data-thread-id") || "",
                    className: (" " + candidate.className + " ").replace(/\s+/g, " ").trim(),
                    armed: candidate.classList.contains("mail-swipe-armed"),
                };
            }),
            bound: Object.keys(list.dataset || {}).sort(),
        };
    }

    return {
        doc: doc,
        ctx: ctx,
        state: state,
        get list() { return list; },
        get row() { return row; },
        get rows() { return rows; },
        fire: fire,
        swap: swap,
        replaceList: replaceList,
        snapshot: snapshot,
    };
}

function swipeTo(app, id, x, y, target) {
    app.fire("pointermove", { pointerId: id, clientX: x, clientY: y, target: target });
}

function unchanged(app, before, message) {
    assert(JSON.stringify(app.snapshot()) === before, message);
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

test("#3821 a replacement list node cancels the gesture and binds the new rows", function () {
    var app = boot(["thread-1"]);

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100, target: app.row });
    swipeTo(app, 1, 140, 101, app.row);
    assert(app.row.classList.contains("mail-swipe-armed"), "thread-1 is armed before the swap");

    var oldRow = app.row;
    var oldList = app.list;
    var freshList = app.replaceList("thread-7");

    (app.doc._listeners["htmx:afterSwap"] || []).forEach(function (handler) {
        handler({ detail: { target: app.doc.body } });
    });

    assert(app.doc.getElementById("mail-list") === freshList && app.list === freshList,
        "the document resolves the replacement list");
    assert(oldList !== freshList && oldList.parentNode === null &&
        oldRow.parentNode === oldList,
        "the armed row belongs to the detached list");
    assert(!oldRow.classList.contains("mail-swipe-armed"),
        "the parent swap clears the reveal on the detached row");

    app.fire("pointerdown", { pointerId: 2, clientX: 240, clientY: 100, target: app.rows[0] });
    swipeTo(app, 2, 140, 101, app.rows[0]);
    assert(app.rows[0].classList.contains("mail-swipe-armed"),
        "the replacement list is bound and its first row arms");
    app.fire("pointerup", { pointerId: 2, clientX: 140, clientY: 101, target: app.rows[0] });

    assert(app.state.archives.length === 1 &&
        app.state.archives[0].ids[0] === "thread-7",
        "only the replacement list's own conversation is archived");
});

test("#3821 a removed row never archives the conversation that replaces it", function () {
    var app = boot(["thread-1", "thread-2"]);

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100, target: app.rows[0] });
    swipeTo(app, 1, 140, 101, app.rows[0]);
    assert(app.rows[0].classList.contains("mail-swipe-armed"), "thread-1 is armed");

    // innerHTML swap: thread-1 disappears and thread-3 takes its place.
    var replacement = app.swap(0, "thread-3");
    assert(replacement.parentNode === app.list && app.rows[0] === replacement,
        "the list now holds the replacement row");

    // Without pointer capture the up event lands on the row under the finger.
    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101, target: replacement });

    assert(app.state.archives.length === 0,
        "a removed row cannot archive the conversation that replaced it");
    assert(!replacement.classList.contains("mail-swipe-armed"),
        "the replacement row is not left armed");

    // The abandoned pointer must not poison the next gesture.
    app.fire("pointerdown", { pointerId: 4, clientX: 240, clientY: 100, target: app.rows[1] });
    swipeTo(app, 4, 140, 101, app.rows[1]);
    assert(app.rows[1].classList.contains("mail-swipe-armed"),
        "a fresh swipe on a surviving row still arms");
    app.fire("pointerup", { pointerId: 4, clientX: 140, clientY: 101, target: app.rows[1] });

    assert(app.state.archives.length === 1 &&
        app.state.archives[0].ids[0] === "thread-2",
        "the next deliberate swipe archives only its own conversation");
});

test("#3821 a row rewritten in place for another thread cannot archive it", function () {
    var app = boot(["thread-1"]);

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100, target: app.row });
    swipeTo(app, 1, 140, 101, app.row);
    assert(app.row.classList.contains("mail-swipe-armed"), "thread-1 is armed");

    // A morph keeps the node connected but points it at thread-9.
    app.row.setAttribute("data-thread-id", "thread-9");
    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101, target: app.row });

    assert(app.state.archives.length === 0,
        "the release archives neither the original nor the rewritten conversation");
    assert(!app.row.classList.contains("mail-swipe-armed"),
        "the armed reveal is cleared when the row identity changes");
});

test("#3821 a second finger on another row is ignored", function () {
    var app = boot(["thread-1", "thread-2"]);
    var before = JSON.stringify(app.snapshot());

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100, target: app.rows[0] });
    swipeTo(app, 1, 140, 101, app.rows[0]);
    assert(app.rows[0].classList.contains("mail-swipe-armed"), "thread-1 is armed");

    app.fire("pointerdown", { pointerId: 2, clientX: 220, clientY: 140, target: app.rows[1] });
    assert(!app.rows[0].classList.contains("mail-swipe-armed"),
        "the second finger cancels thread-1's reveal");
    assert(!app.rows[1].classList.contains("mail-swipe-armed"),
        "the second finger never arms the row it landed on");
    assert(app.state.archives.length === 0,
        "touching another row archives nothing");

    app.fire("pointerup", { pointerId: 2, clientX: 220, clientY: 140, target: app.rows[1] });
    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101, target: app.rows[0] });

    assert(app.state.archives.length === 0,
        "lifting both fingers in either order archives nothing");
    unchanged(app, before, "the list order, classes and binding are untouched");

    app.fire("pointerdown", { pointerId: 5, clientX: 240, clientY: 100, target: app.rows[1] });
    swipeTo(app, 5, 140, 101, app.rows[1]);
    app.fire("pointerup", { pointerId: 5, clientX: 140, clientY: 101, target: app.rows[1] });

    assert(app.state.archives.length === 1 &&
        app.state.archives[0].ids[0] === "thread-2",
        "the next single-finger swipe archives the row it started on");
});

test("#3821 a cancelled swipe leaves the list order and state untouched", function () {
    var app = boot(["thread-1", "thread-2", "thread-3"]);
    var before = JSON.stringify(app.snapshot());

    app.fire("pointerdown", { pointerId: 1, clientX: 240, clientY: 100, target: app.rows[1] });
    swipeTo(app, 1, 140, 101, app.rows[1]);
    assert(app.rows[1].classList.contains("mail-swipe-armed"),
        "the swipe is armed on thread-2 before it is cancelled");

    app.fire("pointercancel", { pointerId: 1 });

    assert(app.state.archives.length === 0, "a cancelled swipe archives nothing");
    assert(app.list.children.length === 3, "the cancel neither adds nor removes rows");
    unchanged(app, before, "the cancel restores the exact list order and row state");

    app.fire("pointerup", { pointerId: 1, clientX: 140, clientY: 101, target: app.rows[1] });
    assert(app.state.archives.length === 0,
        "the release after a cancel dispatches nothing");
    unchanged(app, before, "the late up leaves the list untouched as well");
});

h.finish();
