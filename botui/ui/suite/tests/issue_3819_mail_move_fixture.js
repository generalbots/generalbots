"use strict";

/*
 * #3819 tiny-DOM fixture: the real composer markup, hit testing inside the
 * modal dialog's top layer, event dispatch and the outgoing payload mock used
 * by issue_3819_mail_move_recipient_offline.js. No server or browser.
 */

var fs = require("fs");
var assert = require("assert").strict;
var h = require("./shared_ui_harness");


function patchDom(doc) {
    var proto = Object.getPrototypeOf(doc.createElement("div"));
    if (proto._issue3819Patched) return;
    proto._issue3819Patched = true;
    proto.replaceChildren = function () {
        this.children.forEach(function (child) { child.parentNode = null; });
        this.children = [];
        this._map = {};
    };
    proto.dispatchEvent = function (event) {
        (this._listeners[event.type] || []).forEach(function (handler) { handler(event); });
        return true;
    };
    var baseRemoveChild = proto.removeChild;
    proto.removeChild = function (child) {
        baseRemoveChild.call(this, child);
        var doc = this.ownerDocument;
        if (child.id && doc && doc._ids[child.id] === child) delete doc._ids[child.id];
        return child;
    };
    proto.removeEventListener = function (type, handler) {
        this._listeners[type] = (this._listeners[type] || []).filter(function (entry) {
            return entry !== handler;
        });
    };
    proto.closest = function (selector) {
        var node = this;
        while (node) {
            if (selector === "dialog" && node.tagName === "DIALOG") return node;
            if (String(selector).charAt(0) === "." &&
                (" " + String(node.className || "") + " ").indexOf(" " + selector.slice(1) + " ") >= 0) {
                return node;
            }
            node = node.parentNode;
        }
        return null;
    };
    var baseQuery = proto.querySelector;
    proto.querySelector = function (selector) {
        if (selector === "button:not([disabled])") {
            for (var i = 0; i < this.children.length; i += 1) {
                if (this.children[i].tagName === "BUTTON" && !this.children[i].disabled) return this.children[i];
            }
            return null;
        }
        return baseQuery.call(this, selector);
    };
    proto.getBoundingClientRect = function () {
        return this._rect || { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 };
    };
}

function element(doc, id, tag, className, parent) {
    var node = doc.createElement(tag || "div");
    if (id) node.id = id;
    if (id && String(tag) === "input") node.name = id.replace("compose-", "");
    if (className) node.className = className;
    (parent || doc.body).appendChild(node);
    return node;
}

function boot(width) {
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    patchDom(doc);
    sandbox.context.innerWidth = width;
    sandbox.context.innerHeight = 844;
    sandbox.context.scrollX = 0;
    sandbox.context.scrollY = 0;
    doc.documentElement.clientWidth = width;
    doc.documentElement.clientHeight = 844;

    var modal = element(doc, "compose-modal", "dialog", "modal");
    modal._rect = { left: 0, top: 0, right: width, bottom: 844, width: width, height: 844 };
    var form = element(doc, "compose-form", "form", "compose-form", modal);
    var toRow = element(doc, null, "div", "compose-row", form);
    var toField = element(doc, null, "div", "recipient-field", toRow);
    element(doc, "compose-to-chips", "div", "recipient-chips", toField);
    element(doc, "compose-to", "input", "compose-input", toField);
    var ccRow = element(doc, null, "div", "cc-bcc", form);
    ccRow.style.display = "none";
    var ccField = element(doc, null, "div", "recipient-field", ccRow);
    element(doc, "compose-cc-chips", "div", "recipient-chips", ccField);
    element(doc, "compose-cc", "input", "compose-input", ccField);
    var bccField = element(doc, null, "div", "recipient-field", ccRow);
    element(doc, "compose-bcc-chips", "div", "recipient-chips", bccField);
    element(doc, "compose-bcc", "input", "compose-input", bccField);
    var subject = element(doc, "compose-subject", "input", "compose-input", form);
    /* The field that swallowed the original tap: it covers the menu area. */
    subject._rect = { left: 0, top: 450, right: width, bottom: 720, width: width, height: 270 };
    element(doc, "compose-recipient-status", "div", "recipient-status", form);

    h.load("mail/modules/06b_recipient_chips.js", sandbox);
    h.load("mail/modules/06c_recipient_move.js", sandbox);
    var chips = sandbox.context.GBRecipientChips;
    assert(chips && typeof chips.setValues === "function", "the chip module exposes setValues");
    assert(sandbox.context.GBRecipientMove && typeof sandbox.context.GBRecipientMove.open === "function",
        "the move module exposes open");

    var world = {
        doc: doc,
        sandbox: sandbox,
        context: sandbox.context,
        chips: chips,
        move: sandbox.context.GBRecipientMove,
        modal: modal,
        form: form,
        ccRow: ccRow,
        subject: subject,
        anchor: { left: 210, top: 700, right: 231, bottom: 716, width: 21, height: 16 },
        width: width,
    };
    world.host = function (field) { return doc.getElementById("compose-" + field + "-chips"); };
    return world;
}

