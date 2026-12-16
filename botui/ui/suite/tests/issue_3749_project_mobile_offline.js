#!/usr/bin/env node
"use strict";

/*
 * #3749 — Project mobile: the project picker, task details, Import and Export
 * were only reachable through the desktop hover/multi-pane layout.
 *
 * This offline contract pins the phone layout without a server or browser:
 *   1. the stylesheet cascade at 360/390px renders a 44px project-picker
 *      toggle, a 44px details toggle, a 44px More menu and the view picker;
 *   2. the desktop header buttons for Open/Export and the segmented view
 *      toggle are hidden only in the <=768px block;
 *   3. the sidebar becomes an overlay drawer and the details panel a bottom
 *      sheet that fits the viewport, never a clipped third column;
 *   4. Open/Export stay reachable as 44px menu items and call the shipped
 *      triggerImportPicker()/exportProject('xml') handlers;
 *   5. project-mobile.js opens/closes the drawer, the sheet and the menu,
 *      defaults to the list view on a phone and closes the menu on Escape;
 *   6. desktop (>768px) declarations are untouched;
 *   7. every new label exists in all ten locale catalogs.
 *
 * Run: node botui/ui/suite/tests/issue_3749_project_mobile_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const LOCALES = path.join(ROOT, "botlib/locales");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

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

function blockAt(source, selector, occurrence) {
    const wanted = occurrence || 1;
    let start = -1;
    let from = 0;
    for (let n = 0; n < wanted; n += 1) {
        start = source.indexOf(selector, from);
        if (start < 0) return null;
        from = start + selector.length;
    }
    const open = source.indexOf("{", start);
    const close = matchingBrace(source, open);
    return source.slice(open + 1, close);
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

/* ── shipped sources ──────────────────────────────────────────────────── */
const html = read("botui/ui/suite/project/project.html");
const layoutCss = read("botui/ui/suite/project/project-layout-project.css");
const viewsCss = read("botui/ui/suite/project/project-views.css");
const timelineCss = read("botui/ui/suite/project/project-views-timeline.css");
const mobileCss = read("botui/ui/suite/project/project-mobile.css");
const mobileJs = read("botui/ui/suite/project/project-mobile.js");
const packageJson = JSON.parse(read("botui/package.json"));
const smoke = read("issues/app-contracts/app-smoke.toml");

/* ── 1. markup: every path is an explicit tap target ──────────────────── */
const ids = [];
html.replace(/\sid="([^"]+)"/g, (match, id) => {
    ids.push(id);
    return match;
});
check(new Set(ids).size === ids.length, "project.html has no duplicate ids");
["project-sidebar", "project-sidebar-toggle", "project-sidebar-close",
    "project-sidebar-backdrop", "project-details-toggle", "project-details-close",
    "project-details-backdrop", "project-more-toggle", "project-more-menu",
    "project-import-menu-btn", "project-export-menu-btn", "project-view-select"
].forEach((id) => check(ids.indexOf(id) !== -1, "touch control exists: " + id));

const sidebarToggle = /<button\b[^>]*id="project-sidebar-toggle"[\s\S]*?<\/button>/.exec(html);
const detailsToggle = /<button\b[^>]*id="project-details-toggle"[\s\S]*?<\/button>/.exec(html);
const moreToggle = /<button\b[^>]*id="project-more-toggle"[\s\S]*?<\/button>/.exec(html);
check(!!sidebarToggle && /aria-controls="project-sidebar"/.test(sidebarToggle[0]) &&
    /aria-expanded="false"/.test(sidebarToggle[0]), "the picker toggle declares the drawer it opens");
check(!!detailsToggle && /aria-controls="details-panel"/.test(detailsToggle[0]),
    "the details toggle declares the sheet it opens");
check(!!moreToggle && /aria-controls="project-more-menu"/.test(moreToggle[0]) &&
    /aria-haspopup="true"/.test(moreToggle[0]), "the More toggle declares its menu");
check(/data-i18n-aria-label="project-title"/.test(sidebarToggle[0]) &&
    /data-i18n-aria-label="project-action-details"/.test(detailsToggle[0]) &&
    /data-i18n-aria-label="project-more-actions"/.test(moreToggle[0]),
    "all three mobile toggles carry catalog-backed accessible names");
check(/<div class="project-more-menu" id="project-more-menu"[^>]*role="menu"/.test(html),
    "the More menu exposes a menu role");
check(/id="project-import-menu-btn"/.test(html) && /id="project-export-menu-btn"/.test(html),
    "Open and Export are menu items on phones");
check(/data-i18n="project-view-list"[\s\S]*?value="list"|value="list"[\s\S]*?data-i18n="project-view-list"/.test(html),
    "the view picker offers the default list view");
