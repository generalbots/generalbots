#!/usr/bin/env node
"use strict";

/*
 * #3799 — Docs link and image insertion were generic prompts: a bare URL
 * question and a fixed-width overlay with two unlabelled inputs. They are now
 * task dialogs with a named document, explicit fields, validation next to the
 * field, 44px controls and focus/Escape handling.
 *
 * Runs the shipped authoring modules against the shared mini-DOM:
 *   1. image dialog names the document, labels both fields, starts on the first
 *      field and refuses an empty address or alt text before inserting;
 *   2. a valid address inserts one <img> and saves once;
 *   3. Cancel and Escape insert nothing;
 *   4. link dialog seeds the selected text, refuses a scheme-less address and
 *      inserts an anchor with the typed label or the selected text;
 *   5. the shell style declares 44px controls and keeps one shared dialog;
 *   6. a page without the task shell still falls back to the explicit prompt.
 *
 * No browser, server, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3799_docs_insert_dialogs_offline.js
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
const AUTHORING_CSS = "botui/ui/suite/docs/modules/01a_authoring_css.js";
const AUTHORING = "botui/ui/suite/docs/modules/09_authoring.js";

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
    for (let i = 0; i < (rounds || 6); i += 1) await tick();
}

function boot() {
    const document = createDocument();
    const effects = { formats: [], saves: 0, prompts: 0, selected: "Quarterly results" };
    const selection = {
        rangeCount: 0,
        toString() { return effects.selected; },
        removeAllRanges() {},
        addRange() {},
    };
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
        parseFloat,
        isNaN,
        setTimeout,
        clearTimeout,
        document,
        navigator: { language: "en" },
        getSelection() { return selection; },
        gbT(key, fallback, params) {
            let text = String(fallback == null ? key : fallback);
            Object.keys(params || {}).forEach((name) => {
                const value = String(params[name]);
                text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), value);
                text = text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), value);
            });
            return text;
        },
        scheduleSave() { effects.saves += 1; },
        gbFormat(command, html) {
            effects.formats.push({ command: command, html: html });
            return true;
        },
        gbLogError() {},
        CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.removeEventListener = function () {};
    sandbox.dispatchEvent = function () {};
    sandbox.docsT = function (key, fallback, params) {
        return sandbox.gbT(key, fallback, params);
    };
    sandbox.GBModal = {
        prompt() { effects.prompts += 1; return Promise.resolve("https://legacy.example/report"); },
    };
    vm.createContext(sandbox);

    const title = document.createElement("input");
    title.id = "docTitle";
    title.value = "Q3 Report";
    document.body.appendChild(title);

    const article = document.createElement("article");
    article.setAttribute("contenteditable", "true");
    article.dataset.docId = "doc-1";
    article.dataset.title = "Q3 Report";
    document.body.appendChild(article);

    const host = document.createElement("div");
    host.id = "docs-modal-container";
    document.body.appendChild(host);

    vm.runInContext(read(STYLE), sandbox, { filename: path.basename(STYLE) });
    vm.runInContext(read(FIELDS), sandbox, { filename: path.basename(FIELDS) });
    vm.runInContext(read(CORE), sandbox, { filename: path.basename(CORE) });
    vm.runInContext(read(AUTHORING_CSS), sandbox, { filename: path.basename(AUTHORING_CSS) });
    vm.runInContext(read(AUTHORING), sandbox, { filename: path.basename(AUTHORING) });

    function dialog() {
        return document.querySelector("dialog.office-task");
    }

    function primary() {
        const found = dialog();
        return found && found.querySelector(".office-task__primary");
    }

    function field(index) {
        const found = dialog();
        const wrap = found && found.querySelectorAll(".office-task__field")[index];
        if (!wrap) return null;
        return {
            input: wrap.querySelector("input") || wrap.querySelector("textarea"),
            error: wrap.querySelector(".office-task__field-error"),
            label: wrap.querySelector("label"),
        };
    }

    function fieldInput(index) {
        const entry = field(index);
        return entry && entry.input;
    }

    function fieldError(index) {
        const entry = field(index);
        return entry && entry.error;
    }

    function key(target, value) {
        const event = {
            type: "keydown",
            key: value,
            target: target,
            defaultPrevented: false,
            preventDefault() { this.defaultPrevented = true; },
            stopPropagation() {},
        };
        target.dispatchEvent(event);
        return event;
    }

    return {
        sandbox,
        document,
        article,
        host,
        effects,
        dialog,
        primary,
        field,
        fieldInput,
        fieldError,
        key,
    };
}

(async function main() {
    await step("image dialog names the document, labels both fields and starts on the address", async () => {
        const env = boot();
        const opening = env.sandbox.DocsAuthoringCore.openImageModal();
        await settle();
        const dlg = env.dialog();
        assert(dlg, "the image form did not open the shared task dialog");
        assert.equal(dlg.getAttribute("role"), "dialog");
        assert.equal(dlg.getAttribute("aria-modal"), "true");
        const heading = env.document.getElementById(dlg.getAttribute("aria-labelledby"));
        assert.equal(heading.textContent, "Insert image");
        const description = env.document.getElementById(dlg.getAttribute("aria-describedby")).textContent;
        assert(description.indexOf("Q3 Report") >= 0, "the form does not name the document");
        const labels = dlg.querySelectorAll("label").map((node) => node.textContent);
        assert.deepEqual(labels, ["Image address", "Alt text"]);
        const url = env.fieldInput(0);
        const alt = env.fieldInput(1);
        assert.equal(url.type, "url", "the address field is not a URL control");
        assert.equal(url.required, true);
        assert.equal(alt.required, true, "alt text is optional, so the image is inserted undescribed");
        assert.equal(env.document.activeElement, url, "focus did not start on the address field");
        assert.equal(env.primary().textContent, "Insert image");
        assert.equal(env.effects.saves, 0);
        dlg.querySelector(".office-task__cancel").click();
        assert.equal(await opening, false);
        assert.equal(env.dialog(), null);
        assert.equal(env.article.children.length, 0, "Cancel inserted an image");
    });

    await step("empty and malformed image values are announced next to their fields", async () => {
        const env = boot();
        const opening = env.sandbox.DocsAuthoringCore.openImageModal();
        await settle();
        env.primary().click();
        await settle();
        const dlg = env.dialog();
        assert(dlg, "invalid input closed the dialog");
        assert.equal(env.fieldError(0).textContent, "Enter an address starting with https:// or http://.");
        assert.equal(env.fieldError(0).hidden, false);
        assert.equal(env.fieldInput(0).getAttribute("aria-invalid"), "true");
        assert.equal(env.fieldError(1).textContent, "Describe the image in a few words.");
        assert.equal(dlg.querySelector(".office-task__status").hidden, false);
        assert.equal(env.article.children.length, 0, "invalid input inserted an image");

        env.fieldInput(0).value = "ftp://example.com/pic.png";
        env.fieldInput(1).value = "Quarterly chart";
        env.fieldInput(0).dispatchEvent({ type: "input", target: env.fieldInput(0) });
        env.primary().click();
        await settle();
        assert.equal(env.dialog(), dlg, "a bad scheme closed the dialog");
        assert.equal(env.fieldError(0).hidden, false, "a bad scheme was accepted");
        assert.equal(env.fieldInput(0).getAttribute("aria-invalid"), "true");
        assert.equal(env.fieldInput(1).value, "Quarterly chart", "entered values were dropped");
        assert.equal(env.article.children.length, 0);
        dlg.querySelector(".office-task__cancel").click();
        assert.equal(await opening, false);
    });

    await step("a valid image inserts one labelled picture and saves once", async () => {
        const env = boot();
        const opening = env.sandbox.DocsAuthoringCore.openImageModal();
        await settle();
        env.fieldInput(0).value = "https://example.com/pic.png";
        env.fieldInput(1).value = "Quarterly chart";
        env.primary().click();
        assert.equal(await opening, true);
        await settle();
        assert.equal(env.dialog(), null, "the dialog stayed open after inserting");
        const images = env.article.children.filter((child) => child.tagName === "IMG");
        assert.equal(images.length, 1, "the image was not inserted");
        assert.equal(images[0].src, "https://example.com/pic.png");
        assert.equal(images[0].alt, "Quarterly chart");
        assert.equal(images[0].className, "docs-image");
        assert.equal(env.effects.saves, 1, "the insertion did not schedule exactly one save");
    });

    await step("Escape closes the image dialog without inserting and restores the trigger", async () => {
        const env = boot();
        const trigger = env.document.createElement("button");
        trigger.id = "docs-insert-image";
        env.document.body.appendChild(trigger);
        trigger.focus();
        const opening = env.sandbox.DocsAuthoringCore.openImageModal();
        await settle();
        env.fieldInput(0).value = "https://example.com/pic.png";
        env.key(env.dialog(), "Escape");
        await settle();
        assert.equal(await opening, false);
        assert.equal(env.dialog(), null, "Escape left the dialog open");
        assert.equal(env.article.children.length, 0, "Escape inserted an image");
        assert.equal(env.document.activeElement, trigger, "focus did not return to the trigger");
    });

    await step("link dialog seeds the selection, validates the address and inserts the label", async () => {
        const env = boot();
        const opening = env.sandbox.DocsAuthoringCore.insertLink();
        await settle();
        const dlg = env.dialog();
        assert(dlg, "the link form did not open the shared task dialog");
        assert.equal(env.document.getElementById(dlg.getAttribute("aria-labelledby")).textContent, "Insert link");
        const description = env.document.getElementById(dlg.getAttribute("aria-describedby")).textContent;
        assert(description.indexOf("Quarterly results") >= 0, "the form does not name the selected text");
        assert.equal(env.fieldInput(0).required, true);
        assert.equal(env.fieldInput(1).value, "Quarterly results", "the label field was not seeded");
        assert.equal(env.document.activeElement, env.fieldInput(0));

        env.fieldInput(0).value = "example.com/report";
        env.primary().click();
        await settle();
        assert.equal(env.effects.formats.length, 0, "a scheme-less address was inserted");
        assert.equal(env.fieldError(0).textContent,
            "Enter an address starting with https://, http://, mailto: or tel:.");

        env.fieldInput(0).value = "https://example.com/report";
        env.fieldInput(1).value = "Read the report";
        env.primary().click();
        assert.equal(await opening, true);
        await settle();
        assert.equal(env.effects.formats.length, 1, "the link was not inserted exactly once");
        assert.equal(env.effects.formats[0].command, "insertHTML");
        assert.equal(env.effects.formats[0].html,
            '<a href="https://example.com/report">Read the report</a>');
        assert.equal(env.effects.saves, 1);
    });

    await step("an empty label reuses the selected text and mailto addresses are accepted", async () => {
        const env = boot();
        const opening = env.sandbox.DocsAuthoringCore.insertLink();
        await settle();
        env.fieldInput(0).value = "mailto:ana@example.com";
        env.fieldInput(1).value = "";
        env.primary().click();
        assert.equal(await opening, true);
        await settle();
        assert.equal(env.effects.formats.length, 1);
        assert.equal(env.effects.formats[0].html,
            '<a href="mailto:ana@example.com">Quarterly results</a>');
    });

    await step("the shared shell declares 44px controls and is reused by both forms", async () => {
        const config = read(STYLE);
        assert(config.indexOf("min-block-size:44px") >= 0, "the actions are not 44px tall");
        assert(config.indexOf("min-inline-size:44px") >= 0, "the actions are not 44px wide");
        assert(config.indexOf("@media (max-width:480px)") >= 0, "there is no phone layout");
        const env = boot();
        assert(env.document.getElementById("gb-docs-authoring-css"), "the authoring styles moved out of 09_authoring are missing");
        const first = env.sandbox.DocsAuthoringCore.insertLink();
        await settle();
        assert(env.document.getElementById("gb-office-task-style"), "the shell style was not installed");
        env.dialog().querySelector(".office-task__cancel").click();
        await first;
        const second = env.sandbox.DocsAuthoringCore.openImageModal();
        await settle();
        const heading = env.document.getElementById(env.dialog().getAttribute("aria-labelledby"));
        assert.equal(heading.textContent, "Insert image");
        env.dialog().querySelector(".office-task__cancel").click();
        await second;
        assert.equal(env.effects.prompts, 0, "the generic prompt was used while the task shell was available");
    });

    await step("a page without the task shell keeps an explicit image form and link prompt", async () => {
        const env = boot();
        env.sandbox.GBOfficeTaskDialog = undefined;
        env.sandbox.DocsAuthoringCore.openImageModal();
        await settle();
        assert.equal(env.dialog(), null, "the shell rendered without its module");
        const legacyUrl = env.document.getElementById("img-url");
        assert(legacyUrl, "the legacy image form disappeared");
        legacyUrl.value = "https://example.com/legacy.png";
        env.document.getElementById("img-alt").value = "Legacy chart";
        // The mini-DOM dispatches events but does not invoke onclick properties,
        // so the legacy handler is called directly, exactly as a click would.
        env.document.getElementById("img-apply").onclick();
        const images = env.article.children.filter((child) => child.tagName === "IMG");
        assert.equal(images.length, 1, "the fallback image form did not insert");

        const opening = env.sandbox.DocsAuthoringCore.insertLink();
        await settle();
        assert.equal(env.effects.prompts, 1, "the fallback link prompt was not used");
        assert.equal(await opening, undefined);
        await settle();
        assert.equal(env.effects.formats.length, 1, "the fallback link was not applied");
        assert.equal(env.effects.formats[0].command, "createLink", "a selection was not linked in place");
    });

    console.log("\n" + passed + " passed, " + failed + " failed");
    process.exit(failed ? 1 : 0);
})();
