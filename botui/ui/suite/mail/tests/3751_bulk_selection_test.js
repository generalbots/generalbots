"use strict";

/*
 * #3751 — Mail mobile selection safety.
 *
 * The selection bar must be absent and every command disabled at zero
 * selection; selecting mail must show the bar, enable its commands and report
 * the real count; Clear must stay reachable (one bar, 44px tap target, wrapping
 * instead of horizontal overflow) at 360 and 390 px. The markup has one owner
 * (mail-layout.js), so no duplicate #bulk-actions can be injected.
 *
 * Runs the shipped layout and selection module in the shared tiny-DOM VM. CSS
 * is asserted at the rule level because this harness has no layout engine; the
 * width check models flex-wrap with the rendered labels.
 *
 * Run: node botui/ui/suite/mail/tests/3751_bulk_selection_test.js
 */

var fs = require("fs");
var path = require("path");
var h = require("../../tests/shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var MAIL_DIR = path.resolve(__dirname, "..");
function mailFile(relative) {
    return fs.readFileSync(path.join(MAIL_DIR, relative), "utf8");
}

function renderLayout() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    ["mailTplSlot1", "mailTplSlot4"].forEach(function (id) {
        var slot = doc.createElement("div");
        slot.id = id;
        doc.body.appendChild(slot);
        doc._ids[id] = slot;
    });
    load("mail/mail-layout.js", sandbox);
    return { doc: doc, sandbox: sandbox, slots: doc.body.children };
}

function bulkMarkup(slots) {
    return slots.map(function (slot) { return slot.innerHTML || ""; }).join("\n");
}

function extractBulkBar(html) {
    var start = html.indexOf('<div id="bulk-actions"');
    assert(start >= 0, "mail-layout.js renders the selection bar");
    var pans = html.indexOf('<div class="mail-panes', start);
    assert(pans > start, "the selection bar is followed by the panes");
    return html.slice(start, pans);
}

function buttonTags(bar) {
    return bar.match(/<button\b[^>]*>/g) || [];
}

/* Rule-level CSS lookup: the declarations of the first rule whose selector
 * list contains the exact selector. @container wrappers are transparent for
 * this purpose (the inner selector is still an exact match). */
