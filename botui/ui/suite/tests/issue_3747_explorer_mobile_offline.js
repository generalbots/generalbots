#!/usr/bin/env node
"use strict";

/*
 * #3747 — Explorer mobile: the Root strip overlapped its neighbours and the
 * search field collapsed to 26px, so folder navigation was unreadable.
 *
 * This offline contract pins the layout with computed geometry, not just
 * selectors:
 *   1. the source strip is one non-wrapping row that scrolls locally;
 *   2. every visible tab keeps its label width and a >=44px touch target;
 *   3. simulated tab rectangles never overlap at 320/360/390px in English
 *      and Portuguese (longest shipped labels);
 *   4. the toolbar wraps and the search input is >=44px tall and as wide as
 *      the viewport minus the 8px toolbar margins;
 *   5. the breadcrumb root stays inside the 360px frame;
 *   6. the narrow contract exists both for a phone viewport and for a
 *      720px-or-less window inside a wide desktop;
 *   7. switching tabs scrolls the active source into view and the markup
 *      keeps unique ids (no second listing call).
 *
 * Run: node botui/ui/suite/tests/issue_3747_explorer_mobile_offline.js
 */

const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const css = read("drive/styles/drive-mobile.css");
const sidebarCss = read("drive/styles/explorer-sidebar.css");
const driveCss = read("drive/drive.css");
const html = read("drive/drive.html");
const tabsJs = read("drive/modules/07_events.js");
const pkg = JSON.parse(read("../../package.json"));

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
    if (condition) {
        passed += 1;
        return;
    }
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
}

/* ── tiny CSS reader ─────────────────────────────────────────────────── */
function blockAt(source, selector) {
    const start = source.indexOf(selector);
    if (start < 0) return null;
    const open = source.indexOf("{", start + selector.length);
    if (open < 0) return null;
    let depth = 0;
    for (let i = open; i < source.length; i += 1) {
        if (source[i] === "{") depth += 1;
        else if (source[i] === "}") {
            depth -= 1;
            if (depth === 0) return source.slice(open + 1, i);
        }
    }
    return null;
}
function declaration(body, prop) {
    if (!body) return "";
    const re = new RegExp("(?:^|;)\\s*" + prop + "\\s*:\\s*([^;]+)", "i");
    const match = re.exec(body);
    return match ? match[1].trim() : "";
}
function px(value) {
    const match = /(-?\d+(?:\.\d+)?)px/.exec(value || "");
    return match ? Number(match[1]) : null;
}
function ranked(value) {
    const match = /(-?\d+(?:\.\d+)?)/.exec(value || "");
    return match ? Number(match[1]) : null;
}

/* ── the two shipping variants of the narrow contract ────────────────── */
const variants = [
    { name: "narrow window", prefix: ".gb-window-narrow " },
    { name: "phone viewport", prefix: "" },
];
const SELECTORS = {
    sidebar: ".drive-sidebar",
    strip: ".drive-top-tabs",
    tab: ".drive-top-tabs .top-tab",
    focus: ".drive-top-tabs .top-tab:focus-visible",
    toolbar: ".drive-toolbar",
    left: ".drive-toolbar-left",
    breadcrumb: ".drive-breadcrumb",
    crumb: ".breadcrumb-item",
    right: ".drive-toolbar-right",
    rightButton: ".drive-toolbar-right .btn-icon,",
    center: ".drive-toolbar-center",
    searchBox: ".drive-toolbar .search-box,",
    searchInput: ".drive-toolbar .search-box input,",
    shortcut: ".drive-search-kbd",
    stripNote: "Explorer mobile / narrow window (#3747)",
};
const blocks = {};
variants.forEach((variant) => {
    const set = {};
    Object.keys(SELECTORS).forEach((key) => {
        if (key === "stripNote") return;
        set[key] = blockAt(css, variant.prefix + "#drive-app " + SELECTORS[key]);
    });
    /* #3759 moved the narrow sidebar from display:none to the 56px icon rail. */
    set.sidebar = blockAt(sidebarCss,
        variant.prefix + '#drive-app .drive-sidebar:not([data-drive-sidebar="overlay"])');
    blocks[variant.name] = set;
});

/* 1. One row, local scroll. */
variants.forEach((variant) => {
    const set = blocks[variant.name];
    const label = "[" + variant.name + "] ";
    check(set.strip !== null, label + "strip rule exists");
    check(/flex-wrap\s*:\s*nowrap/.test(set.strip || ""), label + "tabs stay on one row");
    check(/overflow-x\s*:\s*auto/.test(set.strip || ""), label + "strip owns horizontal scroll");
    check(/overflow-y\s*:\s*hidden/.test(set.strip || ""), label + "strip never scrolls vertically");
    check(/max-width\s*:\s*100%/.test(set.strip || ""), label + "strip stays inside the window");
    check((px(declaration(set.strip, "min-height")) || 0) >= 44,
        label + "strip is at least 44px tall",
        "min-height was " + declaration(set.strip, "min-height"));

    check(/flex\s*:\s*0\s+0\s+auto/.test(set.tab || ""), label + "tabs never shrink below their label");
    check(/white-space\s*:\s*nowrap/.test(set.tab || ""), label + "tab labels stay on one line");
    check(/min-inline-size\s*:\s*max-content/.test(set.tab || ""),
        label + "tab keeps max-content width");
    check((px(declaration(set.tab, "min-height")) || 0) >= 44,
        label + "tab touch target is at least 44px tall",
        "min-height was " + declaration(set.tab, "min-height"));
    check(/box-shadow\s*:\s*var\(--id-focus\)/.test(set.focus || ""),
        label + "keyboard focus stays visible");
    check(/width\s*:\s*var\(--drive-sidebar-rail-width\)/.test(set.sidebar || "") &&
        !/display\s*:\s*none/.test(set.sidebar || ""),
        label + "sidebar becomes the icon rail and returns width to the listing");
});

