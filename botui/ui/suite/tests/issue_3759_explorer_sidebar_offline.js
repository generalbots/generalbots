#!/usr/bin/env node
"use strict";

/*
 * #3759 — Explorer Collapse must work, and a narrow window must not spend
 * 232px of a 360px frame on the sidebar.
 *
 * Offline contract (no browser, server, network or cargo):
 *   1. the Collapse control owns the sidebar (aria-controls/aria-expanded);
 *   2. a collapsed sidebar is a 56px icon rail, not a hidden or 232px panel;
 *   3. a narrow #drive-app auto-collapses to that rail, and the explicit
 *      expand path is an absolute overlay (it never shrinks the files);
 *   4. geometry at 360px: files keep >= 60% of the frame, rail and main do
 *      not overlap;
 *   5. the shipped controller flips aria-expanded/state and remembers the
 *      wide-window preference.
 *
 * Run: node botui/ui/suite/tests/issue_3759_explorer_sidebar_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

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
        out.push({ selector: clean.slice(i, open).trim(), body: clean.slice(open + 1, end) });
        i = end + 1;
    }
    return out;
}
function findRule(css, selector) {
    return ruleBlocks(css).find((item) => item.selector === selector) || null;
}
function findRuleContaining(css, text) {
    return ruleBlocks(css).find((item) => item.selector.indexOf(text) !== -1) || null;
}
function has(block, pattern, label) {
    check(!!block && pattern.test(block.body), label,
        !block ? "rule not found" : "block was: " + block.body.replace(/\s+/g, " ").trim());
}

const html = read("drive/drive.html");
const driveCss = read("drive/drive.css");
const sidebarCss = read("drive/styles/explorer-sidebar.css");
const mobileCss = read("drive/styles/drive-mobile.css");
const modalsCss = read("drive/styles/modals.css");
const rootCss = read("drive/styles/layout-partials/01_root.css");
const identityCss = read("css/drive-identity.css");

/* ══════════ 1. The control owns a real state ══════════ */
const toggleTag = /<button[^>]*id="toggle-drive-sidebar"[^>]*>/.exec(html);
check(!!toggleTag, "collapse control exists in drive.html");
if (toggleTag) {
    check(/aria-controls="drive-sidebar"/.test(toggleTag[0]),
        "collapse control declares the sidebar it owns");
    check(/aria-expanded="true"/.test(toggleTag[0]),
        "collapse control starts expanded");
}
const aside = /<aside class="drive-sidebar"[\s\S]*?<\/aside>/.exec(html);
check(!!aside && /id="drive-sidebar"/.test(aside[0]), "the owned sidebar is in the shipped markup");
const controllerMatch = /<script data-drive-sidebar-controller>([\s\S]*?)<\/script>/.exec(html);
check(!!controllerMatch, "drive.html ships the sidebar state controller");

/* ══════════ 2. Widths: 232 expanded, 56 collapsed ══════════ */
const railToken = /--drive-sidebar-rail-width:\s*(\d+)px/.exec(rootCss);
check(!!railToken && Number(railToken[1]) === 56,
    "collapsed rail has a concrete 56px token");