function visible(node) {
    for (var current = node; current; current = current.parentNode) {
        if (current.style && current.style.display === "none") return false;
        if (current.hidden) return false;
        if (current.attributes && current.getAttribute && current.getAttribute("hidden") !== null) return false;
    }
    return true;
}

function collect(node, out) {
    out.push(node);
    node.children.forEach(function (child) { collect(child, out); });
}

function inTopLayer(node) {
    for (var current = node; current; current = current.parentNode) {
        if (current.tagName === "DIALOG") return true;
    }
    return false;
}

function effectiveZ(node) {
    var z = 0;
    for (var current = node; current; current = current.parentNode) {
        var value = parseInt(current.style && current.style.zIndex, 10);
        if (!isNaN(value)) z = Math.max(z, value);
    }
    return z + (inTopLayer(node) ? 1000000000 : 0);
}

function depthOf(node) {
    var depth = 0;
    for (var current = node; current; current = current.parentNode) depth += 1;
    return depth;
}

function hitTest(doc, x, y) {
    var nodes = [];
    collect(doc.body, nodes);
    var best = null;
    var bestZ = -Infinity;
    var bestDepth = -1;
    nodes.forEach(function (node) {
        if (!node.getBoundingClientRect || !visible(node)) return;
        var rect = node.getBoundingClientRect();
        if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) return;
        var z = effectiveZ(node);
        var depth = depthOf(node);
        if (z > bestZ || (z === bestZ && depth > bestDepth)) {
            best = node;
            bestZ = z;
            bestDepth = depth;
        }
    });
    return best;
}

function fire(doc, target, type, extra) {
    var event = Object.assign({
        type: type,
        target: target,
        defaultPrevented: false,
        _stop: false,
        _immediate: false,
        preventDefault: function () { this.defaultPrevented = true; },
        stopPropagation: function () { this._stop = true; },
        stopImmediatePropagation: function () { this._stop = true; this._immediate = true; },
    }, extra || {});
    function invoke(node) {
        (node._listeners[type] || []).forEach(function (handler) {
            if (event._immediate) return;
            handler(event);
        });
    }
    invoke(doc);
    if (target !== doc && !event._stop) {
        for (var node = target; node && !event._stop; node = node.parentNode) {
            if (node !== doc) invoke(node);
        }
    }
    return event;
}

function chipNodes(world, field) {
    return world.host(field).children.filter(function (node) {
        return (" " + node.className + " ").indexOf(" recipient-chip ") >= 0;
    });
}

function chipEmails(world, field) {
    return chipNodes(world, field).map(function (node) { return node.getAttribute("data-email"); });
}

function visibleEmails(world, field) {
    return chipNodes(world, field).filter(visible).map(function (node) {
        return node.getAttribute("data-email");
    });
}

