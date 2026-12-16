#!/usr/bin/env node
"use strict";

/*
 * #3829 (layering) — the draft-restore confirmation must live in the compose
 * dialog's top layer. `#compose-modal` uses native showModal(), so a .gb-modal
 * appended to <body> is painted below it: elementFromPoint at its buttons
 * returned the composer, a real tap did nothing and Escape closed the compose
 * window. This offline geometry test loads the shipped js/gb-modal.js in the
 * shared mini DOM and proves:
 *   1. the confirmation is mounted inside the open compose dialog;
 *   2. its accept/keep buttons win elementFromPoint over the composer;
 *   3. focus starts inside the confirmation and is trapped there;
 *   4. Escape cancels only the confirmation and leaves the composer open.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3829_mail_draft_restore_layer_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var h = require("./shared_ui_harness");
var mini = require("../../../tests/lib/mini_dom.js");

var assert = h.assert;
var test = h.test;

function bootTopLayer() {
    var doc = mini.createDocument();
    doc.body.innerHTML = [
        '<dialog id="compose-modal" class="modal" open>',
        '  <form id="compose-form">',
        '    <input id="compose-subject" value="Re: Invoice 4471">',
        '    <input id="compose-in-reply-to" value="<message-4471@example>">',
        '    <div id="compose-body">Beta reply in progress</div>',
        '  </form>',
        '</dialog>',
    ].join("");
    var compose = doc.getElementById("compose-modal");
    var state = { shows: 0, closes: 0 };
    compose.showModal = function () {
        state.shows += 1;
        compose.setAttribute("open", "");
    };
    compose.close = function () {
        state.closes += 1;
        compose.removeAttribute("open");
    };
    doc._listeners = {};
    doc.addEventListener = function (type, handler) {
        (this._listeners[type] || (this._listeners[type] = [])).push(handler);
    };
    doc.removeEventListener = function (type, handler) {
        var list = this._listeners[type] || [];
        var index = list.indexOf(handler);
        if (index >= 0) list.splice(index, 1);
    };
    doc.dispatchEvent = function (event) {
        (this._listeners[event.type] || []).slice().forEach(function (handler) {
            handler.call(doc, event);
        });
        return !event.defaultPrevented;
    };
    var sandbox = {
        document: doc,
        console: console,
        Promise: Promise,
        Date: Date,
        Math: Math,
        JSON: JSON,
        String: String,
        Object: Object,
        Array: Array,
        RegExp: RegExp,
        setTimeout: setTimeout,
        clearTimeout: clearTimeout,
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    sandbox.gbT = function (key, fallback) { return fallback == null ? key : fallback; };
    // Mirrors js/gb-keyboard.js: a lower dialog never steals keys from the
    // modal above it. A confirmation under <body> is outside the top dialog,
    // so its Escape handler is refused there.
    sandbox.GBKeyboard = {
        commandAllowed: function (event, options) {
            var top = doc.querySelector("dialog[open]");
            if (top && options && options.dialog === true) {
                if (event.target && !top.contains(event.target)) return false;
            }
            return true;
        },
    };
    vm.createContext(sandbox);
    var source = fs.readFileSync(path.join(__dirname, "../js/gb-modal.js"), "utf8");
    vm.runInContext(source, sandbox, { filename: "gb-modal.js" });
    return { doc: doc, sandbox: sandbox, compose: compose, state: state };
}

function inside(bounds, x, y) {
    return !!bounds && x >= bounds.left && x <= bounds.right && y >= bounds.top && y <= bounds.bottom;
}

test("the confirmation is hit-testable in the compose top layer and Escape cancels only it", function () {
    var app = bootTopLayer();
    var doc = app.doc;
    var compose = app.compose;
    var promise = app.sandbox.GBModal.confirm("Restore \u201cOriginal\u201d?", {
        title: "Replace the reply you are writing?",
        confirmLabel: "Replace with draft",
        cancelLabel: "Keep writing reply",
        destructive: true,
    });
    var backdrop = doc.querySelector(".gb-modal-backdrop");
    assert(backdrop, "the confirmation was rendered");
    assert(backdrop.parentNode === compose,
        "the confirmation is a child of the open compose dialog (top layer)");
    assert(doc.body.children.indexOf(backdrop) < 0,
        "the confirmation is not left under <body>, below the top layer");

    var root = backdrop.querySelector(".gb-modal");
    var accept = backdrop.querySelector("[data-gb-modal-accept]");
    var cancel = backdrop.querySelector("[data-gb-modal-cancel]");
    var body = doc.getElementById("compose-body");

    // Geometry: the compose dialog covers (100,60) 700x600; the confirmation
    // sits above it and its buttons are where a real tap lands.
    compose._rect = { left: 100, top: 60, right: 800, bottom: 660, width: 700, height: 600 };
    backdrop._rect = { left: 0, top: 0, right: 1363, bottom: 936, width: 1363, height: 936 };
    root._rect = { left: 461, top: 300, right: 901, bottom: 540, width: 440, height: 240 };
    accept._rect = { left: 760, top: 470, right: 880, bottom: 502, width: 120, height: 32 };
    cancel._rect = { left: 620, top: 470, right: 740, bottom: 502, width: 120, height: 32 };
    body._rect = { left: 120, top: 240, right: 780, bottom: 620, width: 660, height: 380 };
    doc.elementFromPoint = function (x, y) {
        // Only the top-layer dialog subtree can win a hit; body-level content
        // (the composer) is below it.
        if (backdrop.parentNode === compose) {
            if (inside(accept._rect, x, y)) return accept;
            if (inside(cancel._rect, x, y)) return cancel;
            if (inside(root._rect, x, y)) return root;
            if (inside(backdrop._rect, x, y)) return backdrop;
        }
        if (inside(body._rect, x, y)) return body;
        return compose;
    };

    var acceptHit = doc.elementFromPoint(accept._rect.left + 60, accept._rect.top + 16);
    assert(acceptHit === accept,
        "the accept button is the top hit target, not the composer: " + (acceptHit && acceptHit.id));
    var cancelHit = doc.elementFromPoint(cancel._rect.left + 60, cancel._rect.top + 16);
    assert(cancelHit === cancel,
        "the keep-writing button is the top hit target, not the composer: " + (cancelHit && cancelHit.id));
    assert(doc.activeElement === cancel, "focus starts on the safe action inside the confirmation");
    assert(root.contains(doc.activeElement), "focus is trapped inside the confirmation");

    var event = {
        type: "keydown",
        key: "Escape",
        target: cancel,
        preventDefault: function () { this.defaultPrevented = true; },
        stopPropagation: function () {},
    };
    doc.dispatchEvent(event);
    assert(event.defaultPrevented, "Escape is consumed by the confirmation");
    assert(compose.getAttribute("open") !== null && app.state.closes === 0,
        "Escape leaves the composer open");
    assert(!doc.querySelector(".gb-modal-backdrop"), "Escape removes only the confirmation");
    return promise.then(function (result) {
        assert(result === false, "Escape resolves the confirmation as cancel");
    });
});

h.finish();
