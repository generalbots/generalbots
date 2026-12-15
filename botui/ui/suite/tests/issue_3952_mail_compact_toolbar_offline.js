#!/usr/bin/env node
"use strict";

/*
 * #3952 — a 550px Mail surface beside a document keeps search, the
 * reading-pane toggle and refresh reachable, with 44px targets and no
 * horizontal overflow. The phone drawer (#3814) and the shared pane contract
 * (#3666) are separate; this file only exercises the compact desk toolbar.
 *
 * Live pixel measurement is UAT-only (Chrome/Firefox over CDP, no Playwright).
 * Here the shipped mail CSS is resolved through @import/@media/@container in
 * Node, then the compact row is measured arithmetically at:
 *
 *   550px surface, 1363px viewport, rail expanded (224px)  → mail-main 326px
 *   390px viewport, phone shell (rail off-canvas)          → mail-main 390px
 *
 * The assertions pin the #3952 fix: the toolbar wraps, search takes its own
 * line at the content width, the action group may wrap but never exceeds the
 * line, and reader/refresh/help are 44x44 inside that budget.
 *
 * No server, browser, cargo or network.
 * Run: node botui/ui/suite/tests/issue_3952_mail_compact_toolbar_offline.js
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const MANIFEST = path.join(SUITE, "mail/mail.css");
const MAIL_LAYOUT_JS = path.join(SUITE, "mail/mail-layout.js");
const MAIL_UI_JS = path.join(SUITE, "mail/modules/12_mail_ui.js");

let passed = 0;
let failed = 0;
function check(condition, label, detail) {
    if (condition) {
        passed += 1;
        return;
    }
    failed += 1;
    console.error("FAIL:", label, detail === undefined ? "" : JSON.stringify(detail));
}

/* ── CSS loading: follow @import and keep source order ─────────────────── */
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

function px(value) {
    const match = /^(-?[\d.]+)px$/.exec(norm(value));
    return match ? Number(match[1]) : NaN;
}

function mediaAllows(prelude, view) {
    const maxW = /max-width:\s*([\d.]+)px/.exec(prelude);
    const minW = /min-width:\s*([\d.]+)px/.exec(prelude);
    const maxH = /max-height:\s*([\d.]+)px/.exec(prelude);
    const minH = /min-height:\s*([\d.]+)px/.exec(prelude);
    if (maxW && view.width > Number(maxW[1])) return false;
    if (minW && view.width < Number(minW[1])) return false;
    if (maxH && view.height > Number(maxH[1])) return false;
    if (minH && view.height < Number(minH[1])) return false;
    return true;
}

function containerAllows(prelude, view) {
    const condition = /@container\b[^(]*\(([^)]*)\)/.exec(prelude);
    if (!condition) return true;
    const maxW = /max-(?:inline-)?(?:size|width):\s*([\d.]+)px/.exec(condition[1]);
    const minW = /min-(?:inline-)?(?:size|width):\s*([\d.]+)px/.exec(condition[1]);
    if (maxW && view.containerWidth > Number(maxW[1])) return false;
    if (minW && view.containerWidth < Number(minW[1])) return false;
    return true;
}

