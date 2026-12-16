"use strict";

/*
 * Shared composer fixture for the #3828 draft tests.
 *
 * Builds the To/Cc/Bcc inputs, the chip hosts, the draft status region and a
 * transport double, then loads the shipped Mail modules into the tiny DOM from
 * shared_ui_harness. Split out of the test files so each one stays well under
 * the 450-line limit (`chat-conv-stub-dom.js` follows the same pattern).
 *
 * Both `boot()` calls share one in-memory localStorage via `options.store`, so
 * a second boot with the same store is the "fresh page load" the drafts must
 * survive.
 *
 * No server, browser, database or cargo.
 */

var h = require("./shared_ui_harness");

var ORIGIN = "https://mail.example";
var ACCOUNT = "account-1";
var DRAFT_KEY = "gb-mail-draft:" + ORIGIN + ":" + ACCOUNT;

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function makeStore(seed) {
    var data = seed || {};
    return {
        data: data,
        setItem: function (key, value) { data[key] = String(value); },
        getItem: function (key) {
            return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
        },
        removeItem: function (key) { delete data[key]; }
    };
}

/* A browser that refuses the write (quota, private mode): `setItem` throws, so
 * nothing is ever durable on the device. */
function makeFailingStore() {
    return {
        setItem: function () { throw new Error("QuotaExceededError"); },
        getItem: function () { return null; },
        removeItem: function () {}
    };
}

