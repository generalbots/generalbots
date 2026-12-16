#!/usr/bin/env node
"use strict";

/*
 * #3826 — a file selected for message A was still sent with a reply to a
 * different conversation B after A had been minimized.
 *
 * The picker wrote into a window-wide list. `openCompose()` reset the visible
 * fields, but the minimized draft and the list it belonged to could survive
 * long enough for B's Send to serialize A's bytes. This runs the shipped
 * composer, picker, attachment and draft modules in the tiny-DOM VM and
 * asserts:
 *   1. A -> Minimize -> Reply B, Reply all B and Forward B start with no
 *      inherited chips or pending files, and Send carries no attachments;
 *   2. adding B.pdf after the reply sends only B.pdf;
 *   3. restoring A on its own rehydrates original.txt exactly once with the
 *      same bytes;
 *   4. restoring A into B drops its file with an explicit status message;
 *   5. a late read stamped by A's session cannot enter B's payload.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3826_mail_attachment_conversation_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ORIGINAL_BYTES = "SYNTHETIC-ORIGINAL";
var REPLY_BYTES = "SYNTHETIC-REPLY";

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 80); i += 1) promise = promise.then(function () {});
    return promise;
}

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var ctx = sandbox.context;
    var state = { sends: [], saves: [], closes: 0, notices: [] };
    var store = {};
    var pickerQueue = [];

    function element(id, tag) {
        var node = doc.createElement(tag || "div");
        node.id = id;
        doc.body.appendChild(node);
        doc._ids[id] = node;
        return node;
    }

    var form = element("compose-form", "form");
    var to = element("compose-to", "input");
    var cc = element("compose-cc", "input");
    var bcc = element("compose-bcc", "input");
    var subject = element("compose-subject", "input");
    var thread = element("compose-in-reply-to", "input");
    var body = element("compose-body");
    element("compose-body-hidden", "input");
    var account = element("compose-account", "select");
    account.value = "account-1";
    element("compose-status");
    element("compose-recipient-status");
    var draftState = element("compose-draft-state");
    var attachments = element("compose-attachments");
    attachments.replaceChildren = function () {
        this.children.length = 0;
        this.firstChild = null;
    };
    var modal = element("compose-modal");
    modal.open = false;
    modal.showModal = function () { modal.open = true; };
    modal.close = function () {
        state.closes += 1;
        modal.open = false;
        (modal._listeners.close || []).slice().forEach(function (handler) {
            handler({ target: modal });
        });
    };

    var sendButton = doc.createElement("button");
    sendButton.setAttribute("type", "submit");
    sendButton.textContent = "Send";
    form.appendChild(sendButton);
    doc.querySelector = function (selector) {
        return String(selector).indexOf("submit") >= 0 ? sendButton : null;
    };
    form.querySelector = function (selector) {
        return String(selector).indexOf("submit") >= 0 ? sendButton : null;
    };

    /* The real `attachFile()` creates the input and calls click(). Record the
     * input so the change handler receives the same synthetic File a browser
     * would hand it. */
    var baseCreate = doc.createElement;
    doc.createElement = function (tag) {
        var node = baseCreate(tag);
        if (String(tag).toLowerCase() === "input") {
            node.click = function () {
                this.files = pickerQueue.shift() || [];
                if (typeof this.onchange === "function") this.onchange({ target: this });
            };
        }
        return node;
    };

    function FakeBlob(parts, options) {
        var source = (parts || [])[0];
        if (source instanceof FakeBlob) this._bytes = source._bytes;
        else if (source && source.buffer) this._bytes = new Uint8Array(source);
        else if (source && source._bytes) this._bytes = source._bytes;
        else this._bytes = new Uint8Array(0);
        this.size = this._bytes.length;
        this.type = (options && options.type) || "";
    }
    function FakeFile(parts, name, options) {
        FakeBlob.call(this, parts, options);
        this.name = String(name == null ? "" : name);
    }
    FakeFile.prototype = Object.create(FakeBlob.prototype);
    FakeFile.prototype.constructor = FakeFile;
    function FakeReader() { this.result = null; this.onload = null; this.onerror = null; }
    FakeReader.prototype.readAsDataURL = function (blob) {
        if (!(blob instanceof FakeBlob)) throw new TypeError("not a Blob");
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
    ctx.atob = function (value) { return Buffer.from(String(value), "base64").toString("binary"); };

    ctx.location = { origin: "https://mail.example", search: "" };
    ctx.localStorage = {
        setItem: function (key, value) { store[key] = String(value); },
        getItem: function (key) {
            return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
        },
        removeItem: function (key) { delete store[key]; },
    };

    ctx.GBRecipientChips = {
        hasInvalid: function () { return []; },
        valueFor: function (name) {
            var field = doc.getElementById("compose-" + name);
            return field && field.value ? field.value : "";
        },
        setValues: function (values) {
            ["to", "cc", "bcc"].forEach(function (name) {
                var field = doc.getElementById("compose-" + name);
                if (field) field.value = values && values[name] ? values[name] : "";
            });
        },
        reset: function () {
            ["to", "cc", "bcc"].forEach(function (name) {
                var field = doc.getElementById("compose-" + name);
                if (field) field.value = "";
            });
        },
        syncInput: function () {},
    };
    ctx.GBMailSanitize = { html: function (value) { return String(value || ""); } };
    ctx.GBMailDraftsServer = {
        save: function (data) {
            state.saves.push(data);
            form.setAttribute("data-draft-id", "draft-A");
            return Promise.resolve({ row: { id: "draft-A" }, copied: false });
        },
        remove: function () { return Promise.resolve(true); },
        headers: function () { return { "Content-Type": "application/json" }; },
    };

    ctx.mailSessionReady = function () { return Promise.resolve(); };
    ctx.mailHasSession = function () { return false; };
    ctx.mailAuthHeaders = function () { return {}; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailFetch = function (url, init) {
        if (String(url).indexOf("/api/email/send") === 0) {
            state.sends.push({
                url: String(url),
                body: init && init.body ? JSON.parse(init.body) : null,
            });
            return Promise.resolve({
                ok: true,
                status: 200,
                text: function () { return Promise.resolve(""); },
            });
        }
        return Promise.resolve({
            ok: false,
            status: 404,
            json: function () { return Promise.resolve({ data: [] }); },
            text: function () { return Promise.resolve(""); },
        });
    };
    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };
    ctx.refreshMailList = function () {};

    load("mail/modules/01_compose.js", sandbox);
    load("mail/modules/02a_drafts_attachments.js", sandbox);
    load("mail/modules/02e_drafts_recipients.js", sandbox);
    load("mail/modules/02b_drafts.js", sandbox);
    load("mail/modules/02_panels_compose.js", sandbox);

    var handlers = doc._listeners.submit || [];
    assert(handlers.length === 1, "the composer binds exactly one submit handler");

    function pump(rounds) {
        return settle(rounds).then(function () {
            h.flush(sandbox, 4);
            return settle(rounds);
        });
    }

    function file(name, bytes) {
        return new FakeFile([new Uint8Array(Buffer.from(bytes || "X"))], name, { type: "text/plain" });
    }

    function pick(items) {
        pickerQueue.push(items || []);
        ctx.attachFile();
    }

    function pending() {
        return Array.isArray(ctx.__mailPendingAttachments) ? ctx.__mailPendingAttachments : [];
    }

    function chipNames() {
        return (attachments.children || []).map(function (chip) {
            var label = (chip.children || [])[0];
            return label ? String(label.textContent || "") : "";
        });
    }

    function submit() {
        handlers[0]({
            target: form,
            preventDefault: function () {},
            stopPropagation: function () {},
        });
        return pump();
    }

    function startMessage(fields) {
        ctx.openCompose();
        if (fields.to !== undefined) to.value = fields.to;
        if (fields.subject !== undefined) subject.value = fields.subject;
        if (fields.thread !== undefined) thread.value = fields.thread;
        if (fields.body !== undefined) body.innerHTML = fields.body;
        return pump();
    }

    function minimize() {
        return Promise.resolve(ctx.minimizeCompose()).then(function () {
            return pump();
        });
    }

    function draftSnapshot() {
        var key = "gb-mail-draft:https://mail.example:account-1";
        return store[key] ? JSON.parse(store[key]) : null;
    }

    return {
        ctx: ctx,
        state: state,
        doc: doc,
        form: form,
        to: to,
        cc: cc,
        bcc: bcc,
        subject: subject,
        thread: thread,
        body: body,
        modal: modal,
        attachments: attachments,
        draftState: draftState,
        pump: pump,
        file: file,
        pick: pick,
        pending: pending,
        chipNames: chipNames,
        submit: submit,
        startMessage: startMessage,
        minimize: minimize,
        draftSnapshot: draftSnapshot,
    };
}

