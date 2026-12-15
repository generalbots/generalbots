#!/usr/bin/env node
"use strict";

/*
 * #3793 — the worksheet × used to dispatch the delete while the confirmation
 * was still waiting, because the confirmation Promise itself is truthy.
 *
 * This runs the shipped tab renderer and the shipped modal in a tiny DOM:
 *   1. clicking × opens exactly one confirmation and sends no request;
 *   2. a second × while the question is open still sends no request;
 *   3. Cancel, Escape and a backdrop dismissal send nothing; Escape and the
 *      backdrop reopen the gate, so a later × can still ask and send once;
 *   4. confirming twice rapidly sends exactly one delete for the captured
 *      worksheet, and the tab disappears only after the response succeeds;
 *   5. a failed response keeps the tab, does not reload the workbook, and
 *      says why: 500 retries, 409 asks for a reload, offline removed nothing;
 *   6. the question names the worksheet, says cells/notes/formatting are
 *      removed permanently and the other worksheets stay, labels the
 *      destructive action and keeps Cancel as the focused default.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3793_sheet_delete_confirm_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var TABS = "sheet/js/modules-sheet-advanced/06_tabs.js";
var MODAL = "js/gb-modal.js";

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function deferred() {
    var resolve;
    var promise = new Promise(function (done) { resolve = done; });
    return { promise: promise, resolve: resolve };
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    load(MODAL, sandbox);

    var state = { worksheets: [{ name: "Alpha" }, { name: "Beta" }] };
    var sheet = { id: "wb-3793", name: "QA", worksheets: state.worksheets };
    ctx.__LOADED_SHEET = sheet;
    ctx.__SHEET_INITIAL_ID = sheet.id;
    ctx.sessionStorage = {
        getItem: function () { return null; },
        setItem: function () {},
    };

    var tabBar = doc.createElement("div");
    // The shared mini-DOM keeps children on innerHTML; the real element clears
    // them. Match the browser so each render replaces the tabs.
    Object.defineProperty(tabBar, "innerHTML", {
        configurable: true,
        get: function () { return ""; },
        set: function () { this.children = []; this._map = {}; },
    });
    var deletes = [];
    var loads = 0;
    var pending = [];
    var api = {
        deleteWorksheet: function (index, instance) {
            deletes.push({ index: index, instance: instance, sheetId: instance && instance.id });
            var wait = deferred();
            pending.push({ index: index, resolve: wait.resolve });
            return wait.promise;
        },
        load: function (id) {
            loads += 1;
            return Promise.resolve({ id: id, name: "QA", worksheets: state.worksheets.slice() });
        },
    };
    ctx.SheetCore = {
        getGrid: function () { return null; },
        api: function () { return api; },
        currentSheetId: function () { return sheet.id; },
        wsIndex: function () { return 0; },
        getTabBar: function () { return tabBar; },
    };

    load(TABS, sandbox);
    ctx.SheetTabs.render();

    function deleteButton(index) {
        var tabs = tabBar.children.filter(function (child) {
            return /(^| )ss-tab( |$)/.test(String(child.className));
        });
        assert(tabs[index], "worksheet tab " + index + " was not rendered");
        var found = tabs[index].children.filter(function (child) {
            return /(^| )ss-tab-del( |$)/.test(String(child.className));
        })[0];
        assert(found, "worksheet tab " + index + " has no × control");
        return found;
    }

    function tabCount() {
        return tabBar.children.filter(function (child) {
            return /(^| )ss-tab( |$)/.test(String(child.className));
        }).length;
    }

    function dialog() {
        var backdrops = doc.body.children.filter(function (child) {
            return child.getAttribute("data-gb-modal") === "confirm";
        });
        assert(backdrops.length === 1, "expected exactly one confirmation, got " + backdrops.length);
        return backdrops[0];
    }

    function confirmations() {
        return doc.body.children.filter(function (child) {
            return child.getAttribute("data-gb-modal") === "confirm";
        }).length;
    }

    // The shipped modal reports a non-confirmation message as an alertdialog.
    function notices() {
        return doc.body.children.filter(function (child) {
            return child.getAttribute("data-gb-modal") === "alert";
        });
    }

    function notice() {
        var open = notices();
        assert(open.length === 1, "expected one message, got " + open.length);
        return open[0].innerHTML;
    }

    function dismissNotice() {
        notice();
        notices()[0].querySelector("[data-gb-modal-accept]").click();
    }

    function reply(result) {
        var job = pending.shift();
        assert(job, "no delete request is pending");
        if (result && result.ok === true) state.worksheets.splice(job.index, 1);
        job.resolve(result);
    }

    // GBModal listens for Escape on the document (capture phase); the harness
    // records those handlers, so one key event reaches the shipped dialog.
    function pressEscape() {
        var event = {
            key: "Escape",
            target: doc.activeElement,
            preventDefault: function () { this.defaultPrevented = true; },
            stopPropagation: function () { this.propagationStopped = true; },
        };
        (doc._listeners.keydown || []).slice().forEach(function (handler) { handler(event); });
        assert(event.defaultPrevented, "Escape did not reach the confirmation");
        return event;
    }

    // A tap on the backdrop (not on the dialog card) dismisses the question.
    function dismissBackdrop() {
        var backdrop = dialog();
        (backdrop._listeners.mousedown || []).slice().forEach(function (handler) {
            handler({ target: backdrop });
        });
    }

    return {
        ctx: ctx,
        doc: doc,
        sheet: sheet,
        tabBar: tabBar,
        deletes: deletes,
        pending: pending,
        deleteButton: deleteButton,
        tabCount: tabCount,
        dialog: dialog,
        confirmations: confirmations,
        notice: notice,
        notices: notices,
        dismissNotice: dismissNotice,
        reply: reply,
        pressEscape: pressEscape,
        dismissBackdrop: dismissBackdrop,
        loads: function () { return loads; },
    };
}

// #3793 — confirm once, then answer with the given API outcome.
function confirmAndReply(env, result) {
    env.deleteButton(0).click();
    return settle().then(function () {
        env.dialog().querySelector("[data-gb-modal-accept]").click();
        return settle();
    }).then(function () { env.reply(result); return settle(); });
}

test("× opens one confirmation and sends nothing; a second × cannot race it", function () {
    var env = boot();
    env.deleteButton(0).click();
    return settle().then(function () {
        assert(env.deletes.length === 0, "the confirmation itself dispatched a delete");
        assert(env.confirmations() === 1, "the first × opened no confirmation");
        assert(env.tabCount() === 2, "the tab disappeared before an answer");
        env.deleteButton(0).click();
        env.ctx.SheetTabs.deleteWorksheet(0);
        return settle();
    }).then(function () {
        assert(env.deletes.length === 0, "a second activation dispatched a delete");
        assert(env.confirmations() === 1, "a second activation opened another confirmation");
        assert(env.tabCount() === 2, "a second activation changed the tabs");
    });
});

test("the question explains what is removed and keeps the other worksheets", function () {
    var env = boot();
    env.deleteButton(0).click();
    return settle().then(function () {
        var html = env.dialog().innerHTML;
        assert(html.indexOf("Alpha") >= 0, "the question does not name the worksheet");
        assert(html.indexOf("cells, notes and formatting") >= 0, "the question does not say what is removed");
        assert(html.indexOf("cannot be undone") >= 0, "the question does not warn the delete is permanent");
        assert(html.indexOf("other worksheets") >= 0, "the question does not say the other worksheets stay");
        assert(html.indexOf(">Delete worksheet<") >= 0, "the confirm action is not named");
        assert(html.indexOf("primary danger") >= 0, "the confirm action is not marked destructive");
        assert(html.indexOf(">Cancel<") >= 0, "Cancel lost its plain safe label");
        assert(env.doc.activeElement === env.dialog().querySelector("[data-gb-modal-cancel]"), "Cancel is not focused");
        assert(env.deletes.length === 0, "opening the question dispatched a delete");
    });
});

test("Cancel sends nothing and keeps the worksheet", function () {
    var env = boot();
    env.deleteButton(0).click();
    return settle().then(function () {
        env.dialog().querySelector("[data-gb-modal-cancel]").click();
        return settle();
    }).then(function () {
        assert(env.deletes.length === 0, "Cancel dispatched a delete");
        assert(env.pending.length === 0, "Cancel left a request pending");
        assert(env.tabCount() === 2, "Cancel removed the tab");
        assert(env.ctx.__LOADED_SHEET.worksheets.length === 2, "Cancel changed the workbook");
        assert(env.loads() === 0, "Cancel reloaded the workbook");
    });
});

test("Escape sends nothing and reopens the gate for a later attempt", function () {
    var env = boot();
    env.deleteButton(0).click();
    return settle().then(function () {
        assert(env.deletes.length === 0, "opening the question dispatched a delete");
        env.pressEscape();
        return settle();
    }).then(function () {
        assert(env.deletes.length === 0, "Escape dispatched a delete");
        assert(env.pending.length === 0, "Escape left a delete request pending");
        assert(env.confirmations() === 0, "Escape left the question open");
        assert(env.tabCount() === 2, "Escape removed the tab");
        assert(env.loads() === 0, "Escape reloaded the workbook");
        env.deleteButton(0).click();
        return settle();
    }).then(function () {
        assert(env.confirmations() === 1, "the delete gate stayed closed after Escape");
        env.dialog().querySelector("[data-gb-modal-accept]").click();
        return settle();
    }).then(function () {
        assert(env.deletes.length === 1, "the reopened question sent " + env.deletes.length + " requests");
        assert(env.deletes[0].index === 0, "the reopened question targeted the wrong worksheet");
        env.reply({ ok: true, status: 200, text: "<div class=\"ss-tabs\"></div>" });
        return settle();
    }).then(function () {
        assert(env.tabCount() === 1, "the confirmed delete did not remove the tab");
    });
});

test("a backdrop dismissal sends nothing", function () {
    var env = boot();
    env.deleteButton(0).click();
    return settle().then(function () {
        env.dismissBackdrop();
        return settle();
    }).then(function () {
        assert(env.deletes.length === 0, "a backdrop dismissal dispatched a delete");
        assert(env.pending.length === 0, "a backdrop dismissal left a request pending");
        assert(env.confirmations() === 0, "a backdrop dismissal left the question open");
        assert(env.tabCount() === 2, "a backdrop dismissal changed the tabs");
        env.deleteButton(0).click();
        return settle();
    }).then(function () {
        assert(env.confirmations() === 1, "the delete gate stayed closed after a backdrop dismissal");
        env.dialog().querySelector("[data-gb-modal-cancel]").click();
        return settle();
    }).then(function () {
        assert(env.deletes.length === 0, "cancelling the reopened question dispatched a delete");
    });
});

test("a workbook switch while the question waits sends nothing", function () {
    var env = boot();
    env.deleteButton(0).click();
    return settle().then(function () {
        env.ctx.__LOADED_SHEET = { id: "other-workbook", worksheets: [{ name: "Other A" }, { name: "Other B" }] };
        return settle();
    }).then(function () {
        env.dialog().querySelector("[data-gb-modal-accept]").click();
        return settle();
    }).then(function () {
        assert(env.deletes.length === 0, "a stale confirmation reached the API");
        assert(env.pending.length === 0, "a stale confirmation left a request pending");
        assert(env.ctx.__LOADED_SHEET.id === "other-workbook", "the workbook switch was undone");
        assert(env.tabCount() === 2, "the stale confirmation changed the visible tabs");
    });
});

test("a rapid double confirm sends exactly one delete to the captured worksheet", function () {
    var env = boot();
    env.deleteButton(0).click();
    return settle().then(function () {
        var accept = env.dialog().querySelector("[data-gb-modal-accept]");
        accept.click();
        accept.click();
        env.ctx.SheetTabs.deleteWorksheet(0);
        return settle();
    }).then(function () {
        assert(env.deletes.length === 1, "expected one delete, got " + env.deletes.length);
        assert(env.deletes[0].index === 0, "delete targeted the wrong index");
        assert(env.deletes[0].instance === env.sheet, "delete did not capture the originating workbook");
        assert(env.pending.length === 1, "the delete was not the one pending request");
        assert(env.tabCount() === 2, "the tab disappeared before the response succeeded");
        assert(env.loads() === 0, "the workbook reloaded before the response succeeded");
        env.reply({ ok: true, status: 200, text: "<div class=\"ss-tabs\"></div>" });
        return settle();
    }).then(function () {
        assert(env.tabCount() === 1, "the deleted tab was not removed after success");
        assert(env.loads() === 1, "the workbook was not reloaded after success");
        assert(env.deletes.length === 1, "a late activation sent a second delete");
    });
});

test("a failed response keeps the tab and its anchors", function () {
    var env = boot();
    return confirmAndReply(env, { ok: false, status: 500, error: "worksheet delete failed" }).then(function () {
        assert(env.tabCount() === 2, "a failed delete removed the tab");
        assert(env.ctx.__LOADED_SHEET.worksheets.length === 2, "a failed delete changed the workbook");
        assert(env.loads() === 0, "a failed delete reloaded the workbook");
        assert(env.deletes.length === 1, "a failed delete retried silently");
        assert(env.notice().indexOf("could not be deleted") >= 0, "a failed delete does not explain the failure");
        env.dismissNotice();
        return settle();
    }).then(function () {
        assert(env.notices().length === 0, "the failure message did not close");
        env.deleteButton(0).click();
        return settle();
    }).then(function () {
        assert(env.confirmations() === 1, "the delete gate stayed closed after failure");
    });
});

test("a stale worksheet (409) keeps the tab and asks for a reload", function () {
    var env = boot();
    return confirmAndReply(env, { ok: false, status: 409, error: "worksheet changed" }).then(function () {
        assert(env.tabCount() === 2, "a 409 removed the tab");
        assert(env.ctx.__LOADED_SHEET.worksheets.length === 2, "a 409 changed the workbook");
        assert(env.loads() === 0, "a 409 reloaded the workbook");
        assert(env.deletes.length === 1, "a 409 retried silently");
        assert(env.confirmations() === 0, "a 409 reopened the question");
        var message = env.notice();
        assert(message.indexOf("changed in another tab") >= 0, "a 409 does not explain the conflict");
        assert(message.indexOf("Reload") >= 0, "a 409 does not ask for a reload");
        env.dismissNotice();
        return settle();
    }).then(function () {
        assert(env.notices().length === 0, "the 409 message did not close");
        env.deleteButton(0).click();
        return settle();
    }).then(function () {
        assert(env.confirmations() === 1, "the delete gate stayed closed after a 409");
        env.dialog().querySelector("[data-gb-modal-cancel]").click();
        return settle();
    });
});

test("an offline delete keeps the tab and says nothing was removed", function () {
    var env = boot();
    return confirmAndReply(env, { ok: false, offline: true, status: 0 }).then(function () {
        assert(env.deletes.length === 1, "confirm sent no delete");
        assert(env.tabCount() === 2, "an offline delete removed the tab");
        assert(env.ctx.__LOADED_SHEET.worksheets.length === 2, "an offline delete changed the workbook");
        assert(env.loads() === 0, "an offline delete reloaded the workbook");
        var message = env.notice();
        assert(message.indexOf("offline") >= 0, "an offline delete does not name the lost connection");
        assert(message.indexOf("not deleted") >= 0, "an offline delete does not say nothing was removed");
        env.dismissNotice();
        return settle();
    }).then(function () {
        assert(env.notices().length === 0, "the offline message did not close");
    });
});

test("the delete adapter distinguishes an HTTP failure from a success", function () {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var response = {
        ok: false,
        status: 503,
        text: function () { return Promise.resolve('{"error":"storage unavailable"}'); },
    };
    ctx.SheetDefaults = {
        parseCellRef: function () { return null; },
        getActiveSheetInstance: function () { return null; },
        getSheetInstance: function () { return null; },
        currentSheetId: function () { return "wb-3793"; },
        WORKSHEET_INDEX: 0,
    };
    ctx.sessionStorage = {
        getItem: function () { return null; },
        setItem: function () {},
    };
    ctx.fetch = function () { return Promise.resolve(response); };
    load("sheet/js/constants/05_sheet_api.js", sandbox);
    var api = ctx.SheetDefaults.SheetAPI;
    return api.deleteWorksheet(0, { sheetId: "wb-3793" }).then(function (result) {
        assert(result && result.ok === false, "an HTTP error resolved as success");
        assert(result.status === 503, "the HTTP status was lost");
        assert(result.error === "storage unavailable", "the server reason was lost");
        response = {
            ok: true,
            status: 200,
            text: function () { return Promise.resolve('<div class="ss-tabs"></div>'); },
        };
        return api.deleteWorksheet(0, { sheetId: "wb-3793" });
    }).then(function (result) {
        assert(result && result.ok === true, "a successful delete was not reported as success");
        assert(result.text.indexOf("ss-tabs") >= 0, "the success payload was lost");
    });
});

h.finish();
