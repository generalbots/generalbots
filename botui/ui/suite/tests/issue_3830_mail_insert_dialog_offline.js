#!/usr/bin/env node
"use strict";
/*
 * #3830 — Insert link / Insert image used a GBModal prompt outside the native
 * composer dialog, so the field and its actions were inert. This offline test
 * runs the shipped insert modules against the real composer shape and proves:
 * no native prompt; the form is a child of #compose-modal and above the
 * message; the address field is focused/labelled and controls are 44px; only a
 * valid URL inserts one item at the cloned selection; Cancel/Escape/dialog
 * cancel change nothing, keep compose open and restore editor focus; reopening
 * leaves no stranded layer or duplicate handler.
 *
 * Run: node botui/ui/suite/tests/issue_3830_mail_insert_dialog_offline.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");
var assert = require("assert").strict;
var test = h.test;
var MAIL_DIR = path.join(__dirname, "..", "mail");
function mailFile(relative) {
    return fs.readFileSync(path.join(MAIL_DIR, relative), "utf8");
}
function element(doc, id, tag, parent) {
    var node = doc.createElement(tag || "div");
    if (id) node.id = id;
    (parent || doc.body).appendChild(node);
    return node;
}
function byClass(root, name) {
    if (!root) return null;
    if ((" " + root.className + " ").indexOf(" " + name + " ") >= 0) return root;
    var children = root.children || [];
    for (var i = 0; i < children.length; i += 1) {
        var found = byClass(children[i], name);
        if (found) return found;
    }
    return null;
}
function emit(node, type, event) {
    var listeners = (node._listeners && node._listeners[type]) || [];
    listeners.forEach(function (handler) { handler(event); });
}
/* A small Range/Selection double: it records insertion into the fake editor,
 * enough to prove the cloned selection is used and Cancel changes nothing. */