function moveButton(world, field, email) {
    var chip = chipNodes(world, field).filter(function (node) {
        return node.getAttribute("data-email") === email;
    })[0];
    assert(chip, field + " has a chip for " + email);
    var button = chip.children.filter(function (node) {
        return (" " + node.className + " ").indexOf(" recipient-chip-move ") >= 0;
    })[0];
    assert(button, field + " chip has a move control");
    return button;
}

function openMenu(world, field, email) {
    var button = moveButton(world, field, email);
    button._rect = world.anchor;
    fire(world.doc, button, "click");
    var menu = world.doc.getElementById("recipient-move-menu");
    assert(menu, "the move menu is rendered");
    return menu;
}

function menuOptions(menu) {
    return menu.children.filter(function (node) { return node.tagName === "BUTTON"; });
}

function labelIndex(target) {
    return target === "to" ? 0 : target === "cc" ? 1 : 2;
}

function rectsForMenu(menu) {
    var left = parseFloat(menu.style.left) || 0;
    var top = parseFloat(menu.style.top) || 0;
    var width = parseFloat(menu.style.width) || 200;
    var options = menuOptions(menu);
    var headingHeight = 28;
    menu._rect = {
        left: left,
        top: top,
        right: left + width,
        bottom: top + headingHeight + options.length * 44 + 8,
        width: width,
        height: headingHeight + options.length * 44 + 8,
    };
    options.forEach(function (option, index) {
        option._rect = {
            left: left + 4,
            top: top + headingHeight + index * 44,
            right: left + width - 4,
            bottom: top + headingHeight + (index + 1) * 44,
            width: width - 8,
            height: 44,
        };
    });
    return { menu: menu, options: options };
}

function payload(world) {
    function recipientsFor(name, inputId) {
        var value = world.chips.valueFor(name);
        if (value) return value;
        var input = world.doc.getElementById(inputId);
        return input ? String(input.value || "").trim() : "";
    }
    var data = { to: recipientsFor("to", "compose-to") };
    var cc = recipientsFor("cc", "compose-cc");
    var bcc = recipientsFor("bcc", "compose-bcc");
    if (cc.trim()) data.cc = cc.trim();
    if (bcc.trim()) data.bcc = bcc.trim();
    return data;
}

function addresses(value) {
    return String(value == null ? "" : value).split(/\s*,\s*/).map(function (token) {
        var matched = token.match(/<([^>]+)>/);
        return (matched ? matched[1] : token).trim();
    }).filter(function (address) { return address.length > 0; });
}

function assertPayloadMatches(world, label) {
    var data = payload(world);
    ["to", "cc", "bcc"].forEach(function (field) {
        assert.deepStrictEqual(
            addresses(data[field]),
            visibleEmails(world, field),
            label + ": the " + field + " payload equals the visible chips"
        );
        assert.deepStrictEqual(
            addresses(world.chips.valueFor(field)),
            visibleEmails(world, field),
            label + ": valueFor(" + field + ") equals the visible chips"
        );
    });
    return data;
}

function setOnly(world, field, email) {
    var values = {};
    values[field] = email;
    world.chips.setValues(values);
}

function moveTo(world, from, to, email) {
    var menu = openMenu(world, from, email);
    var option = menuOptions(menu)[labelIndex(to)];
    assert(!option.disabled, "the destination option is enabled");
    fire(world.doc, option, "click");
    return option;
}

module.exports = {
    boot: boot,
    visible: visible,
    hitTest: hitTest,
    fire: fire,
    chipNodes: chipNodes,
    chipEmails: chipEmails,
    visibleEmails: visibleEmails,
    moveButton: moveButton,
    openMenu: openMenu,
    menuOptions: menuOptions,
    rectsForMenu: rectsForMenu,
    payload: payload,
    addresses: addresses,
    assertPayloadMatches: assertPayloadMatches,
    setOnly: setOnly,
    moveTo: moveTo,
};