check(html.indexOf("/suite/project/project-mobile.js?v=1") !== -1,
    "the mobile behaviour module ships with a cache-busting version");

/* ── 2. the narrow block: phone layout, 44px targets, no clipping ─────── */
const mobile = blockAt(mobileCss, "@media (max-width: 768px)");
check(mobile !== null, "project-mobile.css ships the <=768px block");
check(html.indexOf("/suite/project/project-mobile.css?v=1") !== -1,
    "project.html loads the phone stylesheet after the desktop ones");
const bar = blockAt(mobile, ".project-mobile-bar {");
const barIcon = blockAt(mobile, ".project-mobile-bar .btn-icon {");
const drawer = blockAt(mobile, ".project-sidebar {");
const sheet = blockAt(mobile, ".details-panel {");
const sheetClosed = blockAt(mobile, ".details-panel.collapsed {");
const panelToggle = blockAt(mobile, ".details-panel .panel-toggle {");
const menu = blockAt(mobile, ".project-more-menu {");
const menuItem = blockAt(mobile, ".project-more-menu button {");
const listItem = blockAt(mobile, ".project-list-item {");
const actions = blockAt(mobile, ".project-actions {");
const picker = blockAt(mobile, ".project-view-picker {");
const pickerSelect = blockAt(mobile, ".project-view-picker select {");
const header = blockAt(mobile, ".project-header {");

check(/display\s*:\s*flex/.test(bar || ""), "the mobile bar is a flex row");
check(/display\s*:\s*flex/.test(drawer === null ? "" : blockAt(mobile, ".project-more-wrap {")) ||
    /display\s*:\s*flex/.test(blockAt(mobile, ".project-more-wrap {") || ""),
    "the More control is laid out");
check(/min-width\s*:\s*44px/.test(barIcon || "") && /min-height\s*:\s*44px/.test(barIcon || ""),
    "mobile-bar toggles are 44x44 targets");
check((px(declaration(menuItem, "min-height")) || 0) >= 44, "More menu items are 44px targets");
check((px(declaration(listItem, "min-height")) || 0) >= 44, "project rows are 44px targets");
check((px(declaration(blockAt(mobile, ".task-list-table tbody td {"), "height")) || 0) >= 44,
    "list task cells pin the row to 44px in Firefox");
check((px(declaration(panelToggle, "min-height")) || 0) >= 44 &&
    (px(declaration(panelToggle, "min-width")) || 0) >= 44, "the sheet close control is 44x44");
check((px(declaration(pickerSelect, "min-height")) || 0) >= 44, "the view picker is a 44px target");
check(/flex-wrap\s*:\s*wrap/.test(actions || ""), "header actions wrap instead of clipping");
check(/flex\s*:\s*1\s+1\s+100%/.test(picker || ""), "the view picker takes its own row");
check(/display\s*:\s*none/.test(blockAt(mobile, ".view-toggle {") || ""),
    "the desktop segmented view toggle is hidden on phones");
check(/display\s*:\s*none/.test(blockAt(mobile, "#project-import-btn,\n    #project-export-btn {") || ""),
    "the desktop Open/Export buttons are hidden on phones only");
check(/flex-direction\s*:\s*column/.test(header || ""), "the phone header stacks");

/* Drawer fits the frame and overlays the content. */
const drawerWidth = declaration(drawer, "width");
const drawerMatch = /min\(\s*(\d+)px\s*,\s*(\d+)vw\s*\)/.exec(drawerWidth);
check(!!drawerMatch, "the drawer width is min(fixed, viewport ratio)", drawerWidth);
check(/position\s*:\s*absolute/.test(drawer || "") && /translateX\(-100%\)/.test(drawer || ""),
    "the closed drawer is parked off-canvas instead of squeezing the main column");
check(/transform\s*:\s*translateX\(0\)/.test(blockAt(mobile, ".project-sidebar.open {") || ""),
    "tapping the picker slides the drawer in");

/* Details sheet fits the frame and is not a third column. */
check(/position\s*:\s*fixed/.test(sheet || "") && /left\s*:\s*0/.test(sheet || "") &&
    /right\s*:\s*0/.test(sheet || ""), "the phone details panel is a full-width fixed sheet");
check(/min-width\s*:\s*0/.test(sheet || ""), "the sheet drops the desktop 260px minimum");
check(/max-height\s*:\s*min\(\s*78vh\s*,\s*560px\s*\)/.test(sheet || ""),
    "the sheet height is capped to the visible phone area");
check(/visibility\s*:\s*hidden/.test(sheetClosed || "") && /pointer-events\s*:\s*none/.test(sheetClosed || ""),
    "the collapsed sheet is not hit-testable");