/* A minimized message keeps its own draft; opening another conversation must
 * start from an empty attachment collection. */
function composeThenMinimize(app) {
    return app.startMessage({
        to: "test@example.invalid",
        subject: "Original",
        thread: "",
        body: "<p>Original body</p>",
    }).then(function () {
        app.pick([app.file("original.txt", ORIGINAL_BYTES)]);
        assert(app.pending().length === 1, "A receives original.txt");
        assert(app.chipNames().indexOf("original.txt") >= 0, "A shows the original.txt chip");
        return app.minimize();
    }).then(function () {
        assert(app.modal.open === false, "Minimize closes A after the durable save");
        assert(app.draftSnapshot(), "A keeps a local draft snapshot");
    });
}

test("Reply B starts with no inherited file and sends only B.pdf", function () {
    var app = boot();
    return composeThenMinimize(app).then(function () {
        return app.startMessage({
            to: "qa@example.invalid",
            subject: "Budget",
            thread: "message-B",
            body: "<p>My reply</p>",
        });
    }).then(function () {
        assert(app.pending().length === 0, "Reply B inherits no pending attachments");
        assert(app.chipNames().length === 0, "Reply B inherits no attachment chips");
        app.pick([app.file("B.pdf", REPLY_BYTES)]);
        assert(app.pending().length === 1 && app.pending()[0].name === "B.pdf",
            "Reply B holds only the file selected for it");
        return app.submit();
    }).then(function () {
        assert(app.state.sends.length === 1, "Reply B is sent once");
        var payload = app.state.sends[0].body;
        assert(payload.subject === "Budget", "the reply keeps its own subject");
        var names = (payload.attachments || []).map(function (item) { return item.filename; });
        assert(names.length === 1 && names[0] === "B.pdf",
            "only B.pdf reaches the outgoing request: " + JSON.stringify(names));
        assert(payload.attachments[0].content_base64 ===
            Buffer.from(REPLY_BYTES).toString("base64"),
            "the reply carries B.pdf's bytes");
    });
});

