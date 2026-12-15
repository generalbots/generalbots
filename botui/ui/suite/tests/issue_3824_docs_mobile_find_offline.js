#!/usr/bin/env node
"use strict";

/*
 * #3824 — Docs mobile: previewing Find and replace pushed the query above the
 * visible window.
 *
 * The live pixel measurement (Find input top >= 0 at 390x844/390x390/360x300)
 * is UAT-only: run it over CDP with Chrome/Firefox and Python. This offline
 * contract pins the shipped fix:
 *
 *   1. the dialog is the one form scroll owner: a bounded max-block-size, a
 *      zero block floor, overflow-y:auto and chained overscroll;
 *   2. the backdrop and the document behind it never scroll;
 *   3. the title sticks to the top edge, so the query cannot be scrolled away;
 *   4. at phone width the query, preview and actions are ordered before the
 *      advanced filters, and the preview is a bounded 96–160px scroller;
 *   5. every text/select/button target is at least 44px;
 *   6. the shipped docs/modules/21_find_replace.js still renders one preview
 *      row per match in the tiny DOM (25 "Budget supplies" paragraphs).
 *
 * No server, browser, network or cargo is used.
 * Run: node botui/ui/suite/tests/issue_3824_docs_mobile_find_offline.js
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
    const source = fs.readFileSync(file, "utf8");
    return source.replace(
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

/* Concatenated bodies of every rule with this exact compound, optionally
 * constrained to one `@media`/`@container` prelude. */
function rules(css, selector, mediaPattern) {
    const found = [];
    const walk = (text, media) => {
        for (const block of blocks(text)) {
            if (block.prelude.charAt(0) === "@") {
                walk(block.body, block.prelude);
                continue;
            }
            if (mediaPattern && (!media || !mediaPattern.test(media))) continue;
            if (block.prelude.split(",").some((part) => norm(part) === norm(selector))) {
                found.push(norm(block.body));
            }
        }
    };
    walk(css, null);
    return found.join(";");
}

function has(body, pattern, label) {
    check(pattern.test(body), label, body);
}

const CSS = readCss(path.join(SUITE, "docs/docs-nav.css"));

/* ── 1. one bounded form scroll owner ──────────────────────────────────── */
const dialog = rules(CSS, ".gb-fr-dialog");
has(dialog, /box-sizing:\s*border-box/, "the dialog counts its padding in its size");
has(dialog, /max-block-size:\s*calc\(100vh - 16px\)/, "the dialog has a viewport-height cap");
has(dialog, /max-block-size:\s*calc\(var\(--docs-visible-height,\s*100dvh\) - 16px\)/,
    "the dialog follows the visible (keyboard-reduced) height");
has(dialog, /min-block-size:\s*0/, "the dialog can shrink below its content");
has(dialog, /overflow-y:\s*auto/, "the dialog is the one form scroll owner");
has(dialog, /overscroll-behavior:\s*contain/, "dialog scrolling does not chain to the page");
has(dialog, /scroll-padding-block:\s*12px/, "the dialog leaves scroll padding at both ends");

const children = rules(CSS, ".gb-fr-dialog > *");
has(children, /flex-shrink:\s*0/, "dialog rows keep their height instead of squeezing the query");

