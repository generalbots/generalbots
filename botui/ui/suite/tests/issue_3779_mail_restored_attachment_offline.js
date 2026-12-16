#!/usr/bin/env node
"use strict";

/*
 * #3779 — a restored attachment chip (qa.txt) was shown, but neither the
 * outgoing payload nor the next draft save contained it.
 *
 * Root cause: 02a restored the File asynchronously after `fetch(dataUrl)` and
 * pushed it into a detached array when `window.__mailPendingAttachments` had
 * not been initialised yet. The chip appeared after the await; Send and the
 * debounced snapshot read the (still empty) global list. A draft that kept
 * only the file name produced no chip at all.
 *
 * This runs the shipped compose/draft/restore modules in the tiny-DOM VM and
 * asserts:
 *   1. restore with bytes -> the pending list holds a real File immediately,
 *      the Send payload carries it, and a draft save persists its data URL;
 *   2. restore without bytes -> the chip is explicitly marked unavailable,
 *      a durable placeholder stays in the pending list, Send blocks without
 *      calling /api/email/send and the named error mentions the file, and a
 *      save still records the file name (metadata) for the next restore.
 *
 * Run: node botui/ui/suite/tests/issue_3779_mail_restored_attachment_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var QA_DATA_URL = "data:text/plain;base64,cWE=";

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 60); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { sends: [], saves: [], notices: [], closes: 0 };

    function element(id, tag) {
        var node = doc.createElement(tag || "div");
        node.id = id;
        doc.body.appendChild(node);
        return node;
    }

    var form = element("compose-form", "form");
    element("compose-to", "input").value = "";
    var account = element("compose-account", "select");
    account.value = "account-1";
    element("compose-subject", "input").value = "Issue 3779 draft";
    element("compose-in-reply-to", "input").value = "";
    var body = element("compose-body");
    body.innerHTML = "<p>draft body</p>";
    element("compose-body-hidden", "input").value = "";
    var attachments = element("compose-attachments");
    var draftState = element("compose-draft-state");
    var status = element("compose-status");
    var modal = element("compose-modal");
    modal.close = function () { state.closes += 1; };

    /* File/Blob/FileReader stand-ins: enough to decode a data URL exactly like
     * the browser, and to reject a non-Blob synchronously like the browser. */
    function FakeBlob(parts, options) {
        var source = (parts || [])[0];
        if (source instanceof FakeBlob) {
            this._bytes = source._bytes;
        } else if (source && source.buffer) {
            this._bytes = new Uint8Array(source);
        } else {
            this._bytes = new Uint8Array(0);
        }
        this.size = this._bytes.length;
        this.type = (options && options.type) || "";
    }
    function FakeFile(parts, name, options) {
        FakeBlob.call(this, parts, options);
        this.name = String(name == null ? "" : name);
        this.lastModified = 0;
    }
    FakeFile.prototype = Object.create(FakeBlob.prototype);
    FakeFile.prototype.constructor = FakeFile;
    function FakeReader() {
        this.result = null;
        this.onload = null;
        this.onerror = null;
    }
    FakeReader.prototype.readAsDataURL = function (blob) {
        if (!(blob instanceof FakeBlob)) {
            throw new TypeError("FileReader.readAsDataURL: argument is not a Blob");
        }
        this.result = "data:" + (blob.type || "application/octet-stream") +
            ";base64," + Buffer.from(blob._bytes).toString("base64");
        var reader = this;
        return Promise.resolve().then(function () {
            if (typeof reader.onload === "function") reader.onload();
        });
    };
    ctx.Blob = FakeBlob;
    ctx.File = FakeFile;
    ctx.FileReader = FakeReader;
    ctx.atob = function (value) {
        return Buffer.from(String(value), "base64").toString("binary");
    };

    var store = {};
    ctx.location = { origin: "https://mail.example" };
    ctx.localStorage = {
        setItem: function (key, value) { store[key] = String(value); },
        getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
        removeItem: function (key) { delete store[key]; },
    };

    ctx.GBRecipientChips = {
        hasInvalid: function () { return []; },
        valueFor: function (name) { return name === "to" ? "ana@example.com" : ""; },
        setValues: function () {},
        reset: function () {},
        syncInput: function () {},
    };
    ctx.GBMailSanitize = { html: function (value) { return String(value || ""); } };
    ctx.GBMailDraftsServer = {
        save: function (data) {
            state.saves.push(data);
            form.setAttribute("data-draft-id", "draft-3779");
            return Promise.resolve({ row: { id: "draft-3779" }, copied: false });
        },
        remove: function () { return Promise.resolve(true); },
        headers: function () { return { "Content-Type": "application/json" }; },
    };
    ctx.mailSessionReady = function () { return Promise.resolve(); };
    ctx.mailHasSession = function () { return false; };
    ctx.mailFetch = function (url, init) {
        state.sends.push({
            url: String(url),
            body: init && init.body ? JSON.parse(init.body) : null,
        });
        return Promise.resolve({
            ok: true,
            status: 200,
            text: function () { return Promise.resolve(""); },
        });
    };
    ctx.mailAuthHeaders = function () { return {}; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };
    ctx.refreshMailList = function () {};

    load("mail/modules/01_compose.js", sandbox);
    load("mail/modules/02a_drafts_attachments.js", sandbox);
    load("mail/modules/02e_drafts_recipients.js", sandbox);
    load("mail/modules/02b_drafts.js", sandbox);

    var handlers = doc._listeners.submit || [];
    assert(handlers.length === 1, "the composer binds exactly one submit handler");

    function restore(items) {
        ctx.GBMailDraftAttachments.restore(items);
        return settle(2);
    }

    function submit() {
        handlers[0]({
            target: form,
            preventDefault: function () {},
            stopPropagation: function () {},
        });
        return settle();
    }

    function pending() {
        return Array.isArray(ctx.__mailPendingAttachments) ? ctx.__mailPendingAttachments : [];
    }

    function unavailableChips(name) {
        return (attachments.children || []).filter(function (chip) {
            return chip && chip.dataset && chip.dataset.mailAttachmentUnavailable === name;
        });
    }

    function chipText(chip) {
        return (chip.children || []).map(function (child) {
            return String(child.textContent || "");
        }).join(" ");
    }

    function storedSnapshot() {
        var key = "gb-mail-draft:https://mail.example:account-1";
        return store[key] ? JSON.parse(store[key]) : null;
    }

    return {
        ctx: ctx,
        state: state,
        doc: doc,
        form: form,
        status: status,
        draftState: draftState,
        attachments: attachments,
        restore: restore,
        submit: submit,
        pending: pending,
        unavailableChips: unavailableChips,
        chipText: chipText,
        storedSnapshot: storedSnapshot,
    };
}