test("Reply all B and Forward B start empty as well", function () {
    var app = boot();
    return composeThenMinimize(app).then(function () {
        return app.startMessage({
            to: "qa@example.invalid, team@example.invalid",
            subject: "Budget",
            thread: "message-B",
            body: "<p>Reply all</p>",
        });
    }).then(function () {
        assert(app.pending().length === 0, "Reply all inherits no pending attachments");
        assert(app.chipNames().length === 0, "Reply all inherits no attachment chips");
        return app.submit();
    }).then(function () {
        assert(app.state.sends.length === 1, "Reply all is sent");
        assert(!(app.state.sends[0].body.attachments || []).length,
            "Reply all carries no inherited attachment");
    }).then(function () {
        // A fresh composer for Forward B. In production the forward handler
        // also clears the thread id; the session boundary is what matters.
        return app.startMessage({
            to: "",
            subject: "Fwd: Budget",
            thread: "",
            body: "<p>Forwarded body</p>",
        });
    }).then(function () {
        assert(app.pending().length === 0, "Forward inherits no pending attachments");
        assert(app.chipNames().length === 0, "Forward inherits no attachment chips");
    });
});

test("restoring A separately rehydrates original.txt exactly once", function () {
    var app = boot();
    return composeThenMinimize(app).then(function () {
        // Open a reply to B first: A's draft becomes an offer, not B's files.
        return app.startMessage({
            to: "qa@example.invalid",
            subject: "Budget",
            thread: "message-B",
            body: "<p>My reply</p>",
        });
    }).then(function () {
        assert(app.pending().length === 0, "B is still clean before restoring A");
        // A blank composer has no competing intent, so begin() restores A.
        app.ctx.openCompose();
        return app.pump();
    }).then(function () {
        assert(app.pending().length === 1 && app.pending()[0].name === "original.txt",
            "A is restored with original.txt once");
        assert(app.chipNames().filter(function (name) {
            return name === "original.txt";
        }).length === 1, "exactly one original.txt chip is shown");
        assert(app.pending()[0].size === Buffer.from(ORIGINAL_BYTES).length,
            "the restored file keeps its original byte length");
        return app.submit();
    }).then(function () {
        var payload = app.state.sends[0].body;
        var files = payload.attachments || [];
        assert(files.length === 1 && files[0].filename === "original.txt",
            "the restored draft sends original.txt once");
        assert(files[0].content_base64 === Buffer.from(ORIGINAL_BYTES).toString("base64"),
            "the restored draft sends the original bytes");
    });
});

