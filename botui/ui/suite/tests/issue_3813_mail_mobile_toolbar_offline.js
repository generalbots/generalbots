#!/usr/bin/env node
"use strict";

/*
 * #3813 — Mail mobile Compose removed Attach and the whole message toolbar.
 *
 * The live pixel measurement (tap targets inside the dialog at 320–820px) is
 * UAT-only: run it over CDP with Chrome/Firefox and Python. This offline
 * contract pins the shipped fix, which is entirely CSS plus the shipped
 * composer markup:
 *
 *   1. at <=768px the ID-scoped rule keeps the toolbar display:flex, one 44px
 *      row that scrolls horizontally and never vertically;
 *   2. Attach keeps order:-1 and every toolbar control keeps a 44x44 target;
 *   3. the message body is the one vertical scroll owner at normal phone
 *      heights; in a short window (<=600px) the anchored slot owns the scroll
 *      and the body grows instead (the #3820 branch);
 *   4. the compose dialog is shown at its real size (no 0.95 modal scale) and
 *      is bounded by the usable viewport;
 *   5. at 769/820px the phone-only overrides do not apply; the shipped
 *      composer form still carries Attach, the formatting controls and Send.
 *
 * No server, browser, network or cargo is used.
 * Run: node botui/ui/suite/tests/issue_3813_mail_mobile_toolbar_offline.js
 */

const fs = require("fs");
const path = require("path");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");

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

