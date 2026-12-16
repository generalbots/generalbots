#!/usr/bin/env node
"use strict";

/*
 * #3757 — a populated inbox must stay inside its window.
 *
 * The live symptom (1000 rows grew the window body to 12,215px) is layout, so
 * the pixel measurement is UAT-only: run it over CDP with Chrome/Firefox and
 * Python. What this offline contract pins is the shipped fix itself:
 *
 *   1. the window slot (#mailTplSlot1) has a definite block size and a zero
 *      floor, so a percentage block-size inside it cannot resolve to auto;
 *   2. the single .mail-layout row is minmax(0, 1fr) and every ancestor of the
 *      list (slot, layout, main, panes) keeps min-height: 0 and does not become
 *      a competing vertical scroller;
 *   3. #mail-list is the list-pane scroll owner (overflow-y: auto);
 *   4. the shipped mail-layout.js still injects exactly one #mail-list inside
 *      that ancestor chain, so the CSS above applies to the real markup.
 *
 * No server, browser, network or cargo is used.
 * Run: node botui/ui/suite/tests/issue_3757_mail_inbox_height_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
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
        out.push({ selector: clean.slice(index, open).trim(), body: clean.slice(open + 1, close) });
        index = close + 1;
    }
    return out;
}

function flatten(source) {
    const out = [];
    for (const block of blocks(source)) {
        if (block.selector.charAt(0) === "@") {
            out.push(...flatten(block.body));
        } else {
            out.push(block);
        }
    }
    return out;
}

function norm(text) {
    return String(text).replace(/\s+/g, " ").trim();
}

/* Bodies of every rule whose selector list contains this exact compound. */
function rulesFor(all, selector) {
    return all
        .filter((rule) => rule.selector.split(",").some((part) => norm(part) === norm(selector)))
        .map((rule) => norm(rule.body));
}

function declares(body, pattern) {
    return pattern.test(body);
}

const CSS = readCss(path.join(SUITE, "mail/mail.css"));
const RULES = flatten(CSS);

/* ── 1. the slot has a definite block size and a zero floor ─────────────── */
const slotRules = rulesFor(RULES, '[data-gb-window-app="mail"] #mailTplSlot1')
    .concat(rulesFor(RULES, ":is(.window-body, .window-body-glass) #mailTplSlot1"));
check(slotRules.length > 0, "shipped CSS sizes the Mail window slot");
const slot = slotRules.join(";");
check(declares(slot, /block-size:\s*100%/), "the Mail slot has a definite block size", slot);
check(declares(slot, /min-block-size:\s*0/), "the Mail slot keeps a zero block floor", slot);
check(declares(slot, /min-inline-size:\s*0/), "the Mail slot cannot widen the shell", slot);
check(!declares(slot, /overflow-y:\s*(auto|scroll)/), "the Mail slot is not itself a scroller", slot);

/* ── 2. the grid row and ancestors can shrink; only the list/detail scroll ─ */
const layoutRow = rulesFor(RULES, "#mailTplSlot1 > .mail-layout").join(";");
check(declares(layoutRow, /block-size:\s*100%/), "the layout row fills the slot");
check(declares(layoutRow, /min-block-size:\s*0/), "the layout row can shrink");
check(declares(layoutRow, /grid-template-rows:\s*minmax\(0,\s*1fr\)/),
    "the single layout row is minmax(0, 1fr)", layoutRow);
check(!declares(layoutRow, /overflow-y:\s*(auto|scroll)/), "the layout row is not a scroller", layoutRow);

const ancestors = {
    ".mail-layout": [/height:\s*100%/, /min-height:\s*0/],
    ".mail-main": [/display:\s*flex/, /min-height:\s*0/],
    ".mail-panes": [/min-height:\s*0/],
};
for (const selector of Object.keys(ancestors)) {
    const body = rulesFor(RULES, selector).join(";");
    check(body.length > 0, selector + " ships a rule");
    for (const pattern of ancestors[selector]) {
        check(declares(body, pattern), selector + " keeps " + pattern, body);
    }
    check(!declares(body, /overflow-y:\s*(auto|scroll)/),
        selector + " is not a competing vertical scroll owner", body);
}

const listRule = rulesFor(RULES, "#mail-list").join(";")
    + ";" + rulesFor(RULES, ".mail-panes > #mail-list").join(";");
check(declares(listRule, /overflow-y:\s*(auto|scroll)/), "#mail-list owns the list-pane scroll", listRule);
check(declares(listRule, /min-height:\s*0/), "#mail-list can shrink below its content", listRule);

const detailRule = rulesFor(RULES, ".mail-panes > #mail-content").join(";");
check(declares(detailRule, /min-height:\s*0/), "the reader pane can shrink too", detailRule);

/* ── 3. the shipped rail injects exactly that chain into the slot ───────── */
const document = createDocument();
const slot1 = document.createElement("div");
slot1.id = "mailTplSlot1";
const slot4 = document.createElement("div");
slot4.id = "mailTplSlot4";
document.body.appendChild(slot1);
document.body.appendChild(slot4);

const sandbox = {
    console,
    document,
    window: null,
    setTimeout: function (fn) { return 1; },
    clearTimeout: function () {},
};
sandbox.window = sandbox;
vm.runInNewContext(fs.readFileSync(path.join(SUITE, "mail/mail-layout.js"), "utf8"), sandbox);

const lists = document.querySelectorAll("#mail-list");
check(lists.length === 1, "mail-layout.js injects exactly one #mail-list", lists.length);
const list = lists[0];
check(!!list, "#mail-list exists in the shipped layout");
if (list) {
    const chain = [];
    let node = list.parentNode;
    while (node && node.nodeType === 1) {
        chain.push(node.id ? "#" + node.id : "." + node.className.split(/\s+/)[0]);
        node = node.parentNode;
    }
    const joined = chain.join(" < ");
    for (const expected of [".mail-panes", ".mail-main", ".mail-layout", "#mailTplSlot1"]) {
        check(chain.indexOf(expected) !== -1,
            "the list sits under " + expected, joined);
    }
    const layout = document.querySelector(".mail-layout");
    check(!!layout && layout.querySelectorAll("#mail-list").length === 1,
        "the layout has one list pane, not a nested copy");
    const panes = document.querySelector(".mail-panes");
    check(!!panes && panes.querySelectorAll("#mail-content").length === 1,
        "the reader pane is the list's sibling inside .mail-panes");
}

console.log("SKIP issue_3757_mail_inbox_height_offline: the 988-row pixel measurement is " +
    "UAT-only; run it over CDP with Chrome/Firefox + Python (no Playwright/Puppeteer/Selenium).");
console.log(`issue_3757_mail_inbox_height_offline: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