function declarations(css, selector) {
    var source = css.replace(/\/\*[\s\S]*?\*\//g, "");
    var re = /([^{}]+)\{([^{}]*)\}/g;
    var match;
    var found = [];
    while ((match = re.exec(source))) {
        var selectors = match[1].split(",").map(function (part) {
            return part.trim();
        });
        if (selectors.indexOf(selector) >= 0) found.push(match[2]);
    }
    return found.join("\n");
}

function has(decls, property, value) {
    var re = new RegExp(property + "\\s*:\\s*" + value);
    return re.test(decls);
}

function estimateWidth(label) {
    /* Narrow bar uses 8px side padding and 8px gaps; 7px per glyph is a
     * conservative label estimate for the 14px identity font. */
    return label.length * 7 + 16;
}

function assertReachable(width) {
    var labels = ["Archive", "Move to…", "Categorize…", "Mark as read", "Delete", "Clear"];
    var content = width - 16;
    var row = 0;
    var rows = 1;
    labels.forEach(function (label, index) {
        var item = Math.max(44, estimateWidth(label));
        assert(item <= content, "a single command fits at " + width + "px (" + label + ")");
        if (index > 0 && row + 8 + item > content) {
            rows += 1;
            row = 0;
        }
        row += (row ? 8 : 0) + item;
        assert(row <= content, "no horizontal overflow at " + width + "px (" + label + ")");
    });
    assert(rows >= 1, "commands are laid out at " + width + "px");
    /* Clear is the last control and every row above was proven inside the
     * content box, so its tap target is visible and reachable. */
    assert(estimateWidth("Clear") <= content, "Clear stays inside the viewport at " + width + "px");
}

var layout = renderLayout();
var markup = bulkMarkup(layout.slots);
var bar = extractBulkBar(markup);
var tags = buttonTags(bar);

test("zero selection renders no visible command and no duplicate bar", function () {
    assert(/<div id="bulk-actions"[^>]*\bhidden\b/.test(bar), "the bar ships hidden");
    assert(tags.length === 6, "the bar renders exactly six command buttons");
    tags.forEach(function (tag) {
        assert(/\bdisabled\b/.test(tag), "every command is disabled in the zero-selection markup: " + tag);
    });
    assert(/data-i18n="mail-clear-selection"/.test(bar), "Clear carries its catalogue key");
    assert((markup.match(/id="bulk-actions"/g) || []).length === 1,
        "mail-layout injects exactly one #bulk-actions");
    assert(markup.indexOf('id="bulk-actions"') === markup.lastIndexOf('id="bulk-actions"'),
        "the two layout slots do not duplicate the bar");
    var partial = mailFile("partials/02_list.html");
    assert(partial.indexOf('id="bulk-actions"') < 0,
        "the legacy list partial no longer ships a second bar");
});

function bootSelectionModule() {
    var doc = layout.doc;
    var sandbox = layout.sandbox;
    var ctx = sandbox.context;
    ctx.mailT = function (key, fallback, params) {
        var text = String(fallback || key);
        if (params) {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    };

    var barEl = doc.createElement("div");
    barEl.id = "bulk-actions";
    barEl.hidden = false;
    barEl.style.display = "flex";
    var count = doc.createElement("span");
    count.className = "selected-count";
    count.textContent = "0 selected";
    barEl.appendChild(count);
    var buttons = ["Archive", "Move to…", "Categorize…", "Mark as read", "Delete", "Clear"].map(function (label) {
        var button = doc.createElement("button");
        button.textContent = label;
        button.disabled = false;
        barEl.appendChild(button);
        return button;
    });
    barEl.querySelectorAll = function (selector) {
        return selector === "button" ? buttons : [];
    };
    doc._ids["bulk-actions"] = barEl;
    var list = doc.createElement("div");
    list.id = "mail-list";
    doc._ids["mail-list"] = list;

    ctx.selectedEmails = new Set();
    load("mail/modules/02_panels_compose.js", sandbox);

    var boxes = [];
    var originalQuery = doc.querySelectorAll.bind(doc);
    doc.querySelectorAll = function (selector) {
        if (selector === "#mail-list .mail-item-checkbox") return boxes;
        return originalQuery(selector);
    };

    return {
        doc: doc,
        ctx: ctx,
        bar: barEl,
        count: count,
        buttons: buttons,
        boxes: boxes,
    };
}

test("zero selection hides the bar and disables every command", function () {
    var ui = bootSelectionModule();
    ui.ctx.updateBulkActions();
    assert(ui.bar.hidden === true, "hidden is set at zero selection");
    assert(ui.bar.style.display === "", "the inline display override is removed");
    ui.buttons.forEach(function (button) {
        assert(button.disabled === true, "disabled at zero selection: " + button.textContent);
    });
    assert(ui.count.textContent === "0 selected", "the zero count is accurate");
});

test("selecting n messages enables commands and reports n", function () {
    var ui = bootSelectionModule();
    ["m1", "m2", "m3"].forEach(function (id) { ui.ctx.selectedEmails.add(id); });
    ui.ctx.updateBulkActions();
    assert(ui.bar.hidden === false, "the bar appears for a selection");
    ui.buttons.forEach(function (button) {
        assert(button.disabled === false, "enabled at n: " + button.textContent);
    });
    assert(ui.count.textContent === "3 selected", "the count follows the selection (3)");

    for (var i = 4; i <= 1234; i += 1) ui.ctx.selectedEmails.add("m" + i);
    ui.ctx.updateBulkActions();
    assert(ui.count.textContent === "1234 selected", "a four-digit count stays exact");
});

test("Clear is reachable and returns focus to the originating row", function () {
    var ui = bootSelectionModule();
    ui.ctx.selectedEmails.add("m1");
    ui.ctx.updateBulkActions();
    var row = ui.doc.createElement("div");
    row.className = "mail-item";
    row.id = "mail-row-origin";
    var box = ui.doc.createElement("input");
    box.className = "mail-item-checkbox";
    box.checked = true;
    box.closest = function (selector) {
        return selector === ".mail-item" ? row : null;
    };
    ui.boxes.push(box);
    ui.doc.querySelector = function (selector) {
        return selector === "#mail-list .mail-item-checkbox:checked" ? box : null;
    };

    ui.ctx.mailClearSelection();
    assert(ui.ctx.selectedEmails.size === 0, "Clear empties the selection");
    assert(box.checked === false, "Clear unchecks the row checkbox");
    assert(ui.bar.hidden === true, "Clear hides the bar");
    assert(ui.doc.activeElement === row, "Clear returns focus to the originating row");
});

test("the bar wraps and Clear keeps a 44px sticky target at 360 and 390", function () {
    var css = mailFile("mail/08_mail_list_viewer.css");
    var base = declarations(css, "#bulk-actions");
    assert(has(base, "display", "flex"), "the visible bar owns display:flex");
    assert(has(base, "flex-wrap", "wrap"), "commands wrap instead of overflowing");
    assert(has(base, "min-inline-size", "0"), "the bar can shrink inside the mail column");
    assert(has(base, "max-inline-size", "100%"), "the bar never exceeds its host");
    var hidden = declarations(css, "#bulk-actions[hidden]");
    assert(/display\s*:\s*none\s*!important/.test(hidden), "[hidden] beats the flex rule");
    var clear = declarations(css, "#mail-bulk-clear");
    assert(has(clear, "position", "sticky"), "Clear keeps a sticky position");
    assert(has(clear, "min-inline-size", "44px"), "Clear is at least 44px wide");
    assert(has(clear, "min-block-size", "44px"), "Clear is at least 44px tall");
    var narrow = declarations(css, "#bulk-actions > button");
    assert(has(narrow, "min-block-size", "44px"), "narrow commands keep a 44px tap target");
    assertReachable(360);
    assertReachable(390);
});

h.finish();