function blocks(source) {
    const clean = source.replace(/\/\*[\s\S]*?\*\//g, "");
    const out = [];
    let index = 0;
    while (index < clean.length) {
        const open = clean.indexOf("{", index);
        if (open === -1) break;
        let depth = 1;
        let close = open + 1;
        for (; close < clean.length; close += 1) {
            if (clean[close] === "{") depth += 1;
            else if (clean[close] === "}") {
                depth -= 1;
                if (depth === 0) break;
            }
        }
        out.push({ prelude: clean.slice(index, open).trim(), body: clean.slice(open + 1, close) });
        index = close + 1;
    }
    return out;
}

function norm(text) {
    return String(text).replace(/\s+/g, " ").trim();
}

function mediaAllows(prelude, width, height) {
    const maxW = /max-width:\s*([\d.]+)px/.exec(prelude);
    const minW = /min-width:\s*([\d.]+)px/.exec(prelude);
    const maxH = /max-height:\s*([\d.]+)px/.exec(prelude);
    const minH = /min-height:\s*([\d.]+)px/.exec(prelude);
    if (maxW && width > Number(maxW[1])) return false;
    if (minW && width < Number(minW[1])) return false;
    if (maxH && height > Number(maxH[1])) return false;
    if (minH && height < Number(minH[1])) return false;
    return true;
}

/* Cascade of every rule whose selector list contains this exact compound. */
function cascade(source, width, height, selector) {
    const declarations = [];
    const walk = (text) => {
        for (const block of blocks(text)) {
            if (block.prelude.charAt(0) === "@") {
                if (/^@media/.test(block.prelude) && mediaAllows(block.prelude, width, height)) {
                    walk(block.body);
                }
                continue;
            }
            const hit = block.prelude.split(",").some((part) => norm(part) === norm(selector));
            if (hit) declarations.push(norm(block.body));
        }
    };
    walk(source);
    return declarations.join(";");
}

function has(body, pattern) {
    return pattern.test(body);
}

const CSS = [
    readCss(path.join(SUITE, "mail/mail.css")),
    readCss(path.join(SUITE, "css/components/01_button.css")),
].join("\n");
const BASE_CSS = [
    readCss(path.join(SUITE, "mail/mail/02_modal.css")),
    readCss(path.join(SUITE, "mail/mail/03_attachment_chip.css")),
    readCss(path.join(SUITE, "mail/mail/05_compose_status.css")),
].join("\n");

/* ── 1. the legacy hide rule still exists, and the ID rule outranks it ──── */
const legacy = cascade(BASE_CSS, 390, 844, ".compose-toolbar");
check(has(legacy, /display:\s*none/),
    "the legacy <=768px hide rule is still the one being overridden", legacy);
const phoneToolbar = cascade(BASE_CSS, 390, 844, "#compose-modal .compose-toolbar");
check(has(phoneToolbar, /display:\s*flex/), "phone toolbar is display:flex", phoneToolbar);
check(has(phoneToolbar, /flex-wrap:\s*nowrap/), "phone toolbar never wraps into a tall band", phoneToolbar);
check(has(phoneToolbar, /min-height:\s*44px/), "phone toolbar row is 44px tall", phoneToolbar);
check(has(phoneToolbar, /overflow-x:\s*auto/), "phone toolbar is the horizontal scroller", phoneToolbar);
check(has(phoneToolbar, /overflow-y:\s*hidden/), "phone toolbar is never a vertical scroller", phoneToolbar);

/* ── 2. Attach first, every control a 44px target ──────────────────────── */
const attach = cascade(BASE_CSS, 390, 844, '#compose-modal .compose-toolbar [data-gb-command="mail.attach"]');
check(has(attach, /order:\s*-1/), "Attach is ordered first on phones", attach);
const controls = cascade(BASE_CSS, 390, 844, "#compose-modal .compose-toolbar button");
check(has(controls, /min-width:\s*44px/) && has(controls, /min-height:\s*44px/),
    "every toolbar button keeps a 44x44 target", controls);

/* ── 3. one vertical scroll owner per phone height ─────────────────────── */
const bodyPhone = cascade(BASE_CSS, 390, 844, "#compose-modal .compose-body");
check(has(bodyPhone, /overflow-y:\s*auto/), "normal phone: the body owns the vertical scroll", bodyPhone);
const slotPhone = cascade(BASE_CSS, 390, 844, "#compose-modal #mailTplSlot2");
check(has(slotPhone, /min-height:\s*0/), "normal phone: the slot can shrink", slotPhone);
check(!has(slotPhone, /overflow-y:\s*auto/), "normal phone: the slot is not a second scroller", slotPhone);

const short = { width: 390, height: 500 };
const slotShort = cascade(BASE_CSS, short.width, short.height, "#compose-modal #mailTplSlot2");
check(has(slotShort, /overflow-y:\s*auto/), "short window: the anchored slot owns the scroll", slotShort);
const bodyShortRow = cascade(BASE_CSS, short.width, short.height,
    "#compose-modal .compose-form > .compose-body");
check(has(bodyShortRow, /overflow-y:\s*visible/),
    "short window: the body grows instead of scrolling", bodyShortRow);

/* ── 4. the dialog is shown at its real size and stays bounded ─────────── */
for (const width of [320, 390, 768]) {
    const dialog = cascade(BASE_CSS, width, 844, "#compose-modal[open]");
    check(has(dialog, /transform:\s*none/), width + "px: no 0.95 scale shrinks the 44px controls", dialog);
    check(has(dialog, /overflow:\s*hidden/), width + "px: dialog clips instead of spilling", dialog);
    check(has(dialog, /max-height:\s*calc\(100dvh - 16px\)/), width + "px: dialog fits the keyboard viewport", dialog);
    check(has(dialog, /max-width:\s*calc\(100vw - 16px\)/), width + "px: dialog fits the phone width", dialog);
}

/* ── 5. desktop widths keep the base toolbar, not the phone overrides ──── */
const baseToolbar = cascade(BASE_CSS, 769, 1024, ".compose-toolbar");
check(has(baseToolbar, /display:\s*flex/), "desktop keeps the base flex toolbar", baseToolbar);
for (const width of [769, 820]) {
    const toolbar = cascade(BASE_CSS, width, 1024, "#compose-modal .compose-toolbar");
    check(!has(toolbar, /overflow-x:\s*auto/), width + "px: the phone scroller does not apply", toolbar);
    const attachRule = cascade(BASE_CSS, width, 1024,
        '#compose-modal .compose-toolbar [data-gb-command="mail.attach"]');
    check(!has(attachRule, /order:\s*-1/), width + "px: the phone Attach order does not apply", attachRule);
}

/* ── 6. the shipped composer markup carries Attach, B/I/U and Send ─────── */
const templateSource = fs.readFileSync(path.join(SUITE, "mail/mail-templates.js"), "utf8");
const match = /var composeForm = \[([\s\S]*?)\]\.join\("\\n"\);/.exec(templateSource);
check(!!match, "mail-templates.js still ships the composer form array");
if (match) {
    const composeForm = new Function("return [" + match[1] + '].join("\\n");')();
    const document = createDocument();
    const slot = document.createElement("div");
    slot.id = "mailTplSlot2";
    document.body.appendChild(slot);
    slot.innerHTML = composeForm;

    const form = document.querySelector("#compose-form");
    check(!!form, "the composer is a form");
    const toolbar = document.querySelector("#compose-form .compose-toolbar");
    check(!!toolbar, "the composer ships a .compose-toolbar");
    if (toolbar) {
        const attachButton = toolbar.querySelector('[data-gb-command="mail.attach"]');
        check(!!attachButton, "Attach is in the toolbar markup");
        check(!!attachButton && attachButton.getAttribute("aria-label") === "Attach file",
            "Attach keeps its accessible name");
        for (const command of ["mail.bold", "mail.italic", "mail.underline"]) {
            check(!!toolbar.querySelector('[data-gb-command="' + command + '"]'),
                command + " is in the toolbar markup");
        }
        const direct = toolbar.querySelectorAll(":scope > button");
        check(direct.length >= 6, "the toolbar keeps its direct command buttons", direct.length);
    }
    check(!!document.querySelector('#compose-form button[type="submit"]'), "Send stays in the composer");
    const body = document.querySelector("#compose-body");
    check(!!body && body.getAttribute("contenteditable") === "true",
        "the message body is still editable");
}

console.log("SKIP issue_3813_mail_mobile_toolbar_offline: live tap-target geometry is " +
    "UAT-only; run it over CDP with Chrome/Firefox + Python (no Playwright/Puppeteer/Selenium).");
console.log(`issue_3813_mail_mobile_toolbar_offline: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