check(/overflow-y\s*:\s*auto/.test(blockAt(mobile, ".details-panel .panel-content {") || ""),
    "the sheet content owns the vertical scroll");
check((px(declaration(blockAt(mobile, ".details-panel .form-input,"), "min-height")) || 0) >= 44,
    "dependency selects and inputs are 44px targets");
check((px(declaration(blockAt(mobile, ".gantt-table-row .row-comment-btn,"), "min-height")) || 0) >= 44,
    "row comment/remove controls are 44px targets");

/* Touch sizes and overflow at 360 / 390. */
[360, 390].forEach((width) => {
    const ratio = drawerMatch ? Number(drawerMatch[2]) / 100 : 0;
    const fixed = drawerMatch ? Number(drawerMatch[1]) : 0;
    const openWidth = Math.min(fixed, width * ratio);
    check(openWidth > 0 && openWidth <= width - 44,
        "at " + width + "px the open drawer leaves room for the 44px toggle",
        "drawer=" + openWidth);
    const menuWidth = px(declaration(menu, "min-width")) || 0;
    check(menuWidth >= 160 && menuWidth <= width - 24,
        "at " + width + "px the More menu fits the viewport", "menu=" + menuWidth);
    check(menuWidth + 12 <= width, "at " + width + "px the menu right edge stays on-screen");
});

/* Desktop declarations stay the desktop declarations. */
check(/width\s*:\s*260px/.test(blockAt(layoutCss, ".project-sidebar {") || ""),
    "desktop keeps the persistent 260px project sidebar");
check(/width\s*:\s*320px/.test(blockAt(timelineCss, ".details-panel {") || ""),
    "desktop keeps the 320px task-details column");
check(!/flex-wrap\s*:\s*wrap/.test(blockAt(layoutCss, ".project-actions {") || ""),
    "desktop header actions stay on one row");
check(/display\s*:\s*flex/.test(blockAt(layoutCss, ".view-toggle {") || ""),
    "desktop keeps the segmented view toggle");

/* ── 3. runtime: drive project-mobile.js at 360 and at desktop ────────── */
function buildDocument() {
    const doc = createDocument();
    doc.body.innerHTML = html.slice(0, html.indexOf("<link"));
    const listeners = {};
    doc.addEventListener = (type, listener) => {
        (listeners[type] || (listeners[type] = [])).push(listener);
    };
    doc.dispatch = (type, event) => {
        (listeners[type] || []).forEach((listener) => listener(event));
    };
    return { doc, listeners };
}

function runMobile(mobileMatches, onView) {
    const { doc } = buildDocument();
    const sandbox = {
        console,
        document: doc,
        matchMedia: () => ({ matches: mobileMatches, addEventListener() {} }),
        switchView: (view) => { onView(view); },
        triggerImportPicker: () => { sandbox.imported = true; },
        exportProject: (format) => { sandbox.exported = format; },
        setTimeout,
        clearTimeout,
    };
    sandbox.window = sandbox;
    vm.runInNewContext(mobileJs, sandbox);
    return { sandbox, doc, api: sandbox.ProjectMobile };
}