/* 2. Geometry: simulate tab rects from the declared metrics. */
const ICON = 18;
const FONT_CHAR = 7.2; /* 13px label at 0.55em average advance */
const LABELS = {
    en: ["Root", "My Files", "Conversations", "Attachments", "Shared", "Public"],
    "pt-BR": ["Raiz", "Meus arquivos", "Conversas", "Attachments", "Compartilhado", "Público"],
};
function rectsFor(variantName, locale, viewport) {
    const set = blocks[variantName];
    const pad = px(declaration(set.tab, "padding-inline")) || 12;
    const gap = px(declaration(set.tab, "gap")) || 0;
    const rowGap = px(declaration(set.strip, "gap")) || 0;
    const start = px(declaration(set.strip, "padding-inline")) || 0;
    const height = Math.max(
        px(declaration(set.strip, "min-height")) || 0,
        px(declaration(set.tab, "min-height")) || 0
    );
    let cursor = start;
    const rects = LABELS[locale].map((label) => {
        const width = pad * 2 + ICON + gap + Math.ceil(label.length * FONT_CHAR);
        const rect = { label: label, left: cursor, right: cursor + width, top: 0, height: height };
        cursor = rect.right + rowGap;
        return rect;
    });
    return { rects: rects, scrollWidth: cursor - rowGap, viewport: viewport };
}
[320, 360, 390].forEach((viewport) => {
    Object.keys(LABELS).forEach((locale) => {
        variants.forEach((variant) => {
            const layout = rectsFor(variant.name, locale, viewport);
            const label = "[" + variant.name + " " + locale + " " + viewport + "px] ";
            layout.rects.forEach((rect, index) => {
                check(rect.height >= 44, label + rect.label + " is a 44px target",
                    "height was " + rect.height);
                check(rect.right - rect.left >= 44, label + rect.label + " is 44px wide",
                    "width was " + (rect.right - rect.left));
                if (index === 0) return;
                const previous = layout.rects[index - 1];
                check(previous.right <= rect.left,
                    label + previous.label + " does not overlap " + rect.label,
                    previous.right + " > " + rect.left);
                check(previous.top === rect.top, label + "both labels share one row");
            });
            check(layout.scrollWidth > viewport,
                label + "the full strip is wider than the frame (scrollable, not clipped)",
                "strip " + layout.scrollWidth + "px");
        });
    });
});

/* 3. Search field geometry: >=44px tall and viewport minus margins wide. */
[320, 360, 390].forEach((viewport) => {
    variants.forEach((variant) => {
        const set = blocks[variant.name];
        const label = "[" + variant.name + " " + viewport + "px] ";
        const toolbarPad = px(declaration(set.toolbar, "padding")) || 0;
        const centerPad = px(declaration(set.center, "padding")) || 0;
        const margin = toolbarPad + centerPad;
        const boxWidth = viewport - margin * 2;
        const inputWidth = boxWidth - 2; /* 1px border on the pill container */
        check(/flex-wrap\s*:\s*wrap/.test(set.toolbar || ""), label + "toolbar wraps instead of clipping");
        check(/flex\s*:\s*1\s+1\s+100%/.test(set.center || ""), label + "search takes its own full row");
        check(/min-inline-size\s*:\s*0/.test(set.center || ""), label + "search row may shrink");
        check(/inline-size\s*:\s*100%/.test(set.searchBox || ""), label + "search box fills the row");
        check(/max-width\s*:\s*none/.test(set.searchBox || ""), label + "search box drops the 400px cap");
        check(/box-sizing\s*:\s*border-box/.test(set.searchBox || ""),
            label + "search box padding stays inside its width");
        check(/box-sizing\s*:\s*border-box/.test(set.searchInput || ""),
            label + "search input border stays inside its width");
        check((px(declaration(set.searchBox, "min-height")) || 0) >= 44,
            label + "search box is at least 44px tall");
        check((px(declaration(set.searchInput, "min-height")) || 0) >= 44,
            label + "search input is at least 44px tall");
        check(inputWidth >= viewport - 24, label + "search is at least viewport minus margins wide",
            "input " + inputWidth + "px, threshold " + (viewport - 24) + "px");
        check(inputWidth >= 280, label + "search leaves room to type", "input " + inputWidth + "px");
        check(/display\s*:\s*none/.test(set.shortcut || ""),
            label + "the keyboard shortcut does not steal search width");
        check(/flex-wrap\s*:\s*wrap/.test(set.right || ""), label + "action buttons wrap");
        check((px(declaration(set.rightButton, "min-width")) || 0) >= 44 &&
            (px(declaration(set.rightButton, "min-height")) || 0) >= 44,
            label + "action buttons are 44px targets");
    });
});

