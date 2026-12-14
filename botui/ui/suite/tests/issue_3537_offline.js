#!/usr/bin/env node
"use strict";
/*
 * #3537 — capture decisions and assign follow-ups inside the meeting.
 *
 * Checks the embedded .min-meeting fragment, the shared inline-form module,
 * the two hosts that load it, the styling and every locale catalog. A small
 * fetch/htmx sandbox then drives one decision save end to end.
 *
 * Run: node botui/ui/suite/tests/issue_3537_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.resolve(__dirname, "..");
const MEETING_ID = "9f1c2d3e-4a5b-4c6d-8e7f-0123456789ab";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
    "minutes-decision-label",
    "minutes-decision-placeholder",
    "minutes-decision-context",
    "minutes-decision-save",
    "minutes-followup-label",
    "minutes-followup-placeholder",
    "minutes-followup-owner",
    "minutes-followup-owner-placeholder",
    "minutes-followup-due",
    "minutes-followup-priority",
    "minutes-followup-save",
    "minutes-priority-low",
    "minutes-priority-medium",
    "minutes-priority-high",
    "minutes-priority-critical",
    "minutes-inline-saving",
    "minutes-inline-saved",
    "minutes-inline-error",
    "minutes-live-notes",
    "minutes-live-notes-placeholder",
    "minutes-to-decision",
    "minutes-to-followup",
    "minutes-draft-followups",
    "minutes-draft-followups-question",
    "minutes-followups-context",
    "minutes-notes-saved",
    "minutes-notes-storage",
    "minutes-select-line",
    "minutes-convert-unavailable",
    "minutes-converted-decision",
    "minutes-converted-followup",
    "minutes-chat-unavailable",
];

function repo(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function suite(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function flush() {
    return new Promise(function (resolve) { setImmediate(resolve); });
}
async function settle() {
    for (let i = 0; i < 8; i += 1) await flush();
}

function sandbox(response) {
    const calls = { fetch: [], htmx: [], listeners: {}, reset: 0, prevented: 0 };
    const status = {
        textContent: "",
        setAttribute: function (key, value) { this[key] = value; },
    };
    const button = { disabled: false };
    const meeting = {
        getAttribute: function (key) {
            return key === "data-meeting-id" ? MEETING_ID : null;
        },
    };
    const form = {
        elements: [
            { name: "meeting_id", value: MEETING_ID, type: "hidden", disabled: false },
            { name: "kind", value: "decision", type: "hidden", disabled: false },
            { name: "title", value: "Ship the release", type: "text", disabled: false },
        ],
        getAttribute: function (key) {
            return key === "data-minutes-endpoint" ? "/api/minutes/forms/document" : null;
        },
        querySelector: function (selector) {
            if (selector === ".min-inline-status") return status;
            if (selector === 'button[type="submit"]') return button;
            return null;
        },
        closest: function (selector) {
            if (selector === "[data-minutes-inline-form]") return form;
            return selector === ".min-meeting" ? meeting : null;
        },
        reset: function () { calls.reset += 1; },
    };
    const context = {
        console: { log: console.log, error: function () {} },
        Promise: Promise,
        JSON: JSON,
        Object: Object,
        Array: Array,
        String: String,
        Number: Number,
        Error: Error,
        encodeURIComponent: encodeURIComponent,
        decodeURIComponent: decodeURIComponent,
        localStorage: { getItem: function () { return null; } },
        gbT: function (key, fallback) { return fallback == null ? key : fallback; },
        document: {
            cookie: "csrf_token=test-csrf",
            addEventListener: function (type, handler) { calls.listeners[type] = handler; },
        },
        fetch: function (url, options) {
            calls.fetch.push({ url: url, options: options });
            return Promise.resolve({
                ok: response.ok,
                status: response.status,
                text: function () { return Promise.resolve(response.body); },
            });
        },
        htmx: {
            ajax: function (method, url, options) {
                calls.htmx.push({ method: method, url: url, options: options });
            },
        },
    };
    context.window = context;
    vm.createContext(context);
    vm.runInContext(suite("minutes/minutes-inline.js"), context, {
        filename: "minutes/minutes-inline.js",
    });
    return { context: context, calls: calls, form: form, status: status, button: button };
}

function notesSandbox() {
    const calls = { listeners: {}, stored: [], events: [], prevented: 0 };
    const notes = {
        value: "",
        selectionStart: 0,
        selectionEnd: 0,
        addEventListener: function () {},
    };
    const status = { textContent: "" };
    const title = {
        value: "",
        focused: false,
        dispatchEvent: function (event) { calls.events.push(event.type); },
        focus: function () { this.focused = true; },
    };
    const form = {
        querySelector: function (selector) {
            return selector === 'input[name="title"]' ? title : null;
        },
    };
    const meeting = {
        querySelector: function (selector) {
            return selector === 'form[data-minutes-endpoint="/api/minutes/forms/document"]'
                ? form
                : null;
        },
    };
    const box = {
        dataset: {},
        getAttribute: function () { return MEETING_ID; },
        querySelector: function (selector) {
            if (selector === "[data-minutes-notes-text]") return notes;
            if (selector === "[data-minutes-notes-status]") return status;
            return null;
        },
        closest: function (selector) {
            if (selector === "[data-minutes-notes]") return box;
            return selector === ".min-meeting" ? meeting : null;
        },
    };
    const target = {
        closest: function (selector) {
            if (selector === "[data-minutes-notes]") return box;
            if (selector === "[data-minutes-to-decision]") return {};
            return null;
        },
    };
    const context = {
        console: { log: console.log, error: function () {} },
        Object: Object,
        Array: Array,
        String: String,
        Promise: Promise,
        localStorage: {
            getItem: function () { return null; },
            setItem: function (key, value) { calls.stored.push({ key: key, value: value }); },
        },
        gbT: function (key, fallback) { return fallback == null ? key : fallback; },
        Event: function (type, init) {
            this.type = type;
            this.bubbles = Boolean(init && init.bubbles);
        },
        document: {
            readyState: "complete",
            addEventListener: function (type, handler) { calls.listeners[type] = handler; },
            querySelectorAll: function (selector) {
                return selector === "[data-minutes-notes]" ? [box] : [];
            },
        },
    };
    context.window = context;
    vm.createContext(context);
    vm.runInContext(suite("minutes/minutes-inline.js"), context, {
        filename: "minutes/minutes-inline.js",
    });
    return { context: context, calls: calls, notes: notes, status: status, title: title, box: box, target: target };
}

async function saveDecision(response) {
    const box = sandbox(response);
    assert(typeof box.context.minutesInlineSubmit === "function", "submit handler exposed");
    assert(typeof box.calls.listeners.submit === "function", "submit is delegated on document");
    box.calls.listeners.submit({
        target: box.form,
        preventDefault: function () { box.calls.prevented += 1; },
    });
    await settle();
    return box;
}

async function main() {
    const fragment = repo("botserver/crates/botuifragments/src/ui_fragments/minutes_meeting.rs");
    assert(fragment.includes('data-minutes-endpoint="/api/minutes/forms/document"'),
        "the meeting captures a decision through the documents form");
    assert(fragment.includes('data-minutes-endpoint="/api/minutes/forms/action"'),
        "the meeting assigns a follow-up through the actions form");
    assert(fragment.includes('name="meeting_id" value="{id}"'),
        "both inline forms stay bound to the open meeting");
    assert(fragment.includes('name="kind" value="decision"'),
        "a captured decision is stored as a decision document");
    assert(fragment.includes('name="owner"'), "a follow-up names its owner");
    assert(fragment.includes('name="due"'), "a follow-up names its due date");
    assert(fragment.includes('name="priority"'), "a follow-up carries its priority");
    assert(fragment.includes('class="min-inline-status" role="status" aria-live="polite"'),
        "save feedback is an announced status region");
    assert(fragment.includes('data-i18n="minutes-decision-save"'), "decision action is localized");
    assert(fragment.includes('data-i18n="minutes-followup-save"'), "follow-up action is localized");
    assert(fragment.includes("data-minutes-notes"), "the meeting keeps live notes");
    assert(fragment.includes("data-minutes-to-decision"), "a selected note line becomes a decision");
    assert(fragment.includes("data-minutes-to-followup"), "a selected note line becomes a follow-up");
    assert(fragment.includes("data-minutes-ask"), "the notes can ask Chat for a follow-up draft");
    assert(fragment.includes("data-minutes-notes-status"), "notes report their state");

    assert(suite("minutes/minutes.html").includes("/suite/minutes/minutes-inline.js"),
        "the Minutes app loads the inline form module");
    assert(suite("meet/meet.html").includes("/suite/minutes/minutes-inline.js"),
        "Meet loads the same inline form module");

    const inline = suite("minutes/minutes-inline.js");
    assert(inline.includes('credentials: "same-origin"'), "saves use the cookie session");
    assert(inline.includes('headers["X-CSRF-Token"] = csrf'), "state changes carry CSRF");
    assert(inline.includes("/suite/minutes/fragments/meeting/"),
        "only the edited meeting fragment is reloaded");
    assert(inline.includes('swap: "outerHTML"'), "the meeting panel is replaced in place");
    assert(inline.includes('data-minutes-inline-form"') || inline.includes("SELECTOR ="),
        "one delegated handler serves both inline forms");
    assert(inline.includes("gb-minutes-draft:"), "live notes keep a per-meeting local draft");
    assert(inline.includes("GBEntityChat"), "the notes can hand a selection to Chat");
    assert(inline.includes("minutesInlineSubmit"), "the save handler is exposed for the test");

    const css = suite("minutes/minutes.css");
    assert(css.includes(".min-inline-form{"), "inline forms are styled");
    assert(css.includes(".min-inline-row"), "inline form rows are styled");
    assert(css.includes('.min-inline-status[data-state="err"]'), "save errors are styled");
    assert(css.includes(".min-live-notes"), "live notes are styled");

    for (const locale of LOCALES) {
        const catalog = repo(`botlib/locales/${locale}/suite-apps-extra.ftl`);
        for (const key of KEYS) {
            assert(catalog.includes(`${key} =`), `${locale} carries ${key}`);
        }
    }

    const saved = await saveDecision({ ok: true, status: 200, body: '{"ok":true}' });
    assert(saved.calls.prevented === 1, "the inline form never navigates");
    assert(saved.calls.fetch.length === 1, "one save request");
    assert(saved.calls.fetch[0].url === "/api/minutes/forms/document", "saves to the documents API");
    assert(saved.calls.fetch[0].options.method === "POST", "saves with POST");
    assert(saved.calls.fetch[0].options.credentials === "same-origin", "saves with the cookie session");
    assert(saved.calls.fetch[0].options.headers["X-CSRF-Token"] === "test-csrf",
        "saves carry the CSRF token");
    const body = JSON.parse(saved.calls.fetch[0].options.body);
    assert(body.meeting_id === MEETING_ID, "the save keeps the meeting id");
    assert(body.kind === "decision", "the save keeps the decision kind");
    assert(body.title === "Ship the release", "the save carries the decision text");
    assert(saved.status["data-state"] === "ok", "success is announced");
    assert(saved.calls.reset === 1, "the form is cleared after saving");
    assert(saved.calls.htmx.length === 1, "the edited meeting is reloaded");
    assert(saved.calls.htmx[0].method === "GET", "the reload is a GET");
    assert(saved.calls.htmx[0].url === "/suite/minutes/fragments/meeting/" + MEETING_ID,
        "the reload targets the same meeting");
    assert(saved.calls.htmx[0].options.swap === "outerHTML", "the panel is swapped in place");

    const failed = await saveDecision({ ok: false, status: 422, body: '{"error":"invalid"}' });
    assert(failed.status["data-state"] === "err", "a rejected save is announced");
    assert(failed.button.disabled === false, "a rejected save re-enables the action");
    assert(failed.calls.htmx.length === 0, "a rejected save does not reload the meeting");

    const notes = notesSandbox();
    assert(typeof notes.calls.listeners.click === "function", "notes clicks are delegated");
    notes.notes.value = "Adopt the Q3 budget\nShip the release";
    notes.notes.selectionStart = 0;
    notes.notes.selectionEnd = "Adopt the Q3 budget".length;
    notes.calls.listeners.click({
        target: notes.target,
        preventDefault: function () { notes.calls.prevented += 1; },
    });
    assert(notes.calls.prevented === 1, "converting a selection never follows a link");
    assert(notes.title.value === "Adopt the Q3 budget", "the selected line fills the decision form");
    assert(notes.title.focused === true, "the decision title takes focus");
    assert(notes.calls.events.indexOf("input") !== -1, "the filled title notifies the form");
    assert(notes.status.textContent.indexOf("Selection copied") === 0,
        "the notes explain where the selection went");

    console.log("issue_3537_offline: all checks passed");
}

main().catch(function (error) {
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
