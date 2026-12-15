#!/usr/bin/env node
"use strict";

/*
 * #3799 — Slides delete task. Runs the shipped Office task shell and the
 * Slides delete module against the mini-DOM: the dialog names the deck, states
 * that the slides go with it, uses an explicit destructive verb, starts on
 * Cancel, returns false on Cancel/Escape without calling the API, deletes once
 * on confirm, keeps the dialog open with a plain message when the request
 * fails, blocks duplicate tasks, and renders 44 px actions with the phone
 * bottom-sheet layout. No browser, server, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3799_slides_delete_confirm_offline.js
 */

const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const STYLE = "botui/ui/suite/js/office-task-dialog-style.js";
const FIELDS = "botui/ui/suite/js/office-task-dialog-fields.js";
const CORE = "botui/ui/suite/js/office-task-dialog.js";
const DELETE = "botui/ui/suite/slides/modules/04a_delete_presentation.js";

let passed = 0;
let failed = 0;

function record(label, success, detail) {
    if (success) {
        passed += 1;
        console.log("PASS " + label);
    } else {
        failed += 1;
        console.error("FAIL " + label + (detail ? " — " + detail : ""));
    }
}

async function step(label, fn) {
    try {
        await fn();
        record(label, true);
    } catch (error) {
        record(label, false, error && (error.message || String(error)));
    }
}

function read(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function tick() {
    return new Promise((resolve) => setTimeout(resolve, 0));
}

async function settle(rounds) {
    for (let i = 0; i < (rounds || 8); i += 1) await tick();
}

function memoryStorage() {
    const map = new Map();
    return {
        getItem(key) { return map.has(String(key)) ? String(map.get(key)) : null; },
        setItem(key, value) { map.set(String(key), String(value)); },
        removeItem(key) { map.delete(String(key)); },
        clear() { map.clear(); },
    };
}

function makeElement(doc, tag, id, parent) {
    const node = doc.createElement(tag || "div");
    if (id) node.id = id;
    (parent || doc.body).appendChild(node);
    return node;
}

function keyEvent(target, key) {
    const event = {
        type: "keydown",
        key: key,
        target: target,
        defaultPrevented: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() {},
    };
    target.dispatchEvent(event);
    return event;
}

function boot(fetchImpl) {
    const doc = createDocument();
    const sandbox = {
        console,
        JSON,
        Date,
        Math,
        Object,
        Array,
        String,
        Number,
        Boolean,
        Error,
        RegExp,
        Promise,
        Map,
        Set,
        parseInt,
        isNaN,
        setTimeout,
        clearTimeout,
        document: doc,
        localStorage: memoryStorage(),
        sessionStorage: memoryStorage(),
        navigator: { language: "en" },
        gbT(key, fallback, params) {
            let text = String(fallback == null ? key : fallback);
            if (params && typeof params === "object") {
                Object.keys(params).forEach((name) => {
                    text = text.split("{" + name + "}").join(String(params[name]));
                });
            }
            return text;
        },
        gbLogError() {},
        CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.removeEventListener = function () {};
    sandbox.dispatchEvent = function () {};
    vm.createContext(sandbox);

    const trigger = makeElement(doc, "button", "deck-delete-button");
    trigger.textContent = "Delete";
    trigger.focus();

    const card = makeElement(doc, "div");
    card.setAttribute("data-slides-deck-id", "deck-1");
    const cardName = makeElement(doc, "div", null, card);
    cardName.textContent = "Quarterly Review";
    makeElement(doc, "button", "card-delete", card).textContent = "Delete";

    const list = makeElement(doc, "div", "sidebar-files");
    const status = makeElement(doc, "div", "saveStatus");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.hidden = true;

    sandbox.__SLIDES_PRESENTATION_ID = "deck-1";
    sandbox.getSlidesPresentationId = function () { return "deck-1"; };
    sandbox.GBSidebarConvos = { authHeaders() { return { Authorization: "Bearer test" }; } };

    const requests = [];
    const ajax = [];
    sandbox.fetch = function (url, options) {
        requests.push({ url, options });
        return fetchImpl(url, options);
    };
    sandbox.htmx = {
        ajax(method, url, options) {
            ajax.push({ method, url, options });
        },
    };

    let genericCalls = 0;
    sandbox.GBModal = {
        confirm() { genericCalls += 1; return Promise.resolve(false); },
    };

    vm.runInContext(read(STYLE), sandbox, { filename: path.basename(STYLE) });
    vm.runInContext(read(FIELDS), sandbox, { filename: path.basename(FIELDS) });
    vm.runInContext(read(CORE), sandbox, { filename: path.basename(CORE) });
    vm.runInContext(read(DELETE), sandbox, { filename: path.basename(DELETE) });

    return {
        sandbox,
        doc,
        trigger,
        card,
        list,
        status,
        requests,
        ajax,
        genericCalls: () => genericCalls,
    };
}

function dialogOf(doc) {
    return doc.querySelector("dialog.office-task");
}

function textOf(doc, id) {
    const node = doc.getElementById(id);
    return node ? node.textContent : "";
}

function okResponse() {
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ success: true }) });
}

