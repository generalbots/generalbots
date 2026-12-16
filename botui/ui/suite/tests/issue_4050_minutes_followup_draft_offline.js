#!/usr/bin/env node
"use strict";
/*
 * #4050 — turning a live note into a follow-up must not overwrite a pending draft.
 *
 * The fixture states mirror the live notes and follow-up form fields rendered by
 * the .min-meeting fragment. Converting is driven through the same delegated
 * click handler the browser uses; no server, browser or network is involved.
 *
 * Run: node botui/ui/suite/tests/issue_4050_minutes_followup_draft_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.resolve(__dirname, "..");
const MEETING_A = "9f1c2d3e-4a5b-4c6d-8e7f-0123456789ab";
const MEETING_B = "1a2b3c4d-5e6f-4a7b-8c9d-0a1b2c3d4e5f";
const MEETING_C = "aaaabbbb-cccc-4ddd-8eee-ffff00001111";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS = [
    "minutes-convert-replace-confirm",
    "minutes-convert-kept",
    "minutes-convert-replaced",
    "minutes-convert-undone",
    "minutes-convert-undo",
];
const FOLLOWUP = "[data-minutes-to-followup]";
const DECISION = "[data-minutes-to-decision]";
const UNDO = "[data-minutes-undo]";

function repo(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function suite(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function field(name, value) {
    return {
        name: name,
        value: value == null ? "" : String(value),
        focused: false,
        events: [],
        focus: function () { this.focused = true; },
        dispatchEvent: function (event) { this.events.push(event.type); },
    };
}
function prioritySelect(value) {
    const option = { value: "medium" };
    const select = field("priority", value || "medium");
    select.querySelector = function (selector) {
        return selector === "option[selected]" ? option : null;
    };
    return select;
}
function form(meetingId, kind, state) {
    state = state || {};
    const fields = {
        meetingId: field("meeting_id", meetingId),
        title: field("title", state.title),
        owner: field("owner", state.owner),
        due: field("due", state.due),
        priority: prioritySelect(state.priority),
        content: field("content", state.content),
    };
    const endpoint = kind === "followup"
        ? "/api/minutes/forms/action"
        : "/api/minutes/forms/document";
    return {
        fields: fields,
        getAttribute: function (key) {
            return key === "data-minutes-endpoint" ? endpoint : null;
        },
        querySelector: function (selector) {
            if (selector === 'input[name="meeting_id"]') return fields.meetingId;
            if (selector === 'input[name="title"]') return fields.title;
            if (selector === 'input[name="owner"]') return fields.owner;
            if (selector === 'input[name="due"]') return fields.due;
            if (selector === 'select[name="priority"]') return fields.priority;
            if (selector === 'textarea[name="content"]') return fields.content;
            return null;
        },
    };
}
function status() {
    const node = {
        _text: "",
        children: [],
        setAttribute: function () {},
        appendChild: function (child) {
            child.parentNode = node;
            node.children.push(child);
            return child;
        },
        removeChild: function (child) {
            const at = node.children.indexOf(child);
            if (at >= 0) node.children.splice(at, 1);
            child.parentNode = null;
        },
        querySelector: function (selector) {
            if (selector === UNDO) return node.children[0] || null;
            return null;
        },
    };
    Object.defineProperty(node, "textContent", {
        get: function () { return node._text; },
        set: function (value) {
            node._text = String(value);
            node.children.length = 0;
        },
    });
    return node;
}
function fixture(meetingId, kind, state) {
    const theForm = form(meetingId, kind, state);
    const notes = {
        value: "",
        selectionStart: 0,
        selectionEnd: 0,
        addEventListener: function () {},
    };
    const statusNode = status();
    const meeting = {
        querySelector: function (selector) {
            const followup = 'form[data-minutes-endpoint="/api/minutes/forms/action"]';
            const decision = 'form[data-minutes-endpoint="/api/minutes/forms/document"]';
            if (selector === followup && kind === "followup") return theForm;
            if (selector === decision && kind === "decision") return theForm;
            return null;
        },
    };
    const box = {
        dataset: {},
        getAttribute: function (key) {
            return key === "data-meeting-id" ? meetingId : null;
        },
        querySelector: function (selector) {
            if (selector === "[data-minutes-notes-text]") return notes;
            if (selector === "[data-minutes-notes-status]") return statusNode;
            if (selector === UNDO) return statusNode.children[0] || null;
            return null;
        },
        closest: function (selector) {
            if (selector === "[data-minutes-notes]") return box;
            if (selector === ".min-meeting") return meeting;
            return null;
        },
    };
    return { meetingId: meetingId, kind: kind, form: theForm, notes: notes, status: statusNode, box: box };
}
function target(scenario, selector) {
    return {
        closest: function (candidate) {
            if (candidate === "[data-minutes-notes]") return scenario.box;
            if (candidate === selector) return {};
            return null;
        },
    };
}
function context(confirmResult) {
    const calls = { click: null, confirm: [], confirmResult: confirmResult, fetch: [] };
    const doc = {
        cookie: "",
        readyState: "complete",
        addEventListener: function (type, handler) { calls[type] = handler; },
        querySelectorAll: function () { return []; },
        createElement: function (tag) {
            assert.strictEqual(tag, "button", "only the undo button is created");
            return {
                type: "",
                className: "",
                attributes: {},
                textContent: "",
                parentNode: null,
                setAttribute: function (key, value) { this.attributes[key] = String(value); },
            };
        },
    };
    const sandbox = {
        console: { log: console.log, error: function () {} },
        Promise: Promise,
        Object: Object,
        Array: Array,
        String: String,
        Number: Number,
        Boolean: Boolean,
        JSON: JSON,
        document: doc,
        localStorage: { getItem: function () { return null; }, setItem: function () {} },
        gbT: function (key, fallback) { return fallback == null ? key : fallback; },
        GBModal: {
            confirm: function (message, onYes, onNo) {
                calls.confirm.push(message);
                if (calls.confirmResult) onYes();
                else onNo();
            },
        },
        fetch: function () { calls.fetch.push(arguments); return Promise.resolve({ ok: true }); },
        Event: function (type, init) { this.type = type; this.bubbles = Boolean(init && init.bubbles); },
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(suite("minutes/minutes-inline.js"), sandbox, {
        filename: "minutes/minutes-inline.js",
    });
    return calls;
}
function click(calls, scenario, selector) {
    let prevented = 0;
    calls.click({
        target: target(scenario, selector),
        preventDefault: function () { prevented += 1; },
    });
    assert.strictEqual(prevented, 1, "converting never follows the link");
}
function select(scenario, value, start, end) {
    scenario.notes.value = value;
    scenario.notes.selectionStart = start;
    scenario.notes.selectionEnd = end == null ? start : end;
}
function assertKept(scenario) {
    assert.strictEqual(scenario.form.fields.title.value, "Send report");
    assert.strictEqual(scenario.form.fields.owner.value, "Alice");
    assert.strictEqual(scenario.form.fields.due.value, "2026-10-15");
    assert.strictEqual(scenario.form.fields.priority.value, "high");
    assert.strictEqual(scenario.form.fields.meetingId.value, scenario.meetingId);
}
function populated(state) {
    return Object.assign({ title: "Send report", owner: "Alice", due: "2026-10-15", priority: "high" }, state);
}

function staticChecks() {
    const fragment = repo("botserver/crates/botuifragments/src/ui_fragments/minutes_meeting.rs");
    assert(fragment.includes('form[data-minutes-endpoint="/api/minutes/forms/action"]') ||
        fragment.includes('data-minutes-endpoint="/api/minutes/forms/action"'),
        "the follow-up form is the conversion target");
    assert(fragment.includes('name="owner"'), "the follow-up form carries an owner");
    assert(fragment.includes('name="due"'), "the follow-up form carries a due date");
    assert(fragment.includes('value="medium" selected'), "the follow-up form declares its priority default");
    assert(fragment.includes("data-minutes-to-followup"), "live notes expose the conversion action");

    const inline = suite("minutes/minutes-inline.js");
    for (const helper of ["readDraft", "hasMeaningfulEdits", "applyDraft", "restoreDraft", "undoConversion"]) {
        assert(inline.includes("function " + helper), "the conversion owns " + helper);
    }
    assert(inline.includes("GBModal.confirm"), "replacement needs an explicit decision");
    assert(inline.includes("__minutesUndo"), "the before-state is remembered for undo");

    for (const locale of LOCALES) {
        const catalog = repo(`botlib/locales/${locale}/suite-apps-extra.ftl`);
        for (const key of NEW_KEYS) {
            assert(catalog.includes(`\n${key} =`), `${locale} carries ${key}`);
            assert.strictEqual(catalog.split(`\n${key} =`).length - 1, 1,
                `${locale} carries ${key} once`);
        }
    }
}

function blankConversion() {
    const scenario = fixture(MEETING_A, "followup");
    select(scenario, "Book next meeting");
    const calls = context(false);
    click(calls, scenario, FOLLOWUP);
    assert.strictEqual(calls.confirm.length, 0, "a blank form converts in one action");
    assert.strictEqual(scenario.form.fields.title.value, "Book next meeting", "the selection becomes the title");
    assert.strictEqual(scenario.form.fields.owner.value, "", "the owner stays empty");
    assert.strictEqual(scenario.form.fields.due.value, "", "the due date stays unset");
    assert.strictEqual(scenario.form.fields.priority.value, "medium", "the priority uses the form default");
    assert.strictEqual(scenario.form.fields.meetingId.value, MEETING_A, "the meeting id is preserved");
    assert.strictEqual(scenario.form.fields.title.focused, true, "the title takes focus");
    assert(scenario.form.fields.title.events.includes("input"), "the filled title notifies the form");
    assert.strictEqual(scenario.status.textContent.indexOf("Selection copied"), 0,
        "the notes explain where the selection went");
    assert.strictEqual(scenario.status.children.length, 0, "a blank conversion has nothing to undo");
    assert.strictEqual(calls.fetch.length, 0, "no request is sent before submission");
}

function cancelKeepsDraft() {
    const scenario = fixture(MEETING_A, "followup", populated());
    select(scenario, "Book next meeting");
    const calls = context(false);
    click(calls, scenario, FOLLOWUP);
    assert.strictEqual(calls.confirm.length, 1, "a pending draft asks before replacing");
    assert(calls.confirm[0].includes("already has a draft"), "the question names the draft");
    assertKept(scenario);
    assert.strictEqual(scenario.form.fields.title.events.length, 0, "cancel touches no field");
    assert.strictEqual(scenario.form.fields.title.focused, false, "cancel keeps the original focus");
    assert.strictEqual(scenario.status.textContent.indexOf("Draft kept"), 0, "cancel is announced");
    assert.strictEqual(scenario.status.children.length, 0, "cancel offers no undo");
    assert.strictEqual(calls.fetch.length, 0, "cancel sends no request");
}

function replaceAndUndo() {
    const scenario = fixture(MEETING_A, "followup", populated());
    select(scenario, "Book next meeting");
    const calls = context(true);
    click(calls, scenario, FOLLOWUP);
    assert.strictEqual(calls.confirm.length, 1, "replacement is explicit");
    assert.strictEqual(scenario.form.fields.title.value, "Book next meeting", "the new title is applied");
    assert.strictEqual(scenario.form.fields.owner.value, "", "replacement clears the owner");
    assert.strictEqual(scenario.form.fields.due.value, "", "replacement unsets the stale deadline");
    assert.strictEqual(scenario.form.fields.priority.value, "medium", "replacement resets the priority");
    assert.strictEqual(scenario.form.fields.meetingId.value, MEETING_A, "replacement keeps the meeting id");
    assert.strictEqual(scenario.status.textContent.indexOf("Draft replaced"), 0, "replacement is announced");
    assert.strictEqual(calls.fetch.length, 0, "replacement sends no request");
    assert.strictEqual(scenario.status.children.length, 1, "replacement offers undo");
    const undo = scenario.status.children[0];
    assert.strictEqual(undo.attributes["data-minutes-undo"], "followup", "undo knows the draft kind");
    assert.strictEqual(undo.attributes["data-i18n"], "minutes-convert-undo", "undo is localizable");
    assert.strictEqual(undo.textContent, "Undo", "undo carries its label");
    assert.strictEqual(undo.type, "button", "undo never submits the form");

    calls.click({
        target: {
            closest: function (selector) {
                if (selector === "[data-minutes-notes]") return scenario.box;
                if (selector === UNDO) return undo;
                return null;
            },
        },
        preventDefault: function () {},
    });
    assertKept(scenario);
    assert.strictEqual(scenario.status.textContent.indexOf("Previous draft restored"), 0,
        "undo is announced");
    assert.strictEqual(scenario.status.children.length, 0, "undo removes its own button");
    assert.strictEqual(scenario.form.fields.title.focused, true, "undo returns focus to the title");
}

function decisionGuard() {
    const cancelled = fixture(MEETING_A, "decision", { content: "Existing context" });
    select(cancelled, "Adopt the Q3 budget");
    const calls = context(false);
    click(calls, cancelled, DECISION);
    assert.strictEqual(calls.confirm.length, 1, "a described decision draft is guarded too");
    assert.strictEqual(cancelled.form.fields.title.value, "", "cancel leaves the decision title");
    assert.strictEqual(cancelled.form.fields.content.value, "Existing context", "cancel leaves the description");

    const replaced = fixture(MEETING_A, "decision", { content: "Existing context" });
    select(replaced, "Adopt the Q3 budget");
    const confirmCalls = context(true);
    click(confirmCalls, replaced, DECISION);
    assert.strictEqual(replaced.form.fields.title.value, "Adopt the Q3 budget", "the new decision title");
    assert.strictEqual(replaced.form.fields.content.value, "", "replacement clears the stale description");
    assert.strictEqual(replaced.status.children.length, 1, "the decision replacement can be undone");
}

function twoMeetings() {
    const first = fixture(MEETING_A, "followup");
    const second = fixture(MEETING_B, "followup", populated({ title: "Other task", owner: "Bob", due: "2026-11-01", priority: "low" }));
    select(first, "Book next meeting");
    select(second, "Second selection");
    const calls = context(false);
    click(calls, first, FOLLOWUP);
    assert.strictEqual(first.form.fields.title.value, "Book next meeting", "meeting A converts");
    assert.strictEqual(calls.confirm.length, 0, "meeting A was blank");
    assert.strictEqual(second.form.fields.title.value, "Other task", "meeting B keeps its title");
    assert.strictEqual(second.form.fields.owner.value, "Bob", "meeting B keeps its owner");
    assert.strictEqual(second.form.fields.due.value, "2026-11-01", "meeting B keeps its deadline");
    assert.strictEqual(second.form.fields.priority.value, "low", "meeting B keeps its priority");
    assert.strictEqual(second.form.fields.meetingId.value, MEETING_B, "meeting B keeps its id");
    assert.strictEqual(second.form.fields.title.events.length, 0, "meeting B is not touched");

    click(calls, second, FOLLOWUP);
    assert.strictEqual(calls.confirm.length, 1, "meeting B asks about its own draft");
    assert.strictEqual(second.form.fields.title.value, "Other task", "meeting B keeps its title on cancel");
    assert.strictEqual(first.form.fields.title.value, "Book next meeting", "meeting A is unchanged");
}

function mismatchedMeeting() {
    const scenario = fixture(MEETING_C, "followup");
    scenario.form.fields.meetingId.value = MEETING_B;
    select(scenario, "Wrong meeting");
    const calls = context(true);
    click(calls, scenario, FOLLOWUP);
    assert.strictEqual(calls.confirm.length, 0, "a mismatched form is never replaced");
    assert.strictEqual(scenario.form.fields.title.value, "", "the wrong form keeps its title");
    assert(scenario.status.textContent.includes("not available"),
        "a mismatched form is reported as unavailable");
}

function multilineAndKeyboardSelection() {
    const notes = "Adopt the Q3 budget\nShip the release\nBook next meeting";
    const start = notes.indexOf("Ship the release");
    const end = notes.indexOf("Book next meeting") + "Book next meeting".length;

    const multiline = fixture(MEETING_A, "followup");
    select(multiline, notes, start, end);
    const calls = context(false);
    click(calls, multiline, FOLLOWUP);
    assert.strictEqual(multiline.form.fields.title.value, "Ship the release\nBook next meeting",
        "a multiline selection is kept as one title");
    assert.strictEqual(calls.confirm.length, 0, "a blank form still converts");

    const keyboard = fixture(MEETING_A, "followup");
    const caret = notes.indexOf("release");
    select(keyboard, notes, caret, caret);
    const secondCalls = context(false);
    click(secondCalls, keyboard, FOLLOWUP);
    assert.strictEqual(keyboard.form.fields.title.value, "Ship the release",
        "a collapsed keyboard caret picks the line under it");
    assert.strictEqual(secondCalls.confirm.length, 0, "a blank form needs no decision");
}

function main() {
    staticChecks();
    blankConversion();
    cancelKeepsDraft();
    replaceAndUndo();
    decisionGuard();
    twoMeetings();
    mismatchedMeeting();
    multilineAndKeyboardSelection();
    console.log("issue_4050_minutes_followup_draft_offline: all checks passed");
}

main();