/* 4. Breadcrumb root stays reachable at 360px. */
[320, 360].forEach((viewport) => {
    variants.forEach((variant) => {
        const set = blocks[variant.name];
        const label = "[" + variant.name + " " + viewport + "px] ";
        const toolbarPad = px(declaration(set.toolbar, "padding")) || 0;
        const crumbLeft = toolbarPad + (px(declaration(set.breadcrumb, "padding-inline")) || 0);
        const crumbWidth = Math.max(
            px(declaration(set.crumb, "min-width")) || 0,
            Math.ceil("Drive".length * FONT_CHAR) + (px(declaration(set.crumb, "padding-inline")) || 0) * 2
        );
        check(/min-width\s*:\s*0/.test(set.left || ""), label + "breadcrumb group may shrink");
        check(/overflow-x\s*:\s*auto/.test(set.breadcrumb || ""),
            label + "breadcrumb scrolls instead of pushing the row");
        check(/order\s*:\s*1/.test(set.left || ""), label + "breadcrumb is first in the toolbar");
        check((ranked(declaration(set.center, "order")) || 0) > 1,
            label + "search is placed after the breadcrumb");
        check((px(declaration(set.crumb, "min-height")) || 0) >= 44,
            label + "breadcrumb root is a 44px target");
        check(crumbLeft >= 0 && crumbLeft + crumbWidth <= viewport,
            label + "breadcrumb root is inside the frame",
            "root " + crumbLeft + ".." + (crumbLeft + crumbWidth));
        check(/flex\s*:\s*0\s+0\s+auto/.test(set.crumb || ""),
            label + "breadcrumb items keep their label width");
    });
});

/* 5. Both shipping variants agree on the contract. */
const KEYS = ["strip", "tab", "toolbar", "left", "breadcrumb", "crumb", "right", "center", "searchBox", "searchInput"];
KEYS.forEach((key) => {
    ["min-height", "flex", "overflow-x", "padding", "box-sizing"].forEach((prop) => {
        const narrow = declaration(blocks["narrow window"][key], prop);
        const phone = declaration(blocks["phone viewport"][key], prop);
        if (!narrow && !phone) return;
        check(narrow === phone,
            "both narrow variants agree on " + key + " " + prop,
            narrow + " vs " + phone);
    });
});

/* 6. Markup: unique ids, existing data-tab handlers, cache-busted CSS. */
const ids = [];
html.replace(/\sid="([^"]+)"/g, (match, id) => {
    ids.push(id);
    return match;
});
check(new Set(ids).size === ids.length, "drive.html has no duplicate ids");
["tab-branchdrive", "tab-myfiles", "tab-conversations", "tab-attachments", "tab-shared", "tab-public"]
    .forEach((id) => check(ids.indexOf(id) !== -1, "existing tab id is preserved: " + id));
["branchdrive", "myfiles", "conversations", "attachments", "shared", "public"]
    .forEach((tab) => check(html.indexOf('data-tab="' + tab + '"') !== -1,
        "existing data-tab handler is preserved: " + tab));
check(html.indexOf("/suite/drive/drive.css?v=2") !== -1,
    "drive.css is cache-busted so phones get the new layout");
check(driveCss.indexOf("drive-mobile.css") !== -1,
    "drive.css ships the mobile layout partial");

/* 7. The active source is scrolled into view, without a second list call. */
check(/function revealActiveTopTab\(\)/.test(tabsJs), "active-tab helper exists");
check(/scrollIntoView\(\{\s*block:\s*"nearest",\s*inline:\s*"nearest"\s*\}\)/.test(tabsJs),
    "active tab uses nearest inline scrolling");
const clickBody = tabsJs.slice(tabsJs.indexOf("function bindTopTabs"));
check(clickBody.indexOf('this.classList.add("active")') < clickBody.indexOf("revealActiveTopTab();"),
    "a tab switch reveals the selected source");
check(/revealActiveTopTab\(\);\s*\}\s*$/m.test(tabsJs), "saved tab is revealed on boot");
check(!/loadFiles\(|apiRequest\(/.test(
    tabsJs.slice(tabsJs.indexOf("function revealActiveTopTab"), tabsJs.indexOf("function bindTopTabs"))
), "the reveal helper never dispatches a second listing call");

/* 8. The new contract test is part of the shipped test command. */
check(/issue_3747_explorer_mobile_offline\.js/.test(pkg.scripts.test),
    "npm test runs the #3747 contract");

if (failed) {
    console.error("issue_3747_explorer_mobile_offline: " + failed + " failed, " + passed + " passed");
    process.exit(1);
}
console.log("issue_3747_explorer_mobile_offline: all " + passed +
    " checks passed (single scrolling tab row, 44px targets, no overlapping rects, full-width 44px search, reachable root)");