function FakeRange(host, collapsed) {
    this.host = host || null;
    this.collapsed = collapsed !== false;
    this.commonAncestorContainer = host || null;
    this.startContainer = host || null;
    this._after = null;
}
FakeRange.prototype.cloneRange = function () {
    var copy = new FakeRange(this.host, this.collapsed);
    copy._after = this._after;
    copy._text = this._text;
    return copy;
};
FakeRange.prototype.toString = function () { return this._text || ""; };
FakeRange.prototype.selectNodeContents = function (host) {
    this.host = host;
    this.commonAncestorContainer = host;
    this.startContainer = host;
    this.collapsed = false;
};
FakeRange.prototype.collapse = function () { this.collapsed = true; };
FakeRange.prototype.setStartAfter = function (node) {
    this.host = node.parentNode || this.host;
    this.commonAncestorContainer = this.host;
    this.startContainer = this.host;
    this._after = node;
    this.collapsed = true;
};
FakeRange.prototype.insertNode = function (node) {
    if (!this.host) return;
    if (this._after && this.host.children.indexOf(this._after) >= 0) {
        var index = this.host.children.indexOf(this._after);
        this.host.children.splice(index + 1, 0, node);
        node.parentNode = this.host;
        return;
    }
    this.host.appendChild(node);
};
FakeRange.prototype.surroundContents = function (node) {
    if (!this.host) return;
    var host = this.host;
    var children = host.children.slice();
    host.children = [];
    children.forEach(function (child) { node.appendChild(child); });
    host.appendChild(node);
};
FakeRange.prototype.extractContents = function () {
    var host = this.host;
    var children = host ? host.children.slice() : [];
    if (host) host.children = [];
    var fragment = { children: children, appendChild: function (child) { this.children.push(child); } };
    return fragment;
};
function boot(options) {
    options = options || {};
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var state = {
        nativePrompt: 0,
        gbPrompt: 0,
        modalClose: 0,
        selection: null,
        ranges: [],
    };
    // Native prompt and the GBModal prompt are both forbidden here.
    sandbox.context.GBModal = {
        prompt: function () {
            state.gbPrompt += 1;
            return "https://example.com/prompt-survived";
        },
    };
    sandbox.context.URL = URL;
    var modal = element(doc, "compose-modal", "dialog");
    modal.open = true;
    modal.close = function () {
        state.modalClose += 1;
        modal.open = false;
    };
    var content = element(doc, null, "div", modal);
    content.className = "modal-content";
    var body = element(doc, "compose-body", "div", content);
    body.setAttribute("contenteditable", "true");
    body.innerHTML = "";
    var selection = {
        rangeCount: 1,
        getRangeAt: function () { return state.selection; },
        removeAllRanges: function () { state.selection = null; },
        addRange: function (range) { state.selection = range; state.ranges.push(range); },
    };
    state.selection = new FakeRange(body, !options.selectedText);
    state.selection._text = options.selectedText || "";
    sandbox.context.getSelection = function () { return selection; };
    doc.createRange = function () { return new FakeRange(null, true); };
    sandbox.raw.getSelection = sandbox.context.getSelection;
    if (options.loadPanels) {
        h.load("mail/modules/02_panels_compose.js", sandbox);
    }
    h.load("mail/modules/02f_insert_dialog_form.js", sandbox);
    h.load("mail/modules/02e_insert_dialog.js", sandbox);
    var api = sandbox.context.GBMailInsertDialog;
    assert(api && typeof api.open === "function", "the insert module exposes GBMailInsertDialog.open");
    assert.strictEqual(typeof sandbox.context.insertLink, "function", "insertLink is a toolbar-callable global");
    assert.strictEqual(typeof sandbox.context.insertImage, "function", "insertImage is a toolbar-callable global");
    assert.strictEqual(sandbox.context._nativePrompt, 0, "loading the module never calls window.prompt");
    function layer() {
        // Search the live composer tree: the tiny DOM keeps removed ids in
        // getElementById, while a browser would drop them.
        return modal.children.filter(function (child) {
            return child.id === "mail-insert-dialog" ||
                (" " + child.className + " ").indexOf(" mail-insert-layer ") >= 0;
        })[0] || null;
    }
    function css() {
        var style = doc.getElementById("mail-insert-dialog-style");
        return style ? style.textContent : "";
    }
    function form() {
        var current = layer();
        return current ? byClass(current, "mail-insert-card") : null;
    }
    function input(id) {
        return doc.getElementById(id);
    }
    function error() {
        return doc.getElementById("mail-insert-error");
    }
    function cancelButton() {
        return byClass(form(), "mail-insert-cancel");
    }
    function confirmButton() {
        return byClass(form(), "mail-insert-confirm");
    }
    function submit() {
        var target = form();
        var event = {
            type: "submit",
            target: target,
            defaultPrevented: false,
            preventDefault: function () { this.defaultPrevented = true; },
        };
        emit(target, "submit", event);
        return event;
    }
    function press(key, extra) {
        var target = form();
        var event = {
            type: "keydown",
            key: key,
            target: input("mail-insert-url"),
            shiftKey: false,
            defaultPrevented: false,
            stopped: false,
            preventDefault: function () { this.defaultPrevented = true; },
            stopPropagation: function () { this.stopped = true; },
        };
        Object.keys(extra || {}).forEach(function (name) { event[name] = extra[name]; });
        emit(target, "keydown", event);
        return event;
    }
    function layerCount() {
        return modal.children.filter(function (child) {
            return (" " + child.className + " ").indexOf(" mail-insert-layer ") >= 0;
        }).length;
    }

    return {
        doc: doc,
        sandbox: sandbox,
        api: api,
        modal: modal,
        body: body,
        state: state,
        layer: layer,
        form: form,
        css: css,
        input: input,
        error: error,
        cancelButton: cancelButton,
        confirmButton: confirmButton,
        submit: submit,
        press: press,
        layerCount: layerCount,
    };
}

