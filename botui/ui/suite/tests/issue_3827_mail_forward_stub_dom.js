"use strict";

/*
 * #3827 — tiny-DOM fixture for the Mail forward regression. It boots the real
 * `01_compose.js`, `01c_mail_forward.js` and the shipped draft modules
 * (`02a`, `02e`, `02b`) so a test can assert the composer, the saved draft and
 * the outgoing request from the same model.
 */

var h = require("./shared_ui_harness");

var MARKER = "QA-DECISION-42";

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 30); i += 1) {
        promise = promise.then(function () {});
    }
    return promise;
}

function element(doc, id, tag) {
    var node = doc.createElement(tag || "div");
    node.id = id;
    doc.body.appendChild(node);
    return node;
}

function add(parent, className, text, tag) {
    var node = parent.ownerDocument.createElement(tag || "div");
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    parent.appendChild(node);
    return node;
}

function snapshot(node) {
    return JSON.stringify({
        html: String(node.innerHTML || ""),
        text: String(node.textContent || ""),
        children: (node.children || []).length,
        attrs: JSON.stringify(node.attributes || {}),
    });
}

function occurrences(value, needle) {
    return String(value || "").split(needle).length - 1;
}

function findByAttr(root, name) {
    if (!root) return null;
    if (root.getAttribute && root.getAttribute(name) != null) return root;
    var children = root.children || [];
    for (var i = 0; i < children.length; i += 1) {
        var found = findByAttr(children[i], name);
        if (found) return found;
    }
    return null;
}