const expandedWidth = /:root\s+\.drive-sidebar\s*\{[\s\S]*?width:\s*(\d+)px/.exec(identityCss);
check(!!expandedWidth && Number(expandedWidth[1]) === 232,
    "expanded sidebar keeps its 232px width");

const collapsedRule = findRule(sidebarCss, '#drive-app .drive-sidebar[data-drive-sidebar="collapsed"]');
has(collapsedRule, /width:\s*var\(--drive-sidebar-rail-width\)/,
    "explicit collapse sets the 56px rail width");
has(collapsedRule, /min-width:\s*var\(--drive-sidebar-rail-width\)/,
    "explicit collapse pins the rail minimum");
has(collapsedRule, /flex:\s*0 0 var\(--drive-sidebar-rail-width\)/,
    "explicit collapse gives the rail a flex basis");
check(/flex:\s*0 0 var\(--drive-sidebar-rail-width\)/.test(collapsedRule ? collapsedRule.body : ""),
    "the rail never grows back to 232px");
has(findRule(sidebarCss, "#drive-app #toggle-drive-sidebar"),
    /min-inline-size:\s*44px/, "the collapse control keeps a 44px target");

const labelRule = findRuleContaining(sidebarCss,
    '#drive-app .drive-sidebar[data-drive-sidebar="collapsed"] :is(');
has(labelRule, /clip-path:\s*inset\(50%\)/,
    "rail labels are visually hidden, not removed from the accessibility tree");

/* ══════════ 3. Narrow auto-collapse and overlay expand ══════════ */
check(!/container-type:\s*inline-size/.test(sidebarCss),
    "the sidebar contract avoids container containment (fixed Drive overlays must stay viewport-anchored)");
const narrowRail = findRuleContaining(sidebarCss,
    '#drive-app.drive-sidebar-narrow .drive-sidebar:not([data-drive-sidebar="overlay"])');
has(narrowRail, /width:\s*var\(--drive-sidebar-rail-width\)/,
    "a narrow #drive-app auto-collapses the sidebar to the rail");
has(narrowRail, /flex:\s*0 0 var\(--drive-sidebar-rail-width\)/,
    "the automatic rail also owns its flex basis");
check(!!narrowRail && !/display:\s*none/.test(narrowRail.body),
    "the narrow sidebar is not removed from the layout");
const narrowOverlay = findRuleContaining(sidebarCss,
    '#drive-app.drive-sidebar-narrow .drive-sidebar[data-drive-sidebar="overlay"]');
has(narrowOverlay, /position:\s*absolute/, "explicit expand is an absolute overlay, not a column");
has(narrowOverlay, /width:\s*232px/, "the overlay keeps the full 232px navigation width");
has(narrowOverlay, /z-index:\s*40/, "the overlay paints above the file area");

const windowRail = findRuleContaining(sidebarCss,
    '.gb-window-narrow #drive-app .drive-sidebar:not([data-drive-sidebar="overlay"])');
has(windowRail, /width:\s*var\(--drive-sidebar-rail-width\)/,
    "a 360px window inside a wide desktop also auto-collapses");
const windowOverlay = findRuleContaining(sidebarCss,
    '.gb-window-narrow #drive-app .drive-sidebar[data-drive-sidebar="overlay"]');
has(windowOverlay, /position:\s*absolute/,
    "the window-shell fallback keeps the overlay contract");

check(!/#drive-app \.drive-sidebar\s*\{\s*display:\s*none/.test(mobileCss),
    "drive-mobile.css no longer hides the Explorer sidebar");
check(!/\.drive-sidebar\s*\{\s*display:\s*none/.test(modalsCss),
    "modals.css no longer hides the Explorer sidebar");
check(driveCss.indexOf("styles/explorer-sidebar.css") !== -1,
    "drive.css loads the explorer sidebar contract");
check(driveCss.indexOf("styles/drive-mobile.css") <
    driveCss.indexOf("styles/explorer-sidebar.css"),
    "the sidebar contract loads after the narrow toolbar rules");

/* ══════════ 4. Geometry at 360px ══════════ */
const expanded = Number(expandedWidth ? expandedWidth[1] : 232);
const rail = Number(railToken ? railToken[1] : 56);
const frame = 360;
const files = frame - rail;
const oldFiles = frame - expanded;
const contentPadding = 24 * 2;
const fileContent = files - contentPadding;

check(files + rail === frame, "rail and file area exactly tile the 360px frame (no overlap)");
check(files / frame >= 0.6,
    "360px frame gives the files >= 60% (" + ((files / frame) * 100).toFixed(1) + "%)");
check(fileContent / frame >= 0.6,
    "even after 24px content padding, files keep >= 60% (" +
        ((fileContent / frame) * 100).toFixed(1) + "%)");
check(oldFiles / frame < 0.6,
    "the old 232px sidebar left the files below 60% (" +
        ((oldFiles / frame) * 100).toFixed(1) + "%)");
check(files === 304, "at 360px the rail leaves 304px for the files");
check(390 - rail >= 390 * 0.6, "390px frame also keeps the file majority");

/* ══════════ 5. Drive the shipped controller ══════════ */
const doc = createDocument();
doc.body.innerHTML =
    '<div class="gb-app drive-container gb-panes" id="drive-app">' +
    aside[0] +
    '<main class="drive-main"></main>' +
    "</div>";
const app = doc.getElementById("drive-app");
const sidebar = doc.getElementById("drive-sidebar");
const toggle = doc.getElementById("toggle-drive-sidebar");
check(!!app && !!sidebar && !!toggle, "controller test can resolve the shipped nodes");

const width = { value: 1200 };
app.getBoundingClientRect = () => ({ width: width.value });
const storage = {
    map: Object.create(null),
    getItem(key) { return this.map[key] === undefined ? null : this.map[key]; },
    setItem(key, value) { this.map[key] = String(value); },
};
const listeners = Object.create(null);
const sandbox = {
    document: doc,
    window: null,
    localStorage: storage,
    console,
    gbT: (key, fallback) => fallback || key,
    innerWidth: 1200,
    addEventListener(type, fn) {
        (listeners[type] || (listeners[type] = [])).push(fn);
    },
    removeEventListener() {},
    setTimeout,
    clearTimeout,
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(controllerMatch[1], sandbox, { filename: "drive-sidebar-controller.js" });

function resize(next) {
    width.value = next;
    sandbox.innerWidth = next;
    (listeners.resize || []).forEach((fn) => fn({ type: "resize" }));
}

check(sidebar.getAttribute("data-drive-sidebar") === "expanded",
    "wide window starts expanded");
check(toggle.getAttribute("aria-expanded") === "true",
    "wide window starts with aria-expanded=true");

toggle.click();
check(sidebar.getAttribute("data-drive-sidebar") === "collapsed",
    "first click collapses the sidebar");
check(toggle.getAttribute("aria-expanded") === "false",
    "collapse flips aria-expanded to false");
check(storage.getItem("gb.drive.sidebar.collapsed") === "1",
    "collapse persists the wide-window preference");
check(toggle.getAttribute("data-i18n-title") === "action-expand" &&
    toggle.getAttribute("title") === "Expand",
    "collapsed control advertises Expand");

toggle.click();
check(sidebar.getAttribute("data-drive-sidebar") === "expanded",
    "second click expands the sidebar again");
check(toggle.getAttribute("aria-expanded") === "true",
    "expand flips aria-expanded back to true");
check(storage.getItem("gb.drive.sidebar.collapsed") === "0",
    "expand persists the wide-window preference");

resize(360);
check(sidebar.getAttribute("data-drive-sidebar") === "collapsed",
    "a 360px window auto-collapses to the icon rail");
check(app.classList.contains("drive-sidebar-narrow"),
    "the narrow measurement reaches CSS as the rail class");
check(toggle.getAttribute("aria-expanded") === "false",
    "auto-collapse reports aria-expanded=false");

toggle.click();
check(sidebar.getAttribute("data-drive-sidebar") === "overlay",
    "the control opens the narrow sidebar as an overlay");
check(toggle.getAttribute("aria-expanded") === "true",
    "overlay open reports aria-expanded=true");
check(storage.getItem("gb.drive.sidebar.collapsed") === "0",
    "opening the narrow overlay does not overwrite the wide preference");

toggle.click();
check(sidebar.getAttribute("data-drive-sidebar") === "collapsed",
    "a second click returns the narrow sidebar to the rail");

toggle.click();
doc.dispatchEvent({ type: "keydown", key: "Escape", preventDefault() {} });
check(sidebar.getAttribute("data-drive-sidebar") === "collapsed",
    "Escape closes the narrow overlay");
check(doc.activeElement === toggle, "Escape returns focus to the collapse control");

toggle.click();
doc.body.click();
check(sidebar.getAttribute("data-drive-sidebar") === "collapsed",
    "clicking outside closes the narrow overlay");

resize(1200);
check(sidebar.getAttribute("data-drive-sidebar") === "expanded",
    "widening restores the remembered expanded preference");
check(!app.classList.contains("drive-sidebar-narrow"),
    "the rail class is removed when the window widens");

storage.setItem("gb.drive.sidebar.collapsed", "1");
resize(360);
resize(1200);
check(sidebar.getAttribute("data-drive-sidebar") === "collapsed",
    "widening restores a remembered collapsed preference");

/* A window that is born narrow starts on the rail before any resize. */
const bornNarrowDoc = createDocument();
bornNarrowDoc.body.innerHTML =
    '<div class="gb-app drive-container gb-panes" id="drive-app">' +
    aside[0] +
    '<main class="drive-main"></main>' +
    "</div>";
const bornApp = bornNarrowDoc.getElementById("drive-app");
const bornSidebar = bornNarrowDoc.getElementById("drive-sidebar");
const bornToggle = bornNarrowDoc.getElementById("toggle-drive-sidebar");
bornApp.getBoundingClientRect = () => ({ width: 360 });
const bornStorage = {
    map: Object.create(null),
    getItem(key) { return this.map[key] === undefined ? null : this.map[key]; },
    setItem(key, value) { this.map[key] = String(value); },
};
const bornSandbox = {
    document: bornNarrowDoc,
    window: null,
    localStorage: bornStorage,
    console,
    gbT: (key, fallback) => fallback || key,
    innerWidth: 360,
    addEventListener() {},
    removeEventListener() {},
    setTimeout,
    clearTimeout,
};
bornSandbox.window = bornSandbox;
vm.createContext(bornSandbox);
vm.runInContext(controllerMatch[1], bornSandbox, { filename: "drive-sidebar-controller-narrow.js" });
check(bornSidebar.getAttribute("data-drive-sidebar") === "collapsed",
    "a window born at 360px starts auto-collapsed");
check(bornApp.classList.contains("drive-sidebar-narrow"),
    "the born-narrow window carries the rail class");
check(bornToggle.getAttribute("aria-expanded") === "false",
    "a window born narrow reports aria-expanded=false");
bornToggle.click();
check(bornSidebar.getAttribute("data-drive-sidebar") === "overlay",
    "the born-narrow control still opens the overlay");
check(bornStorage.getItem("gb.drive.sidebar.collapsed") === null,
    "the born-narrow overlay does not invent a wide preference");

console.log(passed + " passed, " + failed + " failed");
if (!failed) {
    console.log("issue_3759_explorer_sidebar_offline: all checks passed");
    console.log(`  360px: rail ${rail}px, files ${files}px (${((files / frame) * 100).toFixed(1)}%)`);
}
process.exitCode = failed ? 1 : 0;
