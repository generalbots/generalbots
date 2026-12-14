#!/usr/bin/env node
"use strict";

/*
 * #3795 — Sheets mobile: Files and Panels disappeared together with the
 * sidebar toggle between the 760px drawer and the 820px a11y hide rule.
 * Offline CSS/geometry contract: resolves the shipped stylesheet cascade,
 * drives 05_mobile.js at 360px (open/close/reopen) and asserts Files/Panels
 * stay reachable at 360/390 and in the 761–820 regression window, with 44px
 * targets, one drawer scroll owner and no overlap.
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3795_sheets_mobile_panels_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");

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

function read(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function splitTopLevel(text, separator) {
    const out = [];
    let buffer = "";
    let depth = 0;
    let quote = null;
    for (const character of String(text)) {
        if (quote) {
            buffer += character;
            if (character === quote) quote = null;
            continue;
        }
        if (character === '"' || character === "'") {
            quote = character;
            buffer += character;
            continue;
        }
        if (character === "(" || character === "[") depth += 1;
        if (character === ")" || character === "]") depth -= 1;
        if (character === separator && depth === 0) {
            out.push(buffer);
            buffer = "";
            continue;
        }
        buffer += character;
    }
    if (buffer.trim()) out.push(buffer);
    return out;
}

function matchingBrace(text, open) {
    let depth = 0;
    for (let i = open; i < text.length; i += 1) {
        if (text[i] === "{") depth += 1;
        else if (text[i] === "}") {
            depth -= 1;
            if (depth === 0) return i;
        }
    }
    return text.length - 1;
}

function parseDeclarations(body) {
    const declarations = [];
    splitTopLevel(body, ";").forEach((chunk) => {
        const colon = chunk.indexOf(":");
        if (colon === -1) return;
        const prop = chunk.slice(0, colon).trim().toLowerCase();
        let value = chunk.slice(colon + 1).trim();
        const important = /!important\s*$/i.test(value);
        if (important) value = value.replace(/!important\s*$/i, "").trim();
        if (prop && value) declarations.push({ prop, value, important });
    });
    return declarations;
}

function flattenRules(css, media, out, file) {
    const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
    let index = 0;
    while (index < clean.length) {
        const open = clean.indexOf("{", index);
        if (open === -1) break;
        const close = matchingBrace(clean, open);
        let prelude = clean.slice(index, open);
        const semicolon = prelude.lastIndexOf(";");
        if (semicolon !== -1) prelude = prelude.slice(semicolon + 1);
        prelude = prelude.trim();
        const body = clean.slice(open + 1, close);
        if (!prelude) {
            index = close + 1;
            continue;
        }
        if (/^@media\b/i.test(prelude)) {
            flattenRules(body, media.concat(prelude.replace(/^@media\s*/i, "").trim()), out, file);
        } else if (!/^@/i.test(prelude)) {
            const declarations = parseDeclarations(body);
            splitTopLevel(prelude, ",").forEach((rawSelector) => {
                const selector = rawSelector.trim();
                if (selector) out.push({ selector, declarations, media, file, order: out.length });
            });
        }
        index = close + 1;
    }
}

function mediaFeatureMatches(feature, context) {
    const text = feature.trim().toLowerCase();
    if (!text || text === "screen" || text === "only screen" || text === "all") return true;
    if (text === "print") return false;
    let match = /^\(\s*(max|min)-width\s*:\s*([\d.]+)px\s*\)$/.exec(text);
    if (match) return match[1] === "max" ? context.width <= Number(match[2]) : context.width >= Number(match[2]);
    match = /^\(\s*pointer\s*:\s*(coarse|fine)\s*\)$/.exec(text);
    if (match) return match[1] === "coarse" ? context.coarsePointer : !context.coarsePointer;
    return false; // hover/forced-colors/prefers-* never match the static fixture
}

function mediaMatches(queries, context) {
    return queries.every((query) => {
        return splitTopLevel(query, ",").some((alternative) => {
            const parts = alternative.trim().toLowerCase().split(/\s+and\s+/);
            return parts.every((part) => mediaFeatureMatches(part, context));
        });
    });
}