test("the form lives inside the composer, paints above it and receives focus", function () {
    var app = boot();
    assert.strictEqual(app.api.open("link"), true, "opening the link form succeeds");
    var layer = app.layer();
    assert(layer, "a dialog layer is rendered");
    assert.strictEqual(layer.parentNode, app.modal, "the layer is a child of #compose-modal, not document.body");
    assert.strictEqual(app.modal.children[app.modal.children.length - 1], layer,
        "the layer is appended after the composer content");
    assert.strictEqual(app.modal.contains(layer), true, "the top-layer dialog owns the insert form");
    assert.strictEqual(app.layerCount(), 1, "exactly one insert layer exists");

    var title = app.doc.getElementById("mail-insert-title");
    assert(title && /insert link/i.test(title.textContent), "the link action has a descriptive title");
    var url = app.input("mail-insert-url");
    assert(url, "the address field exists");
    assert.strictEqual(url.getAttribute("aria-describedby"), "mail-insert-error",
        "the address field points at the inline feedback");
    assert(app.input("mail-insert-text"), "the optional text field exists");
    assert.strictEqual(app.doc.activeElement, url, "the address field receives focus when the form opens");
    assert(app.error() && app.error().hidden === true, "no error is shown before a submit");

    var tab = app.press("Tab");
    assert.strictEqual(tab.defaultPrevented, true, "Tab is trapped inside the insert form");
    assert.strictEqual(app.doc.activeElement, app.input("mail-insert-text"),
        "Tab moves to the optional text field");
    app.press("Tab", { shiftKey: true });
    assert.strictEqual(app.doc.activeElement, url, "Shift+Tab moves back to the address field");

    var cancel = app.cancelButton();
    var confirm = app.confirmButton();
    assert(cancel && /cancel/i.test(cancel.textContent), "Cancel is present");
    assert(confirm && /insert/i.test(confirm.textContent), "Insert is present");

    var css = app.css();
    assert(/\.mail-insert-field :is\(input\)\{[^}]*min-block-size:44px/.test(css),
        "address fields are 44px tall");
    assert(/\.mail-insert-actions button\{[^}]*min-block-size:44px/.test(css),
        "Insert and Cancel are 44px targets");
    assert(/\.mail-insert-actions button\{[^}]*min-inline-size:44px/.test(css),
        "Insert and Cancel are 44px wide");
    assert(/\.mail-insert-layer\{[^}]*position:fixed/.test(css) &&
        /\.mail-insert-layer\{[^}]*inset:0/.test(css),
        "the form's layer is a fixed overlay over the composer");
    assert.strictEqual(app.state.nativePrompt, 0, "no window.prompt was used");
    assert.strictEqual(app.state.gbPrompt, 0, "no GBModal.prompt was used");
});

test("invalid addresses show inline feedback and change nothing", function () {
    var app = boot();
    app.api.open("link");
    var url = app.input("mail-insert-url");
    var event;

    ["javascript:alert(1)", "data:text/html,<b>x</b>", "https://", "example.com", ""].forEach(function (value) {
        url.value = value;
        event = app.submit();
        assert.strictEqual(event.defaultPrevented, true, "submit is handled for " + JSON.stringify(value));
        assert.strictEqual(app.error().hidden, false, "an invalid address is reported inline");
        assert(/valid/i.test(app.error().textContent), "the feedback explains what is wrong");
        assert.strictEqual(url.getAttribute("aria-invalid"), "true", "the field is marked invalid");
        assert.strictEqual(app.body.children.length, 0, "invalid " + JSON.stringify(value) + " inserts nothing");
        assert(app.layer(), "the dialog stays open after invalid input");
        assert.strictEqual(app.doc.activeElement, url, "focus stays on the address field");
    });

    url.value = "https://example.com";
    emit(url, "input", { type: "input", target: url });
    assert.strictEqual(app.error().hidden, true, "editing the address clears the error");

    var image = boot();
    image.api.open("image");
    var imageUrl = image.input("mail-insert-url");
    imageUrl.value = "data:image/svg+xml,<svg/>";
    image.submit();
    assert.strictEqual(image.body.children.length, 0, "a data: image is not inserted");
    assert.strictEqual(image.error().hidden, false, "the image form explains the rejection");
});