(async function main() {
    await step("the delete task names the deck, its slides and starts on Cancel", async () => {
        const env = boot(okResponse);
        const pending = env.sandbox.deletePresentation("deck-1");
        await settle();
        const dlg = dialogOf(env.doc);
        assert(dlg, "Slides did not open the task dialog");
        assert.equal(dlg.getAttribute("role"), "dialog");
        assert.equal(dlg.getAttribute("aria-modal"), "true");
        assert.equal(textOf(env.doc, dlg.getAttribute("aria-labelledby")), "Delete presentation?");
        const description = textOf(env.doc, dlg.getAttribute("aria-describedby"));
        assert(description.indexOf("Quarterly Review") >= 0, "the deck name must be visible");
        assert(description.indexOf("all its slides") >= 0, "the consequence must be stated");
        assert(description.indexOf("cannot be undone") >= 0);
        const primary = dlg.querySelector(".office-task__primary");
        const cancel = dlg.querySelector(".office-task__cancel");
        assert.equal(primary.textContent, "Delete presentation");
        assert(primary.classList.contains("office-task__primary--danger"));
        assert.equal(cancel.textContent, "Keep presentation");
        assert.equal(env.doc.activeElement, cancel, "a destructive task must start on Cancel");
        cancel.click();
        assert.equal(await pending, false);
        assert.equal(dialogOf(env.doc), null);
        assert.equal(env.requests.length, 0, "Cancel must never call the delete API");
        assert.equal(env.genericCalls(), 0, "the generic GBModal confirm must not be used");
        assert.equal(env.doc.activeElement, env.trigger, "focus must return to the trigger");
    });

    await step("Escape dismisses without deleting", async () => {
        const env = boot(okResponse);
        env.trigger.focus();
        const pending = env.sandbox.deletePresentation("deck-1");
        await settle();
        keyEvent(dialogOf(env.doc), "Escape");
        await settle();
        assert.equal(await pending, false);
        assert.equal(dialogOf(env.doc), null);
        assert.equal(env.requests.length, 0);
        assert.equal(env.doc.activeElement, env.trigger);
    });

    await step("confirm deletes once, refreshes the rail and announces success", async () => {
        let release = null;
        const env = boot(() => new Promise((resolve) => {
            release = () => resolve({ ok: true, status: 200, json: () => Promise.resolve({ success: true }) });
        }));
        const pending = env.sandbox.deletePresentation("deck-1");
        await settle();
        const dlg = dialogOf(env.doc);
        const primary = dlg.querySelector(".office-task__primary");
        primary.click();
        primary.click();
        await settle();
        assert.equal(env.requests.length, 1, "duplicate submit must be ignored");
        assert.equal(dlg.getAttribute("aria-busy"), "true");
        assert.equal(primary.disabled, true);
        assert.equal(primary.textContent, "Working…");
        assert.equal(env.requests[0].url, "/api/slides/delete");
        assert.equal(env.requests[0].options.method, "POST");
        assert.equal(JSON.parse(env.requests[0].options.body).id, "deck-1");
        assert.equal(env.requests[0].options.headers.Authorization, "Bearer test");
        release();
        assert.equal(await pending, true);
        assert.equal(dialogOf(env.doc), null);
        assert.equal(env.ajax.length, 1);
        assert.equal(env.ajax[0].url, "/suite/slides/fragments/presentation-list");
        assert.equal(env.ajax[0].options.target, env.list);
        assert.equal(env.status.textContent, "Presentation deleted");
        assert.equal(env.status.hidden, false);
        assert.equal(env.sandbox.__SLIDES_PRESENTATION_ID, null);
        assert.equal(env.genericCalls(), 0);
    });

    await step("a failed delete keeps the dialog and shows a plain message", async () => {
        const env = boot(() => Promise.resolve({ ok: false, status: 500, json: () => Promise.resolve({}) }));
        const pending = env.sandbox.deletePresentation("deck-1");
        await settle();
        const dlg = dialogOf(env.doc);
        const primary = dlg.querySelector(".office-task__primary");
        primary.click();
        await settle();
        assert(dialogOf(env.doc), "the dialog must stay open after a failure");
        const message = dlg.querySelector(".office-task__status");
        assert.equal(message.hidden, false);
        assert.equal(message.textContent, "The presentation could not be deleted. Please try again.");
        assert(message.textContent.indexOf("HTTP") === -1, "raw HTTP text must not surface");
        assert.equal(primary.disabled, false);
        assert.equal(primary.textContent, "Delete presentation");
        assert.equal(env.ajax.length, 0, "a failed delete must not refresh the rail");
        dlg.querySelector(".office-task__cancel").click();
        assert.equal(await pending, false);
        assert.equal(env.ajax.length, 0);
        assert.equal(env.status.hidden, true);
    });

    await step("two delete calls share one task dialog", async () => {
        const env = boot(okResponse);
        const first = env.sandbox.deletePresentation("deck-1");
        const second = env.sandbox.deletePresentation("deck-1");
        await settle();
        assert.equal(env.doc.querySelectorAll("dialog.office-task").length, 1);
        const firstDialog = dialogOf(env.doc);
        const primary = firstDialog.querySelector(".office-task__primary");
        primary.click();
        await settle();
        assert.equal(dialogOf(env.doc), null);
        assert.equal(env.requests.length, 1);
        assert.equal(await first, true);
        assert.equal(await second, true);
        assert.equal(env.genericCalls(), 0);
    });

    await step("the shell keeps 44 px actions and the phone bottom-sheet layout", async () => {
        const css = read(STYLE);
        assert(css.indexOf("min-block-size:44px") >= 0, "actions and fields need 44 px targets");
        assert(css.indexOf("min-inline-size:44px") >= 0);
        assert(css.indexOf("@media (max-width:480px)") >= 0, "the phone layout must be a bottom sheet");
        assert(css.indexOf("env(safe-area-inset-bottom)") >= 0, "the footer must clear the home indicator");
        assert(css.indexOf("overflow:auto") >= 0, "the body must scroll instead of the page");
        assert(!/[:;]\s*#[0-9a-fA-F]{3,8}\b/.test(css), "the shell must use identity tokens, not hex colours");
        const slides = read("botui/ui/suite/slides/slides.html");
        assert(slides.indexOf("office-task-dialog.js") >= 0, "Slides must load the shared task dialog");
        assert(slides.indexOf("04a_delete_presentation.js") >= 0, "Slides must load the delete task module");
        assert(slides.indexOf("04_events.js") < slides.indexOf("04a_delete_presentation.js"),
            "the delete module loads after the shared slide events");
    });

    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
})();