[360, 390].forEach((width) => {
    let defaultView = null;
    const { doc, api, sandbox } = runMobile(true, (view) => { defaultView = view; });
    check(defaultView === "list", "at " + width + "px the app defaults to the task list", String(defaultView));
    check(doc.getElementById("project-view-select").value === "list",
        "at " + width + "px the view picker shows the active list view");

    const sidebar = doc.getElementById("project-sidebar");
    const sidebarBackdrop = doc.getElementById("project-sidebar-backdrop");
    const sidebarToggle = doc.getElementById("project-sidebar-toggle");
    check(sidebar.getAttribute("aria-hidden") === "true" && sidebar.hasAttribute("inert"),
        "at " + width + "px the closed drawer leaves the tab order");
    api.toggleSidebar();
    check(sidebar.classList.contains("open"), "at " + width + "px the picker toggle opens the drawer");
    check(sidebar.hasAttribute("aria-hidden") === false && sidebar.hasAttribute("inert") === false,
        "at " + width + "px the open drawer is exposed to assistive tech");
    check(sidebarBackdrop.hasAttribute("hidden") === false, "at " + width + "px the drawer shows its scrim");
    check(sidebarToggle.getAttribute("aria-expanded") === "true",
        "at " + width + "px the picker toggle reports expanded");
    api.toggleSidebar();
    check(!sidebar.classList.contains("open") && sidebarBackdrop.hasAttribute("hidden"),
        "at " + width + "px the picker toggle closes the drawer again");
    check(sidebar.getAttribute("aria-hidden") === "true" && sidebar.hasAttribute("inert"),
        "at " + width + "px closing the drawer hides it from the tab order again");

    const panel = doc.getElementById("details-panel");
    const detailsBackdrop = doc.getElementById("project-details-backdrop");
    api.toggleDetails();
    check(!panel.classList.contains("collapsed"), "at " + width + "px the details toggle opens the sheet");
    check(detailsBackdrop.hasAttribute("hidden") === false, "at " + width + "px the open sheet shows its scrim");
    check(doc.getElementById("project-details-toggle").getAttribute("aria-expanded") === "true" &&
        doc.getElementById("project-details-close").getAttribute("aria-expanded") === "true",
        "at " + width + "px both details toggles report expanded");
    api.closeDetails();
    check(panel.classList.contains("collapsed") && detailsBackdrop.hasAttribute("hidden"),
        "at " + width + "px closing the sheet restores the scrim and hit testing");

    /* A task tap (showTaskDetail) removes .collapsed outside this module. */
    panel.classList.remove("collapsed");
    api.syncDetails();
    check(doc.getElementById("project-details-backdrop").hasAttribute("hidden") === false,
        "at " + width + "px selecting a task exposes the sheet scrim");

    doc.getElementById("project-more-toggle").click();
    const menuEl = doc.getElementById("project-more-menu");
    check(menuEl.hasAttribute("hidden") === false, "at " + width + "px More opens the menu");
    check(doc.getElementById("project-more-toggle").getAttribute("aria-expanded") === "true",
        "at " + width + "px More reports expanded");

    doc.getElementById("project-import-menu-btn").click();
    check(sandbox.imported === true, "at " + width + "px Open reaches the import picker");
    check(menuEl.hasAttribute("hidden"), "at " + width + "px Open closes the menu");

    doc.getElementById("project-more-toggle").click();
    doc.getElementById("project-export-menu-btn").click();
    check(sandbox.exported === "xml", "at " + width + "px Export reaches exportProject('xml')");
    check(menuEl.hasAttribute("hidden"), "at " + width + "px Export closes the menu");

    doc.getElementById("project-more-toggle").click();
    doc.dispatch("keydown", { key: "Escape" });
    check(menuEl.hasAttribute("hidden"), "at " + width + "px Escape closes the More menu");
    check(!panel.classList.contains("collapsed"), "at " + width + "px Escape closed only the menu");
});

let desktopView = null;
const desktop = runMobile(false, (view) => { desktopView = view; });
check(desktopView === null, "desktop does not force the mobile list default");
desktop.api.openSidebar();
check(desktop.doc.getElementById("project-sidebar").classList.contains("open"),
    "the drawer helper still works if a narrow window turns mobile");
desktop.api.closeAll(false);
check(!desktop.doc.getElementById("project-sidebar").classList.contains("open"),
    "leaving the phone breakpoint closes every overlay");

/* ── 4. i18n: every new label exists in all ten catalogs ──────────────── */
const KEYS = ["project-more-actions", "project-mobile-actions", "project-action-details",
    "project-view-label", "project-view-gantt", "project-view-timeline",
    "project-view-list", "project-view-board", "project-view-resources"];
["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
    KEYS.forEach((key) => check(new RegExp("^" + key + "\\s*=", "m").test(catalog),
        "locale " + locale + " ships " + key));
});

/* ── 6. #4182: the details drawer is anchored at the bottom on desktop too ── */
check(/\.project-app \.details-panel\s*\{[\s\S]*?bottom:\s*0/.test(mobileCss),
    "task details drawer is anchored at the bottom at desktop widths");
check(/\.project-app \.details-panel\s*\{[\s\S]*?left:\s*0/.test(mobileCss) &&
    /\.project-app \.details-panel\s*\{[\s\S]*?right:\s*0/.test(mobileCss),
    "bottom drawer spans the workspace width instead of covering the right side");
check(/\.project-app \.details-panel\.collapsed\s*\{[\s\S]*?translateY\(110%\)/.test(mobileCss),
    "collapsed desktop drawer slides off the bottom edge");
check(/\.project-app \.project-details-backdrop\s*\{[\s\S]*?inset:\s*0/.test(mobileCss),
    "desktop drawer keeps its backdrop for close-on-click");

/* ── 5. the contract and the test runner know about #3749 ─────────────── */
check(/mobile\.project\][\s\S]*?touch_alternative[^\n]*#3749/.test(smoke),
    "the mobile app contract names the #3749 touch alternatives");
check(/issue_3749_project_mobile_offline\.js/.test(packageJson.scripts.test),
    "npm test runs the #3749 contract");

if (failed) {
    console.error("issue_3749_project_mobile_offline: " + failed + " failed, " + passed + " passed");
    process.exit(1);
}
console.log("issue_3749_project_mobile_offline: all " + passed +
    " checks passed (tap drawer, task-detail sheet, Open/Export menu, 44px targets, list default, no clipping)");