/* ── 2. the backdrop and the document never scroll ─────────────────────── */
const backdrop = rules(CSS, ".gb-fr-backdrop");
has(backdrop, /overflow:\s*hidden/, "the backdrop never scrolls");
check(/body:has\(\.gb-fr-backdrop\)\s*\{\s*overflow:\s*hidden/.test(CSS),
    "the document behind the modal is locked");

/* ── 3. the query stays under a sticky title ───────────────────────────── */
const title = rules(CSS, ".gb-fr-dialog > #gb-fr-title");
has(title, /position:\s*sticky/, "the dialog title is sticky");
has(title, /inset-block-start:\s*0/, "the sticky title sits on the top edge");
has(title, /z-index:\s*3/, "the sticky title paints above the scrolling rows");

/* ── 4. phone ordering and a bounded preview ───────────────────────────── */
const PHONE = /@media\s*\(max-width:\s*760px\)/;
const order = {
    ".gb-fr-dialog > .gb-fr-grid": 1,
    ".gb-fr-dialog > .gb-fr-preview": 2,
    ".gb-fr-dialog > .gb-fr-actions": 3,
    ".gb-fr-dialog > .gb-fr-options": 4,
    ".gb-fr-dialog > .gb-fr-filters": 5,
    ".gb-fr-dialog > .gb-nav-status": 6,
};
for (const selector of Object.keys(order)) {
    const body = rules(CSS, selector, PHONE);
    has(body, new RegExp("order:\\s*" + order[selector]), selector + " is ordered " + order[selector] + " on a phone");
}
const phonePreview = rules(CSS, ".gb-fr-preview", PHONE);
has(phonePreview, /max-block-size:\s*clamp\(96px,\s*26vh,\s*160px\)/,
    "the phone preview is bounded to 96–160px");
has(phonePreview, /max-block-size:\s*clamp\(96px,\s*26dvh,\s*160px\)/,
    "the phone preview uses the visible height where supported");
const phoneButton = rules(CSS, ".gb-fr-btn", PHONE);
has(phoneButton, /min-inline-size:\s*44px/, "phone Find buttons keep a 44px width");
const phoneCheck = rules(CSS, ".gb-fr-check", PHONE);
has(phoneCheck, /min-block-size:\s*44px/, "phone checkboxes keep a 44px row");

/* ── 5. every control is a 44px target ─────────────────────────────────── */
check(/\.gb-fr-dialog :is\(input\[type="text"\], select, button\)\s*\{\s*min-block-size:\s*44px/.test(CSS),
    "dialog text/select/button controls are 44px tall");

/* ── 6. the shipped module renders the preview in the tiny DOM ─────────── */
const document = createDocument();
const app = document.createElement("div");
app.className = "gb-app docs-app";
app.id = "docs-app";
const article = document.createElement("article");
article.id = "fixture-article";
const paragraphs = [];
for (let index = 0; index < 25; index += 1) {
    const p = document.createElement("p");
    p.textContent = "Budget supplies paragraph " + (index + 1) + " for the quarterly review.";
    article.appendChild(p);
}
app.appendChild(article);
document.body.appendChild(app);
const host = document.createElement("div");
host.className = "modal-host";
host.id = "docs-modal-container";
document.body.appendChild(host);

/* The tiny DOM keeps text nodes' text in nodeValue; the shipped module reads
 * textContent, so expose the same text there before searching. */
(function adoptText(node) {
    for (const child of node.children) {
        if (child.nodeType === 3) child._text = child.nodeValue;
        else adoptText(child);
    }
})(article);

const statuses = [];
const sandbox = {
    console,
    document,
    setTimeout: function (fn) { return 1; },
    clearTimeout: function () {},
    window: null,
};
sandbox.window = sandbox;
/* The tiny DOM has no TreeWalker; the shipped module only asks it for the
 * document-order text nodes, which is a plain DFS over nodeType 3. */
sandbox.NodeFilter = { SHOW_TEXT: 4 };
document.createTreeWalker = function (root) {
    const queue = [];
    const walk = (node) => {
        for (const child of node.children) {
            if (child.nodeType === 3) queue.push(child);
            else walk(child);
        }
    };
    walk(root);
    let index = -1;
    return {
        currentNode: null,
        nextNode: function () {
            index += 1;
            this.currentNode = queue[index] || null;
            return !!this.currentNode;
        },
    };
};
sandbox.DocsNav = {
    tr: function (key, fallback, params) {
        let text = fallback || key;
        if (params && typeof params.n !== "undefined") {
            text = text.replace("{$n}", String(params.n));
        }
        return text;
    },
    escapeHtml: function (value) {
        return String(value).replace(/[&<>"']/g, function (character) {
            return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[character];
        });
    },
    status: function (message) { statuses.push(message); },
    save: function () {},
    validateHtml: function () { return { ok: true, error: "" }; },
    getArticle: function () { return document.getElementById("fixture-article"); },
    searchScopes: function (target) {
        return Array.prototype.map.call(target.querySelectorAll("p"), function (block) {
            return { scope: "body", node: block, text: block.textContent };
        });
    },
    undoReplace: function () { return true; },
    currentMatch: function () { return null; },
    refreshPane: function () {},
    jumpTo: function () {},
};

vm.runInNewContext(fs.readFileSync(path.join(SUITE, "docs/modules/21_find_replace.js"), "utf8"), sandbox);
sandbox.DocsNav.openFindReplace();

const modal = document.querySelector("#docs-modal-container .gb-fr-dialog");
check(!!modal, "the shipped Find dialog opens");
check(!!document.querySelector("#fr-find"), "the Find input exists");
check(!!document.querySelector("#fr-replace"), "the Replace input exists");
check(!!document.querySelector("#fr-preview-btn"), "the Preview action exists");
check(!!document.querySelector("#fr-result"), "the preview region exists");
check(!!document.querySelector("#gb-fr-title"), "the dialog has its sticky title");
if (document.querySelector("#fr-find")) {
    document.querySelector("#fr-find").value = "Budget";
}
if (document.querySelector("#fr-replace")) {
    document.querySelector("#fr-replace").value = "Supplies";
}
const previewButton = document.querySelector("#fr-preview-btn");
if (previewButton) previewButton.click();
const rows = document.querySelectorAll("#fr-result .gb-fr-preview-row");
check(rows.length === 25, "Preview renders one row per matched paragraph", rows.length);
const closeButton = document.querySelector("#fr-close");
if (closeButton) closeButton.click();
check(document.querySelectorAll("#docs-modal-container .gb-fr-dialog").length === 0,
    "Close dismisses the dialog");

console.log("SKIP issue_3824_docs_mobile_find_offline: live viewport geometry at " +
    "390x844/390x390/360x300 is UAT-only; run it over CDP with Chrome/Firefox + Python " +
    "(no Playwright/Puppeteer/Selenium).");
console.log(`issue_3824_docs_mobile_find_offline: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