test("restoring A into reply B drops the file with an explicit message", function () {
    var app = boot();
    var snapshot = null;
    return composeThenMinimize(app).then(function () {
        snapshot = app.draftSnapshot();
        assert(snapshot && snapshot.attachments && snapshot.attachments.length === 1,
            "A's snapshot kept original.txt");
        return app.startMessage({
            to: "qa@example.invalid",
            subject: "Budget",
            thread: "message-B",
            body: "<p>My reply</p>",
        });
    }).then(function () {
        app.ctx.GBMailDraftAttachments.restore(snapshot.attachments);
        return app.pump(2);
    }).then(function () {
        assert(app.pending().length === 0,
            "A's file is not added in the conversation B composer");
        assert(app.chipNames().length === 0, "no chip appears for the foreign file");
        var text = String(app.draftState.textContent || "");
        assert(text.indexOf("another conversation") >= 0,
            "the reader is told why the file was not added: " + text);
        app.pick([app.file("B.pdf", REPLY_BYTES)]);
        return app.submit();
    }).then(function () {
        var names = (app.state.sends[0].body.attachments || []).map(function (item) {
            return item.filename;
        });
        assert(names.length === 1 && names[0] === "B.pdf",
            "only B.pdf is sent after the foreign restore: " + JSON.stringify(names));
    });
});

test("a late read stamped by A's session cannot enter B's payload", function () {
    var app = boot();
    var oldSession = "";
    return app.startMessage({
        to: "test@example.invalid",
        subject: "Original",
        thread: "",
        body: "<p>Original body</p>",
    }).then(function () {
        oldSession = app.ctx.GBMailDraftAttachments.sessionId();
        app.pick([app.file("original.txt", ORIGINAL_BYTES)]);
        return app.minimize();
    }).then(function () {
        return app.startMessage({
            to: "qa@example.invalid",
            subject: "Budget",
            thread: "message-B",
            body: "<p>My reply</p>",
        });
    }).then(function () {
        var late = app.file("original.txt", ORIGINAL_BYTES);
        late.__mailAttachmentSession = oldSession;
        late.__mailConversation = "";
        app.ctx.__mailPendingAttachments.push(late);
        return app.submit();
    }).then(function () {
        var payload = app.state.sends[0].body;
        assert(!(payload.attachments || []).length,
            "the late A file is dropped from B's payload");
        var noticed = app.state.notices.some(function (notice) {
            return notice.message.indexOf("another conversation") >= 0;
        });
        assert(noticed,
            "the drop names why the late file was not sent: " +
            JSON.stringify(app.state.notices));
    });
});

h.finish();