function boot(options) {
    options = options || {};
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var ctx = sandbox.context;
    var store = {};
    var state = { sends: [], saves: [], notices: [], closes: 0, shows: 0 };

    var form = element(doc, "compose-form", "form");
    var to = element(doc, "compose-to", "input");
    var cc = element(doc, "compose-cc", "input");
    var bcc = element(doc, "compose-bcc", "input");
    var subject = element(doc, "compose-subject", "input");
    var thread = element(doc, "compose-in-reply-to", "input");
    var body = element(doc, "compose-body");
    var hidden = element(doc, "compose-body-hidden", "input");
    var attachments = element(doc, "compose-attachments");
    var account = element(doc, "compose-account", "select");
    account.value = "account-1";
    element(doc, "compose-status");
    element(doc, "compose-draft-state");
    var modal = element(doc, "compose-modal");
    modal.showModal = function () { state.shows += 1; };
    modal.close = function () { state.closes += 1; };

    var sendButton = doc.createElement("button");
    sendButton.setAttribute("type", "submit");
    sendButton.textContent = "Send";
    form.appendChild(sendButton);
    function querySubmit(selector) {
        return /submit/.test(String(selector)) ? sendButton : null;
    }
    doc.querySelector = querySubmit;
    form.querySelector = querySubmit;

    var content = element(doc, "mail-content");
    var originalSubject = options.subject == null ? "Budget" : options.subject;

    function makeForward(parent) {
        var button = doc.createElement("button");
        button.setAttribute("data-forward-from", "ana@example.com");
        button.setAttribute("data-forward-subject", originalSubject);
        parent.appendChild(button);
        return button;
    }

    function addBody(parent, force) {
        if (options.missingBody && !force) return null;
        var text = options.bodyText === undefined
            ? MARKER + " approve the budget"
            : (options.bodyText === null ? "" : options.bodyText);
        var bodyNode = add(parent, options.bodyClass || "mail-body-plain", text);
        if (options.bodyHtml != null) bodyNode.innerHTML = options.bodyHtml;
        state.sourceBody = bodyNode;
        return bodyNode;
    }

    if (options.view === "inbox") {
        /* list_emails_htmx.rs — the individual message opened from the inbox:
         * .mail-actions with the Forward button, then h2, meta and .mail-body. */
        var view = add(content, "mail-content-view");
        state.forwardButton = makeForward(add(view, "mail-actions"));
        add(view, "", originalSubject, "h2");
        var meta = add(view, "");
        var person = add(meta, "");
        add(person, "", "Ana");
        add(person, "", "to: me@example.com");
        add(meta, "text-sm text-gray", "Dec 14, 2026 10:24");
        addBody(view);
        if (!options.missingBody) {
            var files = add(view, "mail-attachments");
            (options.files || ["report.pdf", "budget.xlsx"]).forEach(function (name) {
                add(add(files, "mail-attachment", null, "button"), "mail-attachment-name", name, "span");
            });
        }
        state.source = view;
    } else if (options.withMessage !== false) {
        /* The shipped thread renderer nests body, sender, date and Forward in
         * the same .thread-message element. */
        var message = add(content, "thread-message", null, "details");
        add(message, "thread-from", "<ana@example.com>");
        add(message, "thread-date", "Dec 14, 2026 10:24");
        addBody(message);
        state.forwardButton = makeForward(message);
        if (options.threadAttachments || options.threadHasAttachments) {
            /* conversation_render.rs adds these to the .thread-message when the
             * original has attachments (the names are resolved server-side). */
            message.setAttribute("data-forward-has-attachments", "1");
            if (options.threadAttachments) {
                message.setAttribute("data-forward-attachments",
                    options.threadAttachments.join(", "));
            }
        }
        var reply = doc.createElement("button");
        reply.setAttribute("data-reply-from", "ana@example.com");
        reply.setAttribute("data-reply-subject", "Re: " + originalSubject);
        reply.setAttribute("data-in-reply-to", "<message-1@example.com>");
        message.appendChild(reply);
        state.replyButton = reply;
        state.source = message;

        /* Middle of a three-message thread: the forward action and the quote
         * must resolve to this message only, never its neighbours. */
        if (options.middle) {
            function adjacent(text) {
                var sibling = add(content, "thread-message", null, "details");
                add(sibling, "thread-from", "<other@example.com>");
                add(sibling, "thread-date", "Dec 13, 2026 09:00");
                add(sibling, "mail-body-plain", text);
                makeForward(sibling);
                return sibling;
            }
            var older = adjacent("OLDER-ADJACENT old decision");
            content.children.pop();
            older.parentNode = content;
            content.children.unshift(older);
            content.appendChild(adjacent("NEWER-ADJACENT later reply"));
        }
    }

    ctx.mailSessionReady = function () { return Promise.resolve(); };
    ctx.mailHasSession = function () { return false; };
    ctx.mailAuthHeaders = function () { return {}; };
    ctx.mailSuiteToken = function () { return "suite-token"; };
    ctx.mailAccessToken = function () { return "access-token"; };
    ctx.mailFetch = function (url, init) {
        state.sends.push({
            url: String(url),
            body: init && init.body ? JSON.parse(init.body) : null,
        });
        return Promise.resolve({
            ok: true,
            status: 200,
            json: function () { return Promise.resolve({ data: [] }); },
            text: function () { return Promise.resolve(""); },
        });
    };
    ctx.showNotification = function (message, kind) {
        state.notices.push({ message: String(message || ""), kind: kind });
    };
    ctx.refreshMailList = function () {};
    function setRecipient(name, value) {
        var field = doc.getElementById("compose-" + name);
        if (field) field.value = String(value || "");
    }
    ctx.GBRecipientChips = {
        hasInvalid: function () { return []; },
        valueFor: function (name) {
            var field = doc.getElementById("compose-" + name);
            return field ? String(field.value || "") : "";
        },
        setValues: function (values) {
            ["to", "cc", "bcc"].forEach(function (name) {
                setRecipient(name, values && values[name]);
            });
        },
        reset: function () {
            ["to", "cc", "bcc"].forEach(function (name) { setRecipient(name, ""); });
        },
    };
    ctx.location = { origin: "https://mail.example", search: "" };
    ctx.localStorage = {
        setItem: function (key, value) { store[key] = String(value); },
        getItem: function (key) {
            return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
        },
        removeItem: function (key) { delete store[key]; },
    };
    ctx.GBMailDraftsServer = {
        save: function (data) {
            state.saves.push(data);
            return Promise.resolve({ copied: false });
        },
        remove: function () { return Promise.resolve(true); },
        headers: function () { return { "Content-Type": "application/json" }; },
    };
    ctx.__mailPendingAttachments = options.pendingAttachments || [];

    h.load("mail/modules/01_compose.js", sandbox);
    h.load("mail/modules/02a_drafts_attachments.js", sandbox);
    h.load("mail/modules/02e_drafts_recipients.js", sandbox);
    h.load("mail/modules/02b_drafts.js", sandbox);
    h.load("mail/modules/01c_mail_forward.js", sandbox);

    var legacyCalls = 0;
    doc.addEventListener("click", function () { legacyCalls += 1; }, true);

    function click(target) {
        var event = {
            target: target,
            prevented: 0,
            propagated: 0,
            stopped: false,
            preventDefault: function () { this.prevented += 1; },
            stopPropagation: function () { this.propagated += 1; },
            stopImmediatePropagation: function () { this.stopped = true; },
        };
        var handlers = (doc._listeners.click || []).slice();
        for (var i = 0; i < handlers.length; i += 1) {
            if (event.stopped) break;
            handlers[i](event);
        }
        return event;
    }

    function submit() {
        var handlers = doc._listeners.submit || [];
        h.assert(handlers.length === 1, "the composer binds exactly one submit handler");
        handlers[0]({
            target: form,
            preventDefault: function () {},
            stopPropagation: function () {},
        });
        return settle();
    }

    return {
        ctx: ctx, state: state, doc: doc, form: form, to: to, cc: cc, bcc: bcc,
        subject: subject, thread: thread, body: body, hidden: hidden,
        attachments: attachments, modal: modal, sendButton: sendButton,
        click: click, submit: submit, store: store,
        legacyCalls: function () { return legacyCalls; },
        restoreBody: function () { return addBody(state.source, true); },
        saveDraft: function () {
            return ctx.GBMailDrafts.save(true).then(function () { return settle(); });
        },
    };
}

module.exports = {
    MARKER: MARKER,
    boot: boot,
    settle: settle,
    add: add,
    snapshot: snapshot,
    occurrences: occurrences,
    findByAttr: findByAttr,
};