function specificity(part) {
    const ids = (part.match(/#[\w-]+/g) || []).length;
    const classes = (part.match(/\.[\w-]+|\[[^\]]+\]|:(?!:)[\w-]+/g) || []).length;
    const elements = (part.match(/(?:^|[\s>+~])[a-zA-Z][\w-]*/g) || []).length;
    return ids * 100 + classes * 10 + elements;
}

function declarations(body) {
    const out = Object.create(null);
    for (const piece of body.split(";")) {
        const colon = piece.indexOf(":");
        if (colon <= 0) continue;
        out[norm(piece.slice(0, colon)).toLowerCase()] = norm(piece.slice(colon + 1));
    }
    return out;
}

/* Cascade of every rule that exactly names one of the queried selectors.
 * Several selectors can be given when an element is styled by more than one
 * shipped compound (e.g. `.mail-toolbar .mail-mobile-actions` plus the base
 * `.mail-mobile-actions` hide rule). */
function resolveRules(rules, view, selectors) {
    const wanted = (Array.isArray(selectors) ? selectors : [selectors]).map(norm);
    const result = Object.create(null);
    const winners = Object.create(null);
    const walk = (list) => {
        for (const rule of list) {
            if (rule.prelude.charAt(0) === "@") {
                if (/^@media/.test(rule.prelude) && mediaAllows(rule.prelude, view)) {
                    walk(rule.children);
                } else if (/^@container/.test(rule.prelude) && containerAllows(rule.prelude, view)) {
                    walk(rule.children);
                }
                continue;
            }
            for (const part of rule.prelude.split(",")) {
                const candidate = norm(part);
                if (!wanted.includes(candidate)) continue;
                const score = specificity(candidate);
                for (const [property, value] of Object.entries(declarations(rule.body))) {
                    if (winners[property] !== undefined && winners[property] > score) continue;
                    winners[property] = score;
                    result[property] = value;
                }
            }
        }
    };
    walk(rules);
    return result;
}

function stylesheet(file) {
    const out = [];
    const walk = (text) => {
        for (const block of blocks(text)) {
            if (block.prelude.charAt(0) === "@") {
                out.push({ prelude: norm(block.prelude), children: [] });
                const group = out[out.length - 1];
                const nested = [];
                const collect = (inner) => {
                    for (const child of blocks(inner)) {
                        if (child.prelude.charAt(0) === "@") {
                            const node = { prelude: norm(child.prelude), children: [] };
                            nested.push(node);
                            collect(child.body);
                            node.children = nested.splice(0, nested.length);
                        } else {
                            nested.push({ prelude: child.prelude, body: child.body });
                        }
                    }
                };
                collect(block.body);
                group.children = nested;
                continue;
            }
            out.push({ prelude: norm(block.prelude), body: block.body });
        }
    };
    walk(readCss(file));
    return out;
}

const RULES = stylesheet(MANIFEST);
const layoutJs = fs.readFileSync(MAIL_LAYOUT_JS, "utf8");
const uiJs = fs.readFileSync(MAIL_UI_JS, "utf8");

const DESKTOP_550 = { width: 1363, height: 936, containerWidth: 550 - 224 };
const PHONE_390 = { width: 390, height: 844, containerWidth: 390 };

function css(view, ...selectors) {
    return resolveRules(RULES, view, selectors);
}

/* ── 1. 550px surface: the compact wrap owns the toolbar ──────────────── */
const toolbar = css(DESKTOP_550, ".mail-toolbar");
check(toolbar["flex-wrap"] === "wrap", "550px toolbar wraps instead of pushing commands out", toolbar);
check(norm(toolbar.gap || "") === "6px", "550px toolbar uses the compact 6px command spacing", toolbar);
check(toolbar["min-inline-size"] === "0", "550px toolbar can shrink to the content width", toolbar);

const current = css(DESKTOP_550, ".mail-toolbar .mail-current");
check(current.flex === "1 1 6rem", "550px folder title keeps a 6rem first-line budget", current);
check(current["min-inline-size"] === "0", "550px folder title can shrink instead of clipping actions", current);

const actions = css(DESKTOP_550, ".mail-toolbar .mail-toolbar-actions");
check(actions["flex-wrap"] === "wrap", "550px command group may wrap inside its line", actions);
check(actions["max-inline-size"] === "100%", "550px command group is capped at the content width", actions);

const searchBox = css(DESKTOP_550, ".mail-toolbar .search-box");
check(searchBox.order === "3", "550px search moves after the commands", searchBox);
check(/1 1 100%/.test(searchBox.flex || ""), "550px search takes the full content width on its own line", searchBox);
check(searchBox["min-inline-size"] === "0", "550px search may shrink instead of overflowing", searchBox);
check(searchBox["box-sizing"] === "border-box", "550px search width includes its padding and border", searchBox);

/* ── 2. 550px surface: 44px targets fit inside the measured budget ────── */
const compactButton = css(DESKTOP_550, ".mail-toolbar .mail-toolbar-actions .icon-btn",
    ".mail-toolbar-actions .icon-btn");
check(px(compactButton["inline-size"] || compactButton.width) === 44,
    "550px toolbar command is 44px wide", compactButton);
check(px(compactButton["block-size"] || compactButton.height) === 44,
    "550px toolbar command is 44px tall", compactButton);
check(px(compactButton["min-inline-size"]) === 44 && px(compactButton["min-block-size"]) === 44,
    "550px toolbar command keeps a 44px minimum target", compactButton);
check(compactButton["box-sizing"] === "border-box",
    "550px 44px command includes its border and padding", compactButton);

const compactFilter = css(DESKTOP_550, ".mail-toolbar .search-box .btn-icon");
check(px(compactFilter["inline-size"] || compactFilter.width) === 44,
    "550px search filter is a 44px target", compactFilter);
check(compactFilter["box-sizing"] === "border-box",
    "550px 44px search filter includes its border and padding", compactFilter);

const railWidth = px(norm(css(DESKTOP_550, ".mail-layout")["grid-template-columns"] || "").split(/\s+/)[0]);
const padding = norm(toolbar.padding || "").split(/\s+/);
const toolbarPadInline = padding.length === 1 ? px(padding[0]) : padding.length === 2 ? px(padding[1]) : px(padding[3]);
const contentWidth = DESKTOP_550.containerWidth - 2 * toolbarPadInline;
const buttonCount = 4; /* density · reader · refresh · shortcuts */
const actionGap = px(norm(actions.gap || "").split(/\s+/)[0]);
const actionGroup = buttonCount * 44 + (buttonCount - 1) * actionGap;
const currentBasis = 6 * 16;
const firstLine = currentBasis + px(norm(toolbar.gap || "").split(/\s+/)[0]) + actionGroup;
check(railWidth === 224, "550px surface keeps the 224px expanded rail", railWidth);
check(contentWidth === 302, "550px content box is 302px after the toolbar padding", contentWidth);
check(actionGroup === 194, "550px action group measures 194px at 44px + 6px gaps", actionGroup);
check(firstLine <= contentWidth,
    "550px folder + 44px commands fit the first line", { firstLine, contentWidth });
check(/1 1 100%/.test(searchBox.flex || "") && contentWidth > 240,
    "550px search line stays wide enough to type in", { contentWidth });
const mobileActions = css(DESKTOP_550, ".mail-toolbar .mail-mobile-actions", ".mail-mobile-actions");
check(mobileActions.display === "none",
    "550px desk surface does not duplicate the phone drawer toggle", mobileActions);

/* ── 3. Grid contract: no fixed column can exceed the surface ─────────── */
const layout = css(DESKTOP_550, ".mail-layout");
check(/minmax\(0(?:px)?,\s*1fr\)/.test(layout["grid-template-columns"] || ""),
    "550px grid uses 224px + minmax(0, 1fr), so the main column can shrink", layout);
check(!/\b(?:260px|380px)\b/.test(layout["grid-template-columns"] || ""),
    "550px grid no longer carries the fixed 260/380 desk columns", layout);

/* ── 4. 390px phone: same wrap, phone shell, 44px drawer ──────────────── */
const phoneToolbar = css(PHONE_390, ".mail-toolbar");
check(phoneToolbar["flex-wrap"] === "wrap", "390px toolbar wraps", phoneToolbar);
const phoneLayout = css(PHONE_390, ".mail-layout");
check(/minmax\(0(?:px)?,\s*1fr\)/.test(phoneLayout["grid-template-columns"] || "") &&
    !/224px/.test(phoneLayout["grid-template-columns"] || ""),
    "390px layout is one shrinking column, rail off-canvas", phoneLayout);
const phoneMobile = css(PHONE_390, ".mail-toolbar .mail-mobile-actions", ".mail-mobile-actions");
check(phoneMobile.display === "flex", "390px keeps the mailbox toggle in the visible toolbar", phoneMobile);
const drawer = css(PHONE_390, ".mail-drawer-toggle");
check(px(drawer.width) === 44 && px(drawer.height) === 44,
    "390px mailbox drawer toggle is a 44px target", drawer);

const phoneContent = PHONE_390.containerWidth - 2 * toolbarPadInline;
const phoneFirstLine = currentBasis + 6 + actionGroup + 6 + 44;
check(phoneFirstLine <= phoneContent,
    "390px folder + commands + drawer fit one line", { phoneFirstLine, phoneContent });
const phoneButton = css(PHONE_390, ".mail-toolbar .mail-toolbar-actions .icon-btn",
    ".mail-toolbar-actions .icon-btn");
check(phoneButton["inline-size"] === "44px", "390px toolbar commands stay 44px", phoneButton);

/* ── 5. Above the container threshold the desk row is compact again ───── */
const WIDE_DESK = { width: 1363, height: 936, containerWidth: 641 };
check(css(WIDE_DESK, ".mail-toolbar")["flex-wrap"] !== "wrap",
    "the wrap is container-scoped, not a permanent tall toolbar", css(WIDE_DESK, ".mail-toolbar"));
const wideButton = css(WIDE_DESK, ".mail-toolbar .mail-toolbar-actions .icon-btn",
    ".mail-toolbar-actions .icon-btn");
check(px(wideButton.width) === 30,
    "above 640px the dense 30px desk target returns", wideButton);

/* ── 6. Presence: markup, accessible names and handlers are unchanged ─── */
check(/id="mail-reader-toggle"/.test(layoutJs) && /mail-reading-pane-hide/.test(layoutJs),
    "reading-pane toggle is present with its accessible name");
check(/onclick="refreshMailList\(\)"/.test(layoutJs) && /data-i18n-title="mail-refresh"/.test(layoutJs),
    "refresh command is present in the toolbar");
check(/data-i18n-title="mail-shortcuts-title"/.test(layoutJs), "keyboard help stays in the toolbar");
check(/type="search" id="email-search"/.test(layoutJs) && /data-i18n-aria-label="mail-placeholder-search-emails"/.test(layoutJs),
    "search field keeps its label and identity");
check(uiJs.includes("mail-reader-toggle") && uiJs.includes("applyReader("),
    "reading-pane toggle still drives applyReader");
check(/function refreshMailList\(/.test(
    fs.readFileSync(path.join(SUITE, "mail/modules/02_panels_compose.js"), "utf8")),
    "refresh still resolves to the shipped refreshMailList");

/* ── report ───────────────────────────────────────────────────────────── */
console.log("issue_3952_mail_compact_toolbar: " + passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
