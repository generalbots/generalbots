#!/usr/bin/env node
"use strict";

/*
 * #3825 — the Sheet overflow menu presented the two hidden colour storage
 * fields as user commands. Because those inputs have no accessible name, the
 * builder fell back to the literal "Command", so the phone menu read:
 *
 *   Font size / Command / Fill color / Command / Text color / Align left
 *
 * The live click-through at 320/390/760px is UAT-only: run it over CDP with
 * Chrome/Firefox and Python. This offline contract loads the shipped Sheet
 * toolbar markup, the shipped overflow CSS and sheet-inline/04_toolbar_overflow.js
 * in the tiny DOM at the phone breakpoint and asserts:
 *   - no entry is labelled "Command" (or any other placeholder);
 *   - neither #fillColorBtn nor #textColorBtn (hidden storage inputs) becomes
 *     an entry; the visible button triggers remain;
 *   - Fill color and Text color appear once, in that order, after Font size;
 *   - every entry either is an enabled menuitem button or is aria-disabled with
 *     a visible reason;
 *   - arrow/Home/End/Escape keyboard navigation works and Escape returns focus
 *     to the chevron;
 *   - the phone menu and its rows keep the shipped 44px / viewport-fit CSS.
 *
 * No server, browser, network or cargo is used.
 * Run: node botui/ui/suite/tests/issue_3825_sheet_command_entries_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const SHEET = path.join(SUITE, "sheet");
const COMMAND = path.join(SUITE, "js/toolbar-command.js");
const SHARED = path.join(SUITE, "js/toolbar-overflow.js");
const MODULE = path.join(SHEET, "sheet-inline/04_toolbar_overflow.js");
const REGISTRY = path.join(SUITE, "js/command-registry.js");

/* The live shell decorates #3675 commands from the shared catalogue before
 * the overflow menu reads their names. Load the same registry here. */
const registrySandbox = {
    window: { gbT: function (_key, fallback) { return fallback || ""; } },
    document: { readyState: "loading", addEventListener: function () {}, querySelectorAll: function () { return []; } },
    console,
};
vm.createContext(registrySandbox);
vm.runInContext(fs.readFileSync(REGISTRY, "utf8"), registrySandbox, { filename: REGISTRY });
const GBCommands = registrySandbox.window.GBCommands;

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
    if (condition) {
        passed += 1;
        return;
    }
    failed += 1;
    console.error("FAIL:", label, detail == null ? "" : JSON.stringify(detail));
}

