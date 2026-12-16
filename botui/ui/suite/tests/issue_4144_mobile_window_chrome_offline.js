#!/usr/bin/env node
"use strict";

/*
 * #4144 — phone windows drop the desktop chrome.
 *
 * Offline contract checks over the committed compact CSS and window-manager
 * module: a compact/sheet window owns the viewport, keeps safe areas, no longer
 * reserves a title bar, border, radius, shadow, 8px inset or taskbar strip in
 * the frame, while the floating control cluster keeps close/minimize reachable
 * and the body scroll clears the taskbar and the single-app switcher.
 *
 * No server, browser, network or cargo. Run:
 *   node botui/ui/suite/tests/issue_4144_mobile_window_chrome_offline.js
 */

const fs = require("fs");
const path = require("path");
const h = require("./shared_ui_harness");

const ROOT = path.resolve(__dirname, "../../../..");
function read(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
    if (condition) {
        passed += 1;
    } else {
        failed += 1;
        console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
    }
}

/* ── tiny CSS reader (same shape as the other offline layout tests) ────── */
function closeBrace(text, openIndex) {
    let depth = 0;
    for (let i = openIndex; i < text.length; i += 1) {
        if (text[i] === "{") depth += 1;
        else if (text[i] === "}") {
            depth -= 1;
            if (depth === 0) return i;
        }
    }
    return text.length - 1;
}
function ruleBlocks(css) {
    const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
    const out = [];
    let i = 0;
    while (i < clean.length) {
        const open = clean.indexOf("{", i);
        if (open === -1) break;
        const end = closeBrace(clean, open);
        out.push({
            selector: clean.slice(i, open).replace(/\s+/g, " ").trim(),
            body: clean.slice(open + 1, end),
        });
        i = end + 1;
    }
    return out;
}
function rule(css, selector) {
    const found = ruleBlocks(css).find((item) => item.selector === selector);
    return found ? found.body : null;
}
function mediaBody(css, pattern) {
    const match = pattern.exec(css);
    if (!match) return "";
    const open = css.indexOf("{", match.index + match[0].length - 1);
    const end = closeBrace(css, open);
    return css.slice(open + 1, end);
}
function has(block, pattern, label) {
    check(block !== null && pattern.test(block), label,
        block === null ? "rule not found" : "block was: " + block.replace(/\s+/g, " ").trim());
}
function lacks(block, pattern, label) {
    check(block === null || !pattern.test(block), label,
        block === null ? "rule not found" : "unexpected: " + pattern);
}

const COMPACT_HEADER =
    'html[data-shell-mode="compact"] :is(.window-header, .window-header-glass)';
const COMPACT_FRAME =
    'html[data-shell-mode="compact"] .window-element, html[data-shell-mode="compact"] .window-element-glass';
const COMPACT_BODY =
    'html[data-shell-mode="compact"] :is(.window-element, .window-element-glass) :is(.window-body, .window-body-glass)';
const COMPACT_SINGLE_BODY =
    'html[data-shell-mode="compact"][data-gb-layout="single"] :is(.window-element, .window-element-glass) :is(.window-body, .window-body-glass)';