function selectorMatches(element, selector) {
    try { return element.matches(selector); } catch (error) { return false; }
}

function specificity(selector) {
    const ids = (selector.match(/#[\w-]+/g) || []).length;
    const classes = (selector.match(/\.[\w-]+/g) || []).length;
    const attributes = (selector.match(/\[[^\]]*\]/g) || []).length;
    const pseudoClasses = (selector.match(/:(?!:)[a-z-]+/gi) || []).length;
    const types = (selector.match(/(?:^|[\s>+~])[a-z][\w-]*/gi) || []).length;
    return ids * 10000 + (classes + attributes + pseudoClasses) * 100 + types;
}

function parseInlineStyle(element) {
    const style = element.getAttribute("style") || "";
    const declarations = {};
    splitTopLevel(style, ";").forEach((chunk) => {
        const colon = chunk.indexOf(":");
        if (colon === -1) return;
        declarations[chunk.slice(0, colon).trim().toLowerCase()] = chunk.slice(colon + 1).trim();
    });
    return declarations;
}

function outranks(candidate, current) {
    return !current || candidate.score[0] > current.score[0] ||
        (candidate.score[0] === current.score[0] && candidate.score[1] >= current.score[1]);
}

function createCascade(rules) {
    function valueOf(element, property, context) {
        const target = property.toLowerCase();
        let bestImportant = null;
        let bestNormal = null;
        for (const rule of rules) {
            if (!mediaMatches(rule.media, context)) continue;
            if (!selectorMatches(element, rule.selector)) continue;
            rule.declarations.forEach((declaration, index) => {
                if (declaration.prop !== target) return;
                const candidate = {
                    value: declaration.value,
                    score: [specificity(rule.selector), rule.order, index],
                };
                if (declaration.important) {
                    if (outranks(candidate, bestImportant)) bestImportant = candidate;
                } else if (outranks(candidate, bestNormal)) {
                    bestNormal = candidate;
                }
            });
        }
        const inline = parseInlineStyle(element);
        if (bestImportant) return bestImportant.value;
        if (inline[target] !== undefined) return inline[target];
        return bestNormal ? bestNormal.value : null;
    }

    function rendered(element, context) {
        let node = element;
        while (node && node.nodeType === 1) {
            const display = valueOf(node, "display", context);
            if (display === "none") return false;
            const visibility = valueOf(node, "visibility", context);
            if (visibility === "hidden" || visibility === "collapse") return false;
            node = node.parentNode;
        }
        return true;
    }

    return { valueOf, rendered };
}

function pxValue(value, viewportWidth) {
    if (!value) return NaN;
    const text = String(value).trim();
    const min = /^min\(\s*([\d.]+)vw\s*,\s*([\d.]+)px\s*\)$/i.exec(text);
    if (min) return Math.min(Number(min[1]) * viewportWidth / 100, Number(min[2]));
    if (/^-?[\d.]+px$/i.test(text)) return parseFloat(text);
    if (/^[\d.]+vw$/i.test(text)) return parseFloat(text) * viewportWidth / 100;
    return NaN;
}

/* ─────────────────────────────────────────────────────────────────────────
 * Load the shipped markup and its linked CSS in original order.
 * ───────────────────────────────────────────────────────────────────────── */

function linkedStylesheets(html) {
    return (html.match(/<link\b[^>]*>/gi) || [])
        .filter((tag) => /\brel\s*=\s*["']?stylesheet/i.test(tag))
        .map((tag) => /\bhref\s*=\s*["']([^"']+)["']/i.exec(tag))
        .filter(Boolean)
        .map((match) => match[1].split("?")[0]);
}

function resolveSuiteHref(href) {
    if (href.startsWith("/suite/")) return path.join(SUITE, href.slice("/suite/".length));
    return href.startsWith("./") ? path.join(SUITE, href.slice(2)) : null;
}

function main() {
    const sheetHtml = read("botui/ui/suite/sheet/sheet.html");
    const stylesheets = linkedStylesheets(sheetHtml);
    const contextCssIndex = stylesheets.indexOf("/suite/sheet/css/04_context_menus.css");
    const a11yCssIndex = stylesheets.indexOf("/suite/sheet/css/08_a11y.css");
    check(contextCssIndex !== -1 && a11yCssIndex !== -1,
        "sheet.html still links the drawer (04) and a11y (08) stylesheets");
    check(contextCssIndex !== -1 && a11yCssIndex !== -1 && contextCssIndex < a11yCssIndex,
        "the a11y stylesheet still loads after the drawer contract");

    const rules = [];
    for (const href of stylesheets) {
        const file = resolveSuiteHref(href);
        if (!file || !fs.existsSync(file)) continue;
        flattenRules(fs.readFileSync(file, "utf8"), [], rules, href);
    }
    /* Only rules that can touch the owned nodes; the mini-DOM selector matcher
       handles their descendant id/class/attribute forms. */
    const relevant = rules.filter((rule) =>
        /(sheet-sidebar|gb-mobile-sidebar|sidebar-tabs|sidebar-content|sidebar-tab\b|sidebar-panel-btn|ss-sidebar-body|sheet-main)/.test(rule.selector));
    const cascade = createCascade(relevant);

    /* ── shipped markup: the sidebar owns both paths ───────────────────── */
    const aside = /<aside\b[^>]*id="sheet-sidebar"[\s\S]*?<\/aside>/i.exec(sheetHtml);
    const toggle = /<button\b[^>]*id="sheetSidebarToggle"[\s\S]*?<\/button>/i.exec(sheetHtml);
    const backdrop = /<div\b[^>]*class="[^"]*sheet-backdrop[^"]*"[^>]*>/i.exec(sheetHtml);
    check(!!aside && /id="sheet-sidebar"/.test(aside[0]),
        "sheet.html still ships the owned sidebar");
    check(!!toggle && /aria-controls="sheet-sidebar"/.test(toggle[0]),
        "the toolbar toggle still declares the sidebar it controls");
    check(!!backdrop, "the drawer still has a dismiss backdrop");
    check((sheetHtml.match(/class="sidebar-panel-btn"/g) || []).length === 9,
        "all nine panel shortcuts stay in the shipped Panels pane");

    /* ── the cascade at the widths named by the issue ──────────────────── */
    const doc = createDocument();
    doc.body.innerHTML =
        `<div class="gb-app sheet-app" id="sheet-app"><div class="sheet-toolbar" role="toolbar">` +
        `<div class="toolbar-left">${toggle ? toggle[0] : ""}</div></div>` +
        `<div class="sheet-main">${backdrop ? backdrop[0] : ""}${aside ? aside[0] : ""}` +
        `<div class="sheet-content" id="sheet-content"></div></div></div>`;

    const app = doc.getElementById("sheet-app");
    const main = doc.querySelector(".sheet-main");
    const sidebar = doc.getElementById("sheet-sidebar");
    const toolbarToggle = doc.getElementById("sheetSidebarToggle");
    const closeButton = doc.getElementById("sheetSidebarClose");
    const filesContent = doc.getElementById("sidebar-files");
    const panelsContent = doc.getElementById("sidebar-panels");
    const filesTab = doc.querySelector('[data-sidebar-tab="files"]');
    const panelsTab = doc.querySelector('[data-sidebar-tab="panels"]');

    /* The shipped Files pane is rendered by 01_sidebar_a.js with an inline
       max-height scroller. Mirror that one node so the CSS contract can
       neutralise the nested scroller without loading the network module. */
    if (filesContent) {
        filesContent.innerHTML =
            '<div class="ss-sidebar">' +
            '<div class="ss-sidebar-header">My Sheets</div>' +
            '<div class="ss-sidebar-body" style="padding:8px;display:flex;flex-direction:column;gap:8px;' +
            'max-height:calc(100vh - 200px);overflow-y:auto;">' +
            '<div class="ss-metadata-card">Quarterly plan</div>' +
            "</div></div>";
    }

    check(!!app && !!main && !!sidebar && !!toolbarToggle && !!closeButton &&
        !!filesContent && !!panelsContent && !!filesTab && !!panelsTab,
        "the shipped markup produced a complete sidebar fixture");

    const at = (width) => ({ width, coarsePointer: true });

    function assertReachable(width) {
        const context = at(width);
        const closedToggle = cascade.rendered(toolbarToggle, context);
        const closedSidebar = cascade.rendered(sidebar, context);
        check(closedToggle || closedSidebar,
            "at " + width + "px Files/Panels are never removed together with the toggle",
            "toggle=" + closedToggle + " sidebar=" + closedSidebar);
        if (width <= 760) {
            check(closedToggle, "at " + width + "px the sidebar toggle is the visible way in");
        } else {
            check(closedSidebar, "at " + width + "px the persistent sidebar keeps Files/Panels open");
            const widthValue = cascade.valueOf(sidebar, "width", context);
            check(pxValue(widthValue, width) >= 140,
                "at " + width + "px the persistent sidebar keeps a usable width", String(widthValue));
        }
    }

    /* Closed drawer: the toggle must be the remaining path in. */
    [360, 390].forEach((width) => {
        main.classList.remove("sidebar-open");
        toolbarToggle.setAttribute("aria-expanded", "false");
        assertReachable(width);
        const context = at(width);
        check(pxValue(cascade.valueOf(toolbarToggle, "width", context), width) >= 44 &&
            pxValue(cascade.valueOf(toolbarToggle, "height", context), width) >= 44,
            "at " + width + "px the sidebar toggle is a 44x44 target",
            String(cascade.valueOf(toolbarToggle, "width", context)) + " x " +
            String(cascade.valueOf(toolbarToggle, "height", context)));
        check(pxValue(cascade.valueOf(closeButton, "width", context), width) >= 44 &&
            pxValue(cascade.valueOf(closeButton, "height", context), width) >= 44,
            "at " + width + "px the drawer close control is a 44x44 target");
    });

    /* The regression window and the widths either side of it. */
    [761, 768, 800, 820, 821].forEach((width) => {
        main.classList.remove("sidebar-open");
        assertReachable(width);
    });

    /* ── drive the shipped 05_mobile.js toggle at 360 ──────────────────── */
    const sandbox = {
        console,
        document: doc,
        setTimeout(fn) { fn(); return 1; },
        clearTimeout() {},
        matchMedia() { return { matches: true }; },
        addEventListener() {},
    };
    sandbox.window = sandbox;
    const mobileJs = read("botui/ui/suite/sheet/sheet-inline/05_mobile.js");
    vm.runInNewContext(mobileJs, sandbox);

    const context360 = at(360);
    check(main.classList.contains("sidebar-open") === false, "the 360px drawer starts closed");
    toolbarToggle.click();
    check(main.classList.contains("sidebar-open"), "the 360px toggle opens the drawer");
    check(toolbarToggle.getAttribute("aria-expanded") === "true",
        "the 360px toggle reports aria-expanded=true when open");
    check(cascade.rendered(sidebar, context360),
        "at 360px the sidebar (and its Files/Panels tabs) is rendered after toggling");
    check(cascade.rendered(filesTab, context360) && cascade.rendered(panelsTab, context360),
        "at 360px both Files and Panels are reachable after toggling");
    check(/Files/.test(filesTab.textContent) && /Panels/.test(panelsTab.textContent),
        "the 360px reachable tabs still carry the Files and Panels labels");
    check(cascade.valueOf(filesTab, "min-height", context360) === "44px" &&
        cascade.valueOf(panelsTab, "min-height", context360) === "44px",
        "the 360px Files and Panels tabs are 44px targets",
        String(cascade.valueOf(filesTab, "min-height", context360)) + " / " +
        String(cascade.valueOf(panelsTab, "min-height", context360)));
    const panelButtons = panelsContent.querySelectorAll(".sidebar-panel-btn");
    check(panelButtons.length === 9 && panelButtons.every(
        (button) => cascade.valueOf(button, "min-height", context360) === "44px"),
        "every one of the nine panel shortcuts stays a 44px target at 360px");

    /* ── drawer geometry at 360 and 390 ────────────────────────────────── */
    [360, 390].forEach((width) => {
        const context = at(width);
        main.classList.add("sidebar-open");
        const sidebarWidth = pxValue(cascade.valueOf(sidebar, "width", context), width);
        const toggleWidth = pxValue(cascade.valueOf(toolbarToggle, "width", context), width);
        const toolbarHeight = 52; // .sheet-toolbar min-height
        const toggleTop = (toolbarHeight - toggleWidth) / 2;
        const toggleBottom = toggleTop + toggleWidth;
        const mainTop = toolbarHeight; // .sheet-app is a flex column; main follows the toolbar

        check(isFinite(sidebarWidth) && sidebarWidth > 0 && sidebarWidth <= width &&
            width - sidebarWidth >= toggleWidth,
            "at " + width + "px the open drawer fits the viewport and leaves room for the 44px toggle",
            "drawer=" + sidebarWidth + " viewport=" + width);
        check(cascade.valueOf(sidebar, "position", context) === "absolute",
            "at " + width + "px the drawer overlays the grid instead of shrinking it");
        check(toggleBottom <= mainTop,
            "at " + width + "px the toolbar toggle never overlaps the drawer",
            "toggleBottom=" + toggleBottom + " drawerTop=" + mainTop);

        const closeWidth = pxValue(cascade.valueOf(closeButton, "width", context), width);
        const tabWidth = (sidebarWidth - closeWidth) / 2;
        check(tabWidth >= 44,
            "at " + width + "px each of the two 44px tabs fits beside the close control",
            "tabWidth=" + tabWidth.toFixed(1));
    });

    /* ── one scroll owner and one pinned tab strip ─────────────────────── */
    const scrollContext = at(360);
    const sidebarOverflow = cascade.valueOf(sidebar, "overflow", scrollContext) ||
        cascade.valueOf(sidebar, "overflow-y", scrollContext);
    check(/hidden/.test(String(sidebarOverflow)),
        "the drawer itself does not compete for vertical scrolling", String(sidebarOverflow));
    check(/auto|scroll/.test(String(cascade.valueOf(filesContent, "overflow-y", scrollContext))),
        "the Files pane is the single scroll owner", String(cascade.valueOf(filesContent, "overflow-y", scrollContext)));
    check(/auto|scroll/.test(String(cascade.valueOf(panelsContent, "overflow-y", scrollContext))),
        "the Panels pane is a scroll owner", String(cascade.valueOf(panelsContent, "overflow-y", scrollContext)));
    check(String(cascade.valueOf(filesTab.parentNode, "flex", scrollContext)).startsWith("0 0 auto"),
        "the tab strip stays pinned above the scrolling pane",
        String(cascade.valueOf(filesTab.parentNode, "flex", scrollContext)));
    const filesBody = filesContent.querySelector(".ss-sidebar-body");
    check(!!filesBody && /none/.test(String(cascade.valueOf(filesBody, "max-height", scrollContext))) &&
        /visible/.test(String(cascade.valueOf(filesBody, "overflow-y", scrollContext))),
        "the Files markup's nested scroller is neutralised inside the drawer",
        filesBody ? String(cascade.valueOf(filesBody, "max-height", scrollContext)) + " / " +
            String(cascade.valueOf(filesBody, "overflow-y", scrollContext)) : "no .ss-sidebar-body");

    /* Toggling back off and on again keeps exactly one path available. */
    toolbarToggle.click();
    check(!main.classList.contains("sidebar-open"), "the 360px toggle closes the drawer again");
    check(toolbarToggle.getAttribute("aria-expanded") === "false",
        "the 360px toggle reports aria-expanded=false when closed");
    check(cascade.rendered(toolbarToggle, context360),
        "closing the 360px drawer keeps the toggle visible for reopening");
    check(!cascade.rendered(sidebar, context360),
        "the closed 360px drawer is not exposed to hit testing or tab order");
    toolbarToggle.click();
    check(main.classList.contains("sidebar-open") && cascade.rendered(filesTab, context360) &&
        cascade.rendered(panelsTab, context360),
        "reopening at 360px restores Files and Panels");
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
}

main();