function boot(options) {
    options = options || {};
    var doc = h.makeDocument();
    doc.hidden = false;
    var sandbox = h.makeSandbox(doc);
    var ctx = sandbox.context;
    var store = options.store || makeStore();
    var state = { calls: [], closes: 0 };

    ctx.location = { origin: ORIGIN };
    ctx.localStorage = store;
    // 06b renders its chips with replaceChildren(); the shared tiny DOM has no
    // such helper, so give every element the same one before the module loads.
    var proto = Object.getPrototypeOf(doc.createElement("div"));
    proto.replaceChildren = function () { this.children = []; this._map = {}; };
    proto.dispatchEvent = function (event) {
        var node = this;
        while (node) {
            var handlers = node._listeners && node._listeners[event.type];
            if (handlers) handlers.slice().forEach(function (handler) { handler(event); });
            node = node.parentNode;
        }
        return true;
    };

    function append(id, tag, parent) {
        var node = doc.createElement(tag || "div");
        node.id = id;
        if (parent) parent.appendChild(node);
        else doc.body.appendChild(node);
        return node;
    }

    var form = append("compose-form", "form");
    var to = append("compose-to", "input");
    var toChips = append("compose-to-chips", "div");
    toChips.className = "recipient-chips";
    var ccRow = append("cc-bcc-row", "div");
    ccRow.className = "cc-bcc";
    ccRow.style.display = "none";
    var cc = append("compose-cc", "input", ccRow);
    var ccChips = append("compose-cc-chips", "div", ccRow);
    ccChips.className = "recipient-chips";
    var bccRow = append("bcc-row", "div");
    bccRow.className = "cc-bcc";
    bccRow.style.display = "none";
    var bcc = append("compose-bcc", "input", bccRow);
    var bccChips = append("compose-bcc-chips", "div", bccRow);
    bccChips.className = "recipient-chips";
    var subject = append("compose-subject", "input");
    subject.value = options.subject || "";
    append("compose-in-reply-to", "input");
    var body = append("compose-body", "div");
    body.innerHTML = options.body || "";
    var account = append("compose-account", "select");
    account.value = ACCOUNT;
    var draftState = append("compose-draft-state", "div");
    append("compose-recipient-status", "div");
    var modal = append("compose-modal", "dialog");
    modal.close = function () {};
    ctx.closeCompose = function () { state.closes += 1; };
    ctx.showNotification = function () {};
    ctx.refreshMailList = function () {};
    ctx.__mailPendingAttachments = [];
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailAuthHeaders = function () { return { "Content-Type": "application/json" }; };
    ctx.fetch = function (url, init) {
        var call = {
            url: String(url),
            method: (init && init.method) || "GET",
            body: init && init.body ? JSON.parse(init.body) : null
        };
        state.calls.push(call);
        return Promise.resolve({
            ok: true,
            status: 200,
            json: function () { return Promise.resolve({ id: "draft-3828" }); },
            text: function () { return Promise.resolve(""); }
        });
    };
    ctx.mailFetch = ctx.fetch;

    h.load("mail/modules/06b_recipient_chips.js", sandbox);
    h.load("mail/modules/02a_drafts_attachments.js", sandbox);
    h.load("mail/modules/02e_drafts_recipients.js", sandbox);
    h.load("mail/modules/02d_drafts_server.js", sandbox);
    h.load("mail/modules/02b_drafts.js", sandbox);

    function chipNodes(name) {
        var host = doc.getElementById("compose-" + name + "-chips");
        var nodes = host && host.children ? host.children : [];
        var found = [];
        for (var i = 0; i < nodes.length; i += 1) {
            if (nodes[i] && nodes[i].classList && nodes[i].classList.contains("recipient-chip")) {
                found.push(nodes[i]);
            }
        }
        return found;
    }

    function type(input, text) {
        input.value = text;
        (input._listeners.input || []).slice().forEach(function (handler) {
            handler({ target: input });
        });
        (form._listeners.input || []).slice().forEach(function (handler) {
            handler({ target: input });
        });
    }

    function pressEnter(input) {
        (input._listeners.keydown || []).slice().forEach(function (handler) {
            handler({
                key: "Enter",
                target: input,
                preventDefault: function () {},
                stopPropagation: function () {}
            });
        });
        // render() dispatches gb-recipients-changed, which bubbles to the form's
        // debounced autosave in a browser; dispatchEvent above does the same.
    }

    function fire(node, type, event) {
        var handlers = node && node._listeners && node._listeners[type];
        if (handlers) handlers.slice().forEach(function (handler) { handler(event || { target: node }); });
    }

    /* A real focus change is blur on the input plus focusout on the form, where
     * the drafts module writes the exact state without waiting for the timer. */
    function blur(input) {
        fire(input, "blur");
        fire(form, "focusout");
    }

    function composeStart(input) {
        fire(input, "compositionstart");
    }

    function composeEnd(input, text) {
        input.value = text;
        fire(input, "compositionend");
        fire(input, "input");
        fire(form, "input");
    }

    function rotate() {
        fire(doc, "orientationchange");
    }

    function interrupt() {
        doc.hidden = true;
        fire(doc, "visibilitychange");
        fire(doc, "pagehide");
    }

    function resume() {
        doc.hidden = false;
    }

    function record() {
        var raw = store.getItem(DRAFT_KEY);
        return raw ? JSON.parse(raw) : null;
    }

    return {
        doc: doc,
        ctx: ctx,
        sandbox: sandbox,
        store: store,
        state: state,
        form: form,
        to: to,
        cc: cc,
        bcc: bcc,
        subject: subject,
        body: body,
        ccRow: ccRow,
        bccRow: bccRow,
        draftState: draftState,
        type: type,
        pressEnter: pressEnter,
        blur: blur,
        composeStart: composeStart,
        composeEnd: composeEnd,
        rotate: rotate,
        interrupt: interrupt,
        resume: resume,
        record: record,
        chipCount: function (name) { return chipNodes(name).length; },
        chipEmails: function (name) {
            return chipNodes(name).map(function (node) { return node.getAttribute("data-email"); });
        },
        chipInvalid: function (name) {
            return chipNodes(name).some(function (node) {
                return node.classList.contains("is-invalid");
            });
        },
        flush: function (rounds) { h.flush(sandbox, rounds || 2); }
    };
}

module.exports = {
    ORIGIN: ORIGIN,
    ACCOUNT: ACCOUNT,
    DRAFT_KEY: DRAFT_KEY,
    settle: settle,
    makeStore: makeStore,
    makeFailingStore: makeFailingStore,
    boot: boot
};