test("Insert adds one link at the saved selection with the optional text", function () {
    var app = boot();
    app.api.open("link");
    app.input("mail-insert-url").value = "https://example.com/page";
    app.input("mail-insert-text").value = "Example page";
    var event = app.submit();
    assert.strictEqual(event.defaultPrevented, true, "submit is handled");

    assert.strictEqual(app.body.children.length, 1, "exactly one item was inserted");
    var link = app.body.children[0];
    assert.strictEqual(link.tagName, "A", "the inserted item is a link");
    assert.strictEqual(link.getAttribute("href"), "https://example.com/page");
    assert.strictEqual(link.getAttribute("target"), "_blank");
    assert.strictEqual(link.getAttribute("rel"), "noopener noreferrer");
    assert.strictEqual(link.textContent, "Example page", "the optional text becomes the link label");
    assert.strictEqual(app.layer(), null, "the form closes after Insert");
    assert.strictEqual(app.doc.activeElement, app.body, "focus returns to the message editor");
    assert.strictEqual(app.state.modalClose, 0, "the composer stays open");
    assert.strictEqual(app.state.gbPrompt, 0, "the insert path never uses GBModal.prompt");

    // A second insert uses a fresh saved caret and reopens without duplicates.
    app.api.open("link");
    app.input("mail-insert-url").value = "https://example.com/two";
    app.submit();
    assert.strictEqual(app.body.children.length, 2, "the second insert adds one more item");
    assert.strictEqual(app.body.children[1].getAttribute("href"), "https://example.com/two");
    assert.strictEqual(app.layerCount(), 0, "no closed layer is left behind");

    app.api.open("link");
    app.api.open("link");
    assert.strictEqual(app.layerCount(), 1, "opening twice does not duplicate the form");
});

test("a blank text field falls back to the address and image description becomes alt", function () {
    var app = boot();
    app.api.open("link");
    app.input("mail-insert-url").value = "mailto:ana@example.com";
    app.submit();
    assert.strictEqual(app.body.children[0].textContent, "mailto:ana@example.com",
        "a link without text uses its address");

    app.api.open("image");
    app.input("mail-insert-url").value = "https://example.com/chart.png";
    app.input("mail-insert-text").value = "Quarterly chart";
    app.submit();
    var image = app.body.children[1];
    assert.strictEqual(image.tagName, "IMG", "the inserted item is an image");
    assert.strictEqual(image.getAttribute("src"), "https://example.com/chart.png");
    assert.strictEqual(image.getAttribute("alt"), "Quarterly chart", "the description becomes alt text");
    assert.strictEqual(image.style.maxWidth, "100%", "the image cannot overflow the message");
});

test("selected text pre-fills an editable link label", function () {
    var app = boot({ selectedText: "Existing words" });
    app.api.open("link");
    var text = app.input("mail-insert-text");
    assert.strictEqual(text.value, "Existing words", "the selected text is offered as the link label");
    text.value = "Better words";
    app.input("mail-insert-url").value = "https://example.com/selected";
    app.submit();
    var link = app.body.children[0];
    assert.strictEqual(link.tagName, "A", "the selection becomes one link");
    assert.strictEqual(link.getAttribute("href"), "https://example.com/selected");
    assert.strictEqual(link.textContent, "Better words", "the edited label replaces the selected text once");

    var untouched = boot({ selectedText: "Keep these words" });
    untouched.api.open("link");
    untouched.input("mail-insert-url").value = "https://example.com/keep";
    untouched.submit();
    assert.strictEqual(untouched.body.children[0].textContent, "Keep these words",
        "an unchanged label keeps the selected text");
});

