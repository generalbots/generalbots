"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const dir = path.join(__dirname, "../calendar");
const source = name => fs.readFileSync(path.join(dir, name), "utf8");

function templateMarkup() {
    const slots = { calendarTplSlot1: {}, calendarTplSlot11: {} };
    vm.runInNewContext(source("calendar-templates.js"), {
        document: { getElementById: id => slots[id] || null },
    });
    return slots.calendarTplSlot11.outerHTML;
}

function elementMarkup(html, id) {
    const match = html.match(new RegExp('<([a-z0-9]+)([^>]*\\bid="' + id + '"[^>]*)>([\\s\\S]*?)<\\/\\1\\s*>', "i"));
    assert.ok(match, "missing " + id);
    return { attributes: match[2], text: match[3].trim() };
}

test("uninitialized main date header is neutral, not a fictitious month", () => {
    const title = elementMarkup(templateMarkup(), "current-period");
    assert.equal(title.text, "—");
    assert.match(title.attributes, /aria-live="polite"/);
});

test("uninitialized mini calendar date cannot be overwritten by a static locale key", () => {
    const title = elementMarkup(source("calendar.html"), "mini-cal-title");
    assert.equal(title.text, "—");
    assert.doesNotMatch(title.attributes, /data-i18n=/);
});

test("hidden day view starts with no fictitious date", () => {
    const markup = templateMarkup();
    assert.equal(elementMarkup(markup, "day-view-name").text, "—");
    assert.equal(elementMarkup(markup, "day-view-number").text, "—");
});

test("actual runtime renders selected month and week using the existing formatter", () => {
    const nodes = {
        "mini-cal-title": { textContent: "—" },
        "mini-cal-days": { innerHTML: "" },
        "current-period": { textContent: "—" },
    };
    const window = {};
    let locale = "en-US";
    vm.runInNewContext(source("calendar.js"), {
        window,
        document: { getElementById: id => nodes[id] || null },
        gbFormatDate: (date, options) => new Intl.DateTimeFormat(locale, options).format(date),
    });
    const cs = window.__calCS;
    cs.currentDate = cs.selectedDate = new Date(2031, 6, 8, 12);
    window.CalendarModule.refreshElements();
    cs.currentView = "month";
    window.CalendarModule.renderMiniCalendar();
    window.CalendarModule.renderCurrentView();
    const expected = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(cs.currentDate);
    assert.equal(nodes["mini-cal-title"].textContent, expected);
    assert.equal(nodes["current-period"].textContent, expected);
    locale = "pt-BR";
    window.CalendarModule.renderMiniCalendar();
    window.CalendarModule.renderCurrentView();
    const translated = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(cs.currentDate);
    assert.equal(nodes["mini-cal-title"].textContent, translated);
    assert.equal(nodes["current-period"].textContent, translated);
    cs.currentView = "week";
    window.CalendarModule.renderCurrentView();
    assert.match(nodes["current-period"].textContent, /2031/);
});