test("restore with bytes: pending list, Send payload and next save keep qa.txt", function () {
    var app = boot();
    return app.restore([
        { name: "qa.txt", type: "text/plain", size: 2, dataUrl: QA_DATA_URL },
    ]).then(function () {
        var pending = app.pending();
        assert(pending.length === 1,
            "the restored File lands in the shared pending list immediately (#3779)");
        assert(pending[0].name === "qa.txt", "the pending entry is qa.txt");
        assert(pending[0].__unavailable !== true, "the entry is a real, sendable File");
        assert(typeof pending[0].name === "string" && pending[0].size === 2,
            "the restored File carries its name and byte length");

        return app.ctx.GBMailDrafts.save(true);
    }).then(function (saved) {
        assert(saved === true, "the draft save reached the server");
        assert(app.state.saves.length === 1, "one draft save was made");
        var attachments = app.state.saves[0].attachments || [];
        assert(attachments.length === 1, "the save still holds the restored attachment");
        assert(attachments[0].name === "qa.txt" && attachments[0].dataUrl === QA_DATA_URL,
            "the next save keeps the restored bytes, not just the name");
        var snapshot = app.storedSnapshot();
        assert(snapshot && snapshot.attachments && snapshot.attachments.length === 1 &&
            snapshot.attachments[0].dataUrl === QA_DATA_URL,
            "the durable device draft keeps the restored bytes");
        return app.submit();
    }).then(function () {
        assert(app.state.sends.length === 1, "the message is sent once");
        var payload = app.state.sends[0].body;
        assert(Array.isArray(payload.attachments) && payload.attachments.length === 1,
            "the visible chip is present in the outgoing payload");
        assert(payload.attachments[0].filename === "qa.txt",
            "the payload names the restored file");
        assert(payload.attachments[0].content_base64 === "cWE=",
            "the payload carries the restored bytes");
        assert(app.pending().length === 0, "a successful send clears the pending list");
    });
});