const bbsia = read("botui/ui/suite/desktop-inline/03_bbsia_mobile.css");
const touch = read("botui/ui/suite/css/desktop/windows-partials/03_window_touch.css");
const compact = mediaBody(bbsia, /@media\s*\(max-width:\s*768px\)\s*\{/);
const coarse = mediaBody(touch, /@media\s*\(pointer:\s*coarse\)\s*and\s*\(max-width:\s*767px\)\s*\{/);

/* ── Title row leaves the layout, controls stay reachable ─────────────── */
const header = rule(compact, COMPACT_HEADER);
check(header !== null, "compact title row rule exists");
has(header, /position:\s*absolute/, "title row is out of the document flow");
has(header, /min-height:\s*0/, "title row keeps no 52px header slot");
has(header, /display:\s*flex/, "title row lays out only its floating controls");
has(header, /padding:\s*0/, "title row drops the drawer padding");
has(header, /border:\s*0/, "title row drops the title-bar border");
has(header, /background:\s*transparent/, "title row drops the title-bar surface");
has(header, /box-shadow:\s*none/, "title row drops the title-bar shadow");
has(header, /pointer-events:\s*none/, "title row itself does not block the app body");
has(header, /top:\s*env\(safe-area-inset-top/, "floating controls honour the top safe area");
has(header, /right:\s*env\(safe-area-inset-right/, "floating controls honour the right safe area");

const title = rule(compact, 'html[data-shell-mode="compact"] :is(.window-header-lead, .window-title)');
has(title, /display:\s*none/, "title and app icon are not rendered on a phone");

const controls = rule(compact, 'html[data-shell-mode="compact"] .window-dot-controls');
has(controls, /pointer-events:\s*auto/, "close/minimize controls remain clickable");
has(controls, /background:/, "floating controls keep a readable surface");
const targets = rule(compact, 'html[data-shell-mode="compact"] .window-dot-controls > *');
has(targets, /min-width:\s*44px/, "caption controls keep 44px touch width");
has(targets, /min-height:\s*44px/, "caption controls keep 44px touch height");
has(rule(compact, 'html[data-shell-mode="compact"] .window-chat-btn-label'),
    /display:\s*none/, "the chat label does not widen the floating cluster");

/* ── Frame is edge-to-edge and chrome-free ────────────────────────────── */
const frame = rule(compact, COMPACT_FRAME);
check(frame !== null, "compact frame rule exists");
has(frame, /left:\s*env\(safe-area-inset-left/, "frame starts at the left safe area, not an 8px inset");
has(frame, /top:\s*env\(safe-area-inset-top/, "frame starts at the top safe area");
has(frame, /width:\s*calc\(100vw\s*-\s*env\(safe-area-inset-left[\s\S]*?100vw/, "frame spans the safe viewport width");
has(frame, /height:\s*calc\(100dvh\s*-\s*env\(safe-area-inset-top/, "frame reaches the viewport bottom");
has(frame, /height:\s*calc\(100vh\s*-\s*env\(safe-area-inset-top/, "frame keeps a 100vh fallback for older WebViews");
has(rule(compact, 'html[data-shell-mode="compact"] :is(.window-element, .window-element-glass) > :is(.window-statusbar, .window-status-bar, .statusbar)'),
    /display:\s*none/, "desktop status bar does not consume the phone viewport");
has(frame, /border:\s*0\s*!important/, "frame border is removed");
has(frame, /border-radius:\s*0\s*!important/, "frame radius is removed");
has(frame, /box-shadow:\s*none\s*!important/, "frame shadow is removed");
lacks(frame, /--gb-chrome-bottom/, "frame height no longer subtracts the taskbar/chrome strip");
lacks(frame, /-\s*16px/, "frame no longer keeps the 16px floating inset");
lacks(frame, /100%\s*-\s*34px/, "frame never reserves the 34px title bar again");

/* ── Body scroll clears the floating shell bars ───────────────────────── */
const body = rule(compact, COMPACT_BODY);
check(body !== null, "compact window body rule exists");
has(body, /height:\s*auto/, "body fills the chrome-free frame instead of 100% - 34px");
has(body, /padding-bottom:\s*calc\(var\(--gb-chrome-bottom[\s\S]*?env\(safe-area-inset-bottom/,
    "body scroll padding clears the taskbar and the bottom safe area");
lacks(body, /100%\s*-\s*34px/, "body no longer subtracts the title bar");
const singleBody = rule(compact, COMPACT_SINGLE_BODY);
has(singleBody, /padding-bottom:[\s\S]*?56px/, "single-app body clears the floating app switcher");
has(singleBody, /padding-bottom:[\s\S]*?env\(safe-area-inset-bottom/,
    "single-app padding also clears the bottom safe area");

check(!/calc\(52px/.test(compact), "no compact rule keeps the old 52px drawer/header offset");
check(!/100%\s*-\s*34px/.test(compact), "no compact rule reserves the 34px title bar");

/* ── Coarse-pointer sheet matches the compact contract ────────────────── */
const coarseFrame = rule(coarse, ".window-element-glass, .window-element");
check(coarseFrame !== null, "coarse-pointer sheet rule exists");
has(coarseFrame, /top:\s*env\(safe-area-inset-top/, "coarse sheet honours the top safe area");
has(coarseFrame, /left:\s*env\(safe-area-inset-left/, "coarse sheet honours the left safe area");
has(coarseFrame, /width:\s*calc\(100vw/, "coarse sheet spans the viewport width");
has(coarseFrame, /height:\s*calc\(100dvh/, "coarse sheet reaches the viewport bottom");
has(coarseFrame, /height:\s*calc\(100vh/, "coarse sheet keeps a 100vh fallback");
has(coarseFrame, /border-radius:\s*0\s*!important/, "coarse sheet drops the frame radius");
has(coarseFrame, /box-shadow:\s*none\s*!important/, "coarse sheet drops the frame shadow");
lacks(coarseFrame, /--gb-chrome-bottom/, "coarse sheet height no longer subtracts the taskbar");
lacks(coarseFrame, /calc\(100vw\s*-\s*16px\)/, "coarse sheet no longer keeps the 16px inset");

/* ── Desktop path stays unchanged ─────────────────────────────────────── */
const mediaAt = /@media\s*\(max-width:\s*768px\)/.exec(bbsia);
const beforeCompact = mediaAt ? bbsia.slice(0, mediaAt.index) : bbsia;
check(!/\.window-element/.test(beforeCompact),
    "every window rule in this file stays inside the compact media query");
check(/@media\s*\(pointer:\s*coarse\)\s*and\s*\(max-width:\s*767px\)/.test(touch),
    "the coarse-pointer frame rule stays phone-only");

/* ── Window-manager sheet geometry matches the CSS ────────────────────── */
const compactJs = read("botui/ui/suite/js/window-manager/09_compact_split.js");
check(!compactJs.includes("SWITCHER_SPACE"),
    "compact layout no longer reserves a fixed 56px switcher strip in the frame");
const applyAt = compactJs.indexOf("_applyCompactSheet(id) {");
const applyEnd = compactJs.indexOf("\n    },", applyAt);
const apply = applyAt >= 0 && applyEnd > applyAt ? compactJs.slice(applyAt, applyEnd) : "";
check(apply.length > 0, "the shipped _applyCompactSheet implementation is present");
check(/Math\.max\(160,\s*b\.width\)/.test(apply),
    "sheet width uses the full viewport bounds");
check(/b\.height\s*\+\s*b\.margin\s*\*\s*2/.test(apply),
    "sheet height restores the margin the bounds already removed");
check(/el\.style\.left\s*=\s*"0px"/.test(apply), "sheet is pinned to the left edge");
check(/el\.style\.top\s*=\s*"0px"/.test(apply), "sheet is pinned to the top edge");
check(!/b\.width\s*-\s*b\.margin/.test(apply), "sheet width no longer subtracts the 8px margin");

/* Functional proof: a 390x844 phone at the taskbar edge lands at 0/0/390/720. */
try {
    const doc = h.makeDocument();
    const sandbox = h.makeSandbox(doc);
    const methods = {};
    function WindowManager() {}
    sandbox.context.__GBWindowManager = {
        WindowManager: WindowManager,
        defineMethods: function (_proto, set) {
            Object.keys(set).forEach(function (key) { methods[key] = set[key]; });
        },
        LAYOUT_LIMITS: { divider: 8, minPaneWidth: 300, minPaneHeight: 360, appMinimums: {} },
    };
    h.load("js/window-manager/09_compact_split.js", sandbox);
    const el = doc.createElement("div");
    el.id = "window-drive";
    doc.body.appendChild(el);
    const manager = {
        _viewportBounds: function () {
            return { margin: 8, top: 8, width: 390, height: 704 };
        },
        _syncWindowWidthState: function () {},
    };
    methods._applyCompactSheet.call(manager, "drive");
    check(el.style.left === "0px", "runtime sheet left is 0px (got " + el.style.left + ")");
    check(el.style.top === "0px", "runtime sheet top is 0px (got " + el.style.top + ")");
    check(el.style.width === "390px", "runtime sheet fills 390px (got " + el.style.width + ")");
    check(el.style.height === "720px",
        "runtime sheet fills the 720px workspace with no 56px reserve (got " + el.style.height + ")");
    check(el.style.maxWidth === "390px" && el.style.maxHeight === "720px",
        "runtime max bounds match the chrome-free sheet");
    check(el.classList.contains("gb-window-sheet"),
        "runtime window keeps the sheet class used by the compact CSS");
} catch (error) {
    check(false, "runtime sheet geometry executes offline", error && error.stack ? error.stack : error);
}

/* #4184 — desktop caption controls are larger and have a comfortable target. */
const winRoot = read("botui/ui/suite/css/desktop/windows-partials/01_root.css");
const winDot = read("botui/ui/suite/css/desktop/windows-partials/02_window-dot.css");
check(/--win-control-w:\s*44px/.test(winRoot), "caption controls are 44px wide");
check(/--win-control-h:\s*36px/.test(winRoot), "desktop caption controls are at least 36px tall");
check(/font-size:\s*17px/.test(winDot) && /font-size:\s*16px/.test(winDot),
    "caption glyphs are visibly larger");
check(/pointer:\s*coarse\)[\s\S]*?\.window-dot[\s\S]*?min-height:\s*44px/.test(winDot),
    "coarse-pointer caption controls reach 44px");
check(/\.window-dot:focus-visible[\s\S]*?outline:\s*2px solid/.test(winDot),
    "caption controls keep a visible focus ring");

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
