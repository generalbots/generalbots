#!/usr/bin/env node
"use strict";

/*
 * #3550 — a workspace page switch must not save or render into the wrong page.
 * Editor GETs carry a request sequence and the debounced block save keeps the
 * page id and block snapshot captured when the edit happened.
 *
 * Run: node botui/ui/suite/tests/issue_3550_offline.js
 */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var load = h.load;

function tick() {
    return new Promise(function (resolve) { setImmediate(resolve); });
}

function settle() {
    var chain = Promise.resolve();
    for (var i = 0; i < 6; i += 1) chain = chain.then(tick);
    return chain;
}

function workspaceSandbox() {
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var context = sandbox.raw;
    var timers = [];
    var nextTimer = 0;
    context.setTimeout = function (fn) {
        nextTimer += 1;
        timers.push({ id: nextTimer, fn: fn });
        return nextTimer;
    };
    context.clearTimeout = function (id) {
        timers = timers.filter(function (timer) { return timer.id !== id; });
    };
    context.runTimers = function () {
        var run = timers;
        timers = [];
        run.forEach(function (timer) { timer.fn(); });
    };

    var title = doc.createElement("input");
    title.id = "page-title";
    doc._ids["page-title"] = title;
    var status = doc.createElement("div");
    status.id = "page-save-status";
    doc._ids["page-save-status"] = status;
    var blocks = doc.createElement("div");
    blocks.id = "blocks-container";
    doc._ids["blocks-container"] = blocks;

    var gets = [];
    var puts = [];
    context.fetch = function (url, options) {
        var method = (options && options.method) || "GET";
        if (method === "PUT") {
            puts.push({ url: url, body: JSON.parse(options.body) });
            return Promise.resolve({
                ok: true,
                status: 200,
                json: function () { return Promise.resolve({ ok: true }); },
            });
        }
        var entry = { url: url };
        entry.promise = new Promise(function (resolve, reject) {
            entry.resolve = resolve;
            entry.reject = reject;
        });
        gets.push(entry);
        return entry.promise;
    };

    load("workspace/workspace-inline.js", sandbox);
    return {
        context: context,
        doc: doc,
        title: title,
        blocks: blocks,
        gets: gets,
        puts: puts,
        runTimers: context.runTimers,
    };
}

function resolveGet(state, pageId, page) {
    var entry = state.gets.filter(function (candidate) {
        return candidate.url.indexOf("/pages/" + pageId + "/editor") !== -1 && candidate.resolve;
    })[0];
    assert(entry, "a GET for " + pageId + " is in flight");
    entry.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve(page); },
    });
}

function firstBlockText(state) {
    var list = state.blocks.children[0];
    var block = list && list.children[0];
    return block ? block.textContent : "";
}

test("a late editor GET cannot replace the page the user selected last", function () {
    var state = workspaceSandbox();
    state.context.openWorkspacePage("p1");
    state.context.openWorkspacePage("p2");
    resolveGet(state, "p2", { title: "Second", blocks: [{ type: "text", content: "second page" }] });
    return settle().then(function () {
        assert(state.title.value === "Second", "the second page renders first");
        resolveGet(state, "p1", { title: "First", blocks: [{ type: "text", content: "first page" }] });
        return settle();
    }).then(function () {
        assert(state.title.value === "Second", "the late first-page answer is dropped");
        assert(firstBlockText(state) === "second page", "blocks keep the current page content");
    });
});

test("a debounced block save stays on the page where the edit happened", function () {
    var state = workspaceSandbox();
    state.context.openWorkspacePage("p1");
    resolveGet(state, "p1", { title: "First", blocks: [{ type: "text", content: "original text" }] });
    return settle().then(function () {
        var listeners = state.blocks._listeners.input || [];
        listeners.forEach(function (handler) {
            handler({ target: { classList: { contains: function (name) { return name === "block"; } } } });
        });
        state.context.openWorkspacePage("p2");
        resolveGet(state, "p2", { title: "Second", blocks: [{ type: "text", content: "second page" }] });
        return settle();
    }).then(function () {
        state.runTimers();
        return settle();
    }).then(function () {
        assert(state.puts.length === 1, "exactly one debounced save is sent");
        assert(state.puts[0].url.indexOf("/pages/p1/editor") !== -1,
            "the save is bound to the edited page, got " + state.puts[0].url);
        assert(!state.puts.some(function (put) { return put.url.indexOf("/pages/p2/editor") !== -1; }),
            "the newly selected page is never saved with the old edits");
        assert(state.puts[0].body.blocks[0].content === "original text",
            "the saved payload keeps the edit from the original page");
    });
});

h.finish();