function readCss(file) {
    if (!fs.existsSync(file)) return "";
    return fs.readFileSync(file, "utf8").replace(
        /@import\s+url\(\s*(["']?)([^"')]+)\1\s*\)\s*;/g,
        (_match, _quote, href) => {
            const target = href.split("?")[0];
            const absolute = target.startsWith("/suite/")
                ? path.join(SUITE, target.slice("/suite/".length))
                : path.resolve(path.dirname(file), target);
            return readCss(absolute);
        },
    );
}

const CONTEXT_CSS = readCss(path.join(SHEET, "css/04_context_menus.css"));

/* ── shipped CSS: phone rows and menu geometry ────────────────────────── */
check(/@media \(max-width: 760px\)/.test(CONTEXT_CSS), "the phone breakpoint block ships");
check(/\.toolbar-overflow-menu \.tb-overflow-item \{[\s\S]*?min-height: 44px/.test(CONTEXT_CSS),
    "every phone menu row keeps a 44px target");
check(/\.toolbar-overflow-menu \{[\s\S]*?max-width: calc\(100vw - 16px\)/.test(CONTEXT_CSS),
    "the phone menu is capped to the viewport width");
check(/\.toolbar-overflow-menu \{[\s\S]*?overflow-y: auto/.test(CONTEXT_CSS),
    "the phone menu scrolls instead of clipping commands");

/* ── the real toolbar fragment from sheet.html ────────────────────────── */
const sheetHtml = fs.readFileSync(path.join(SHEET, "sheet.html"), "utf8");
const toolbarStart = sheetHtml.indexOf('<div class="sheet-toolbar"');
const toolbarEnd = sheetHtml.indexOf('<div class="sheet-main"', toolbarStart);
check(toolbarStart !== -1 && toolbarEnd !== -1, "sheet.html still carries the toolbar block");
const toolbarMarkup = sheetHtml.slice(toolbarStart, toolbarEnd);
check(toolbarMarkup.includes('id="fillColorBtn"') &&
    toolbarMarkup.includes('data-gb-color-for="textColorBtn"'),
    "the fixture carries the real Sheet colour storage fields and triggers");
check(toolbarMarkup.includes('id="alignLeftBtn"'), "the real Align left command is present");

/* ── a tiny DOM with the real markup and the shipped bootstrap ────────── */
function buildDocument(width) {
    const document = createDocument();
    const app = document.createElement("div");
    app.className = "gb-app sheet-app";
    app.id = "sheet-app";
    app.setAttribute("data-gb-app", "sheets");
    app.innerHTML = toolbarMarkup;

    const content = document.createElement("div");
    content.className = "sheet-content";
    app.appendChild(content);
    document.body.appendChild(app);
    document.querySelectorAll("[data-gb-command]").forEach(function (node) { GBCommands.decorate(node); });

    const mainRow = document.querySelector("#sheet-app .sheet-toolbar-row-main");
    check(!!mainRow, width + "px: the main toolbar row parses");
    if (mainRow) {
        mainRow._rect = { top: 0, bottom: 44, left: 16, right: width - 16, width: width - 32, height: 44 };
    }
    const formatRow = document.querySelector("#sheet-app .sheet-toolbar-row-format");
    if (formatRow) {
        formatRow._rect = { top: 44, bottom: 88, left: 16, right: width - 16, width: width - 32, height: 44 };
    }
    return { document, app, mainRow, formatRow };
}

function makeSandbox(document, width, height) {
    const sandbox = {
        console,
        document,
        setTimeout: function (fn) { fn(); return 1; },
        clearTimeout: function () {},
        getComputedStyle: function () { return { position: "relative" }; },
        ResizeObserver: function () { this.observe = function () {}; },
        innerWidth: width,
        innerHeight: height,
        gbT: function (_key, fallback) { return fallback || ""; },
        gbLogError: function () {},
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.matchMedia = function (query) {
        return { matches: /max-width:\s*760px/.test(query) };
    };
    return sandbox;
}

function chevronOf(document, container) {
    return document.querySelectorAll(".toolbar-overflow-btn")
        .find((button) => button.parentNode === container) || null;
}

function menuOf(document, container) {
    return document.querySelectorAll(".toolbar-overflow-menu")
        .find((menu) => menu.__tbBtn && menu.__tbBtn.parentNode === container) || null;
}

function entriesOf(menu) {
    return menu.querySelectorAll('.tb-overflow-item[role="menuitem"]');
}

function entryByLabel(menu, label) {
    return entriesOf(menu).find((entry) => entry.getAttribute("data-command-label") === label) || null;
}

function key(menu, name) {
    let prevented = false;
    let stopped = false;
    menu.dispatchEvent({
        type: "keydown",
        key: name,
        target: menu,
        preventDefault: function () { prevented = true; },
        stopPropagation: function () { stopped = true; },
    });
    return { prevented, stopped };
}

function runWidth(width) {
    const { document, app, mainRow } = buildDocument(width);
    if (!mainRow) return;
    const sandbox = makeSandbox(document, width, 900);
    vm.createContext(sandbox);
    vm.runInContext(fs.readFileSync(COMMAND, "utf8"), sandbox, { filename: COMMAND });
    vm.runInContext(fs.readFileSync(SHARED, "utf8"), sandbox, { filename: SHARED });
    vm.runInContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: MODULE });

    const more = chevronOf(document, mainRow);
    const menu = menuOf(document, mainRow);
    check(!!more, width + "px: the main row exposes the More chevron");
    check(!!menu, width + "px: the More chevron owns its menu");
    if (!more || !menu) return;

    check(more.classList.contains("visible"), width + "px: More is offered at phone width", more._className);

    more.click();
    check(menu.hidden === false, width + "px: More opens the menu");
    check(more.getAttribute("aria-expanded") === "true", width + "px: More reports aria-expanded=true");

    /* A fill-trigger click is the real action the menu entry must dispatch. */
    let fillClicks = 0;
    const fillTrigger = document.querySelector('[data-gb-color-for="fillColorBtn"]');
    if (fillTrigger) {
        fillTrigger.addEventListener("click", function (event) {
            event.preventDefault();
            fillClicks += 1;
        });
    }

    const entries = entriesOf(menu);
    const labels = entries.map((entry) => entry.getAttribute("data-command-label") || "");
    check(labels.length > 0, width + "px: menu lists commands", labels);
    check(labels.every((label) => label && !/^command$/i.test(label)),
        width + "px: no placeholder \"Command\" entry survives", labels);
    check(!/\bCommand\b/.test(entries.map((entry) => entry.textContent).join(" ")),
        width + "px: no visible row reads as the raw \"Command\" placeholder", labels);

    const hiddenFieldEntries = entries.filter((entry) =>
        entry.getAttribute("data-source-tag") === "input" &&
        ["fillColorBtn", "textColorBtn"].includes(entry.getAttribute("data-source-id")));
    check(hiddenFieldEntries.length === 0,
        width + "px: hidden colour storage fields are not menu entries", hiddenFieldEntries);

    const fill = labels.filter((label) => label === "Fill color");
    const text = labels.filter((label) => label === "Text color");
    check(fill.length === 1, width + "px: one Fill color entry", fill.length);
    check(text.length === 1, width + "px: one Text color entry", text.length);
    const fillIndex = labels.indexOf("Fill color");
    const textIndex = labels.indexOf("Text color");
    const fontSizeIndex = labels.indexOf("Font size");
    check(fillIndex >= 0 && textIndex > fillIndex,
        width + "px: Fill color precedes Text color", { fillIndex, textIndex });
    check(fontSizeIndex >= 0 && fontSizeIndex < fillIndex,
        width + "px: colour pickers follow Font size", { fontSizeIndex, fillIndex });

    const visibleTriggers = entries.filter((entry) =>
        entry.getAttribute("data-source-id") === "fillColorBtn" ||
        entry.getAttribute("data-source-id") === "textColorBtn");
    check(visibleTriggers.length === 2 && visibleTriggers.every((entry) =>
        entry.getAttribute("data-source-tag") === "button"),
        width + "px: the visible colour triggers remain the entries", visibleTriggers);

    for (const entry of entries) {
        const label = entry.getAttribute("data-command-label") || "";
        if (entry.getAttribute("aria-disabled") === "true") {
            const reason = entry.querySelector(".tb-overflow-reason");
            check(!!reason && (reason.textContent || "").trim().length > 0,
                width + "px: disabled entry \"" + label + "\" shows a reason", entry.textContent);
            continue;
        }
        check(entry.type === "button" && entry.getAttribute("role") === "menuitem",
            width + "px: enabled entry \"" + label + "\" is an activatable menuitem", entry.type);
        check(label.length > 0,
            width + "px: enabled entry has an accessible command name", label);
    }

    /* Opening the menu focuses its first command; the arrow keys walk it. */
    const first = document.activeElement;
    check(!!first && first.getAttribute("role") === "menuitem",
        width + "px: opening the menu focuses its first command",
        first && first.getAttribute("data-command-label"));
    key(menu, "ArrowDown");
    const second = entriesOf(menu).indexOf(document.activeElement);
    check(second === 1, width + "px: ArrowDown moves to the second command", second);
    key(menu, "End");
    const lastEntries = entriesOf(menu);
    check(lastEntries.length > 1 && lastEntries.indexOf(document.activeElement) === lastEntries.length - 1,
        width + "px: End moves to the last command");
    key(menu, "Home");
    check(entriesOf(menu).indexOf(document.activeElement) === 0,
        width + "px: Home returns to the first command");
    key(menu, "Escape");
    check(menu.hidden === true && more.getAttribute("aria-expanded") === "false",
        width + "px: Escape closes the menu");
    check(document.activeElement === more, width + "px: Escape returns focus to the chevron");

    /* A disabled real command stays visible with its reason instead of
     * closing the menu as if the tap had done something. */
    const align = document.getElementById("alignLeftBtn");
    if (align) {
        align.disabled = true;
        align.setAttribute("data-disabled-reason", "Align left is unavailable");
    }
    more.click();
    const alignEntry = entryByLabel(menu, "Align left");
    check(!!alignEntry, width + "px: disabled Align left remains discoverable");
    if (alignEntry) {
        check(alignEntry.getAttribute("aria-disabled") === "true" &&
            (alignEntry.querySelector(".tb-overflow-reason") || {}).textContent === "Align left is unavailable",
            width + "px: disabled entry shows its reason", alignEntry.textContent);
    }

    /* Activate the real Fill color trigger through its menu entry. */
    const fillEntry = entryByLabel(menu, "Fill color");
    check(!!fillEntry, width + "px: Fill color is reachable as a command");
    if (fillEntry && fillTrigger) {
        fillEntry.focus();
        fillEntry.click();
        check(fillClicks === 1, width + "px: activating Fill color opens the fill picker", fillClicks);
        check(menu.hidden === true, width + "px: a normal command closes the menu after acting");
    }

    /* Geometry: the shipped positionMenu keeps the phone menu in the frame. */
    if (!menu.hidden) more.click();
    const menuWidth = Math.min(320, width - 16);
    menu.offsetWidth = menuWidth;
    more._rect = { top: 8, bottom: 52, left: width - 60, right: width - 16, width: 44, height: 44 };
    more.click();
    const left = parseFloat(String(menu.style.left).replace("px", ""));
    check(isFinite(left) && left >= 8 && left + menuWidth <= width - 8,
        width + "px: the More menu is not clipped (left=" + left + ")", menu.style.left);
    check(String(menu.style.top).indexOf("px") > 0, width + "px: the More menu has a top offset");
    app.innerHTML = "";
}

for (const width of [320, 390, 760]) {
    runWidth(width);
}

console.log("SKIP issue_3825_sheet_command_entries_offline: the live 320/390/760px " +
    "click-through is UAT-only; run it over CDP with Chrome/Firefox + Python " +
    "(no Playwright/Puppeteer/Selenium).");
console.log(`issue_3825_sheet_command_entries_offline: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