test("Cancel, Escape and dialog cancel change nothing, restore focus and keep compose open", function () {
    var app = boot();
    app.api.open("link");
    app.input("mail-insert-url").value = "https://example.com/cancelled";
    app.input("mail-insert-text").value = "Should not appear";
    app.cancelButton().click();

    assert.strictEqual(app.body.children.length, 0, "Cancel inserts nothing");
    assert.strictEqual(app.layer(), null, "Cancel removes the layer");
    assert.strictEqual(app.doc.activeElement, app.body, "Cancel returns focus to the editor");
    assert.strictEqual(app.state.modalClose, 0, "Cancel does not close the composer");

    app.api.open("image");
    app.input("mail-insert-url").value = "https://example.com/never.png";
    var escape = app.press("Escape");
    assert.strictEqual(escape.defaultPrevented, true, "Escape is handled by the insert form");
    assert.strictEqual(escape.stopped, true, "Escape does not reach the composer");
    assert.strictEqual(app.body.children.length, 0, "Escape inserts nothing");
    assert.strictEqual(app.layer(), null, "Escape dismisses only the child form");
    assert.strictEqual(app.doc.activeElement, app.body, "Escape returns focus to the editor");
    assert.strictEqual(app.state.modalClose, 0, "Escape does not close the composer");

    app.api.open("image");
    var cancel = {
        type: "cancel",
        defaultPrevented: false,
        stopped: false,
        preventDefault: function () { this.defaultPrevented = true; },
        stopPropagation: function () { this.stopped = true; },
    };
    emit(app.modal, "cancel", cancel);
    assert.strictEqual(cancel.defaultPrevented, true, "the native dialog cancel event is intercepted");
    assert.strictEqual(app.layer(), null, "the dialog cancel event dismisses the child form");
    assert.strictEqual(app.body.children.length, 0, "the dialog cancel event inserts nothing");
    assert.strictEqual(app.state.modalClose, 0, "the composer remains open");
});

test("the shipped panel handlers delegate to the insert module and the pages load it after them", function () {
    var app = boot({ loadPanels: true });
    assert.strictEqual(app.sandbox.context.insertLink(), true, "insertLink from the shipped panel module opens the form");
    assert.strictEqual(app.layerCount(), 1, "one form is rendered through the toolbar path");
    assert.strictEqual(app.sandbox.context._nativePrompt, 0, "the toolbar path never calls window.prompt");
    assert.strictEqual(app.state.gbPrompt, 0, "the toolbar path never calls GBModal.prompt");

    var panels = mailFile("modules/02_panels_compose.js");
    assert(panels.indexOf("GBMailInsertDialog.open") >= 0, "the panel handlers delegate to GBMailInsertDialog");
    assert(!/GBModal\.prompt\s*\(/.test(panels), "the old prompt call is gone from the insert handlers");

    var moduleSource = mailFile("modules/02e_insert_dialog.js") +
        mailFile("modules/02f_insert_dialog_form.js");
    assert(moduleSource.indexOf("GBModal.prompt") < 0, "the insert modules do not use GBModal.prompt");
    assert(moduleSource.indexOf("window.prompt") < 0, "the insert modules do not use window.prompt");

    ["mail.html", "partials/03_content.html"].forEach(function (file) {
        var text = mailFile(file);
        var panelsAt = text.indexOf("modules/02_panels_compose.js");
        var formAt = text.indexOf("modules/02f_insert_dialog_form.js");
        var moduleAt = text.indexOf("modules/02e_insert_dialog.js");
        assert(panelsAt >= 0, file + " loads the panel module");
        assert(formAt >= 0, file + " loads the insert form markup module");
        assert(moduleAt >= 0, file + " loads the insert behaviour module");
        assert(formAt > panelsAt, file + " loads the insert form after the panel handlers");
        assert(moduleAt > formAt, file + " loads the insert behaviour after its markup");
    });
});

h.finish();