test("restore without bytes: chip is marked unavailable and Send blocks by name", function () {
    var app = boot();
    return app.restore([
        { name: "qa.txt", type: "text/plain", size: 2, dataUrl: "" },
    ]).then(function () {
        var chips = app.unavailableChips("qa.txt");
        assert(chips.length === 1, "exactly one unavailable chip is rendered");
        var text = app.chipText(chips[0]);
        assert(text.indexOf("qa.txt") >= 0, "the chip names the file: " + text);
        assert(text.indexOf("Reattach") >= 0,
            "the chip says the file must be reattached: " + text);

        var pending = app.pending();
        assert(pending.length === 1,
            "a durable placeholder keeps the file in the pending list");
        assert(pending[0].__unavailable === true,
            "the placeholder is explicitly marked unavailable, never silently sendable");

        return app.ctx.GBMailDrafts.save(true);
    }).then(function (saved) {
        assert(saved === true, "the draft still saves so the text is not lost");
        var attachments = app.state.saves[0].attachments || [];
        assert(attachments.length === 1 && attachments[0].name === "qa.txt",
            "the next save keeps the file name for the next restore");
        assert(attachments[0].dataUrl === "",
            "the save does not invent bytes for an unavailable attachment");
        var snapshot = app.storedSnapshot();
        assert(snapshot && snapshot.attachments && snapshot.attachments.length === 1 &&
            snapshot.attachments[0].name === "qa.txt" && snapshot.attachments[0].dataUrl === "",
            "the device draft still remembers the file name for the next restore");
        return app.submit();
    }).then(function () {
        assert(app.state.sends.length === 0,
            "Send makes no request when the visible chip is not in the payload");
        assert(app.state.closes === 0, "the composer stays open so the file can be reattached");
        var statusText = String(app.status.textContent || "");
        assert(statusText.indexOf("qa.txt") >= 0,
            "the send error names the attachment: " + statusText);
        assert(statusText.indexOf("not sent") >= 0,
            "the send error says the message was not sent: " + statusText);
        assert(app.pending().length === 1,
            "the unavailable attachment stays visible in the composer");
    });
});

test("a duplicate restore does not stack chips or pending entries", function () {
    var app = boot();
    var item = { name: "qa.txt", type: "text/plain", size: 2, dataUrl: QA_DATA_URL };
    return app.restore([item]).then(function () {
        return app.restore([item]);
    }).then(function () {
        assert(app.pending().length === 1, "the same attachment is not queued twice");
    });
});

test("restored bytes replace a name-only placeholder", function () {
    var app = boot();
    return app.restore([
        { name: "qa.txt", type: "text/plain", size: 2, dataUrl: "" },
    ]).then(function () {
        assert(app.unavailableChips("qa.txt").length === 1,
            "the name-only restore starts as unavailable");
        assert(app.pending()[0].__unavailable === true, "the placeholder is pending");
        return app.restore([
            { name: "qa.txt", type: "text/plain", size: 2, dataUrl: QA_DATA_URL },
        ]);
    }).then(function () {
        var pending = app.pending();
        assert(pending.length === 1, "the upgraded attachment replaces the placeholder");
        assert(pending[0].__unavailable !== true, "the pending entry is now a real File");
        assert(app.unavailableChips("qa.txt").length === 0,
            "the unavailable chip is removed once the real bytes are restored");
    });
});

h.finish();
