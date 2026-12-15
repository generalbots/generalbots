#!/usr/bin/env node
"use strict";

/*
 * #3749 — headless Firefox geometry for the phone project layout.
 *
 * The shipped stylesheets and markup are rendered at 360x740, 390x844 and
 * 768x1024 (phone band) plus 1024x768 (desktop). Asserts:
 *   - the mobile bar is visible and its three toggles are 44x44;
 *   - opening the project picker slides in an overlay drawer that fits the
 *     viewport and leaves the close control on-screen;
 *   - opening the details toggle renders a bottom sheet spanning the phone
 *     width with its close control and content inside the frame;
 *   - More opens a menu whose Open/Export items are 44px tall and in-frame;
 *   - the page never grows horizontal overflow and the list row is 44px;
 *   - desktop keeps the persistent sidebar, 320px details column and the
 *     original Open/Export/view-toggle buttons.
 *
 * No server, network or cargo. Run:
 *   node botui/ui/suite/tests/issue_3749_project_mobile_geometry.js
 */

const fs = require("fs");
const os = require("os");
const path = require("path");
const { firefox } = require("../../../node_modules/playwright");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

/* The Playwright cache may carry a newer Firefox revision than the bundled
 * registry expects; prefer an explicitly installed build, then the registry. */
function findFirefox() {
    const candidates = [process.env.ISSUE_3749_FIREFOX].filter(Boolean);
    const cache = path.join(os.homedir(), ".cache/ms-playwright");
    try {
        fs.readdirSync(cache)
            .filter((entry) => /^firefox-\d+$/.test(entry))
            .sort().reverse()
            .forEach((entry) => candidates.push(path.join(cache, entry, "firefox", "firefox")));
    } catch (error) {
        /* no local cache */
    }
    try {
        candidates.push(firefox.executablePath());
    } catch (error) {
        /* registry path unavailable */
    }
    for (const candidate of candidates) {
        if (candidate && fs.existsSync(candidate)) return candidate;
    }
    return undefined;
}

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

function readCss(file) {
    const source = fs.readFileSync(file, "utf8");
    return source.replace(
        /@import\s+url\(\s*(["']?)([^"')]+)\1\s*\)\s*;/g,
        (_match, _quote, href) => {
            const clean = href.split("?")[0];
            const target = clean.startsWith("/suite/")
                ? path.join(ROOT, "botui/ui/suite", clean.slice("/suite/".length))
                : path.resolve(path.dirname(file), clean);
            return readCss(target);
        },
    );
}

const PROJECT = path.join(ROOT, "botui/ui/suite/project");
const SUITE_CSS = path.join(ROOT, "botui/ui/suite/css");
const css = [
    readCss(path.join(SUITE_CSS, "identity-tokens.css")),
    readCss(path.join(SUITE_CSS, "palette-tokens.css")),
    readCss(path.join(PROJECT, "project-layout.css")),
    readCss(path.join(PROJECT, "project-views.css")),
    readCss(path.join(PROJECT, "project-modals.css")),
    readCss(path.join(PROJECT, "project-mobile.css")),
].join("\n");

const markup = (() => {
    const html = read("botui/ui/suite/project/project.html");
    return html.slice(0, html.indexOf("<link"));
})();
const mobileJs = read("botui/ui/suite/project/project-mobile.js");

function fixtureHtml() {
    return `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
  *, *::before, *::after { box-sizing: border-box; }
  html, body { margin: 0; padding: 0; height: 100%; }
  body { font-family: var(--id-font-sans, sans-serif); font-size: 16px; }
  /* Geometry is measured at rest, not mid-transition. */
  *, *::before, *::after { transition: none !important; animation: none !important; }
  ${css}
</style></head><body>
${markup}
<script>
  window.switchView = function (view) { window.__view = view; };
  window.triggerImportPicker = function () { window.__imported = true; };
  window.exportProject = function (format) { window.__exported = format; };
</script>
<script>${mobileJs}</script>
<script>
  (function () {
    var app = document.querySelector(".project-app");
    if (app) app.classList.add("has-project");
    var list = document.getElementById("list-container");
    if (list) {
      list.innerHTML = '<table class="task-list-table"><thead><tr><th>Name</th><th>Status</th><th>Assignee</th><th>Progress</th><th></th></tr></thead><tbody>' +
        '<tr><td>Design review</td><td><span class="status-badge status-in-progress">In Progress</span></td>' +
        '<td>Ana</td><td>40%</td><td>c</td></tr></tbody></table>';
      document.querySelectorAll(".view-container").forEach(function (view) {
        view.classList.toggle("active", view.id === "list-view");
      });
    }
    /* Simulate a loaded project so the Export menu item is enabled. */
    var exportBtn = document.getElementById("project-export-btn");
    if (exportBtn) exportBtn.disabled = false;
    var exportItem = document.getElementById("project-export-menu-btn");
    if (exportItem) exportItem.disabled = false;
  })();
</script>
</body></html>`;
}

function rect(element) {
    if (!element) return null;
    const box = element.getBoundingClientRect();
    return {
        left: box.left, top: box.top, right: box.right, bottom: box.bottom,
        width: box.width, height: box.height,
        display: getComputedStyle(element).display,
    };
}

async function measure(page) {
    return page.evaluate((query) => {
        const pick = (selector) => {
            const element = document.querySelector(selector);
            if (!element) return null;
            const box = element.getBoundingClientRect();
            return {
                left: box.left, top: box.top, right: box.right, bottom: box.bottom,
                width: box.width, height: box.height,
                display: getComputedStyle(element).display,
                position: getComputedStyle(element).position,
                visibility: getComputedStyle(element).visibility,
                pointerEvents: getComputedStyle(element).pointerEvents,
            };
        };
        return {
            viewport: { width: innerWidth, height: innerHeight },
            page: {
                scrollWidth: document.documentElement.scrollWidth,
                clientWidth: document.documentElement.clientWidth,
            },
            app: pick(".project-app"),
            bar: pick(".project-mobile-bar"),
            sidebarToggle: pick("#project-sidebar-toggle"),
            detailsToggle: pick("#project-details-toggle"),
            moreToggle: pick("#project-more-toggle"),
            sidebar: pick("#project-sidebar"),
            sidebarClose: pick("#project-sidebar-close"),
            sidebarBackdrop: pick("#project-sidebar-backdrop"),
            sheet: pick("#details-panel"),
            sheetClose: pick("#project-details-close"),
            sheetContent: pick(".details-panel .panel-content"),
            detailsBackdrop: pick("#project-details-backdrop"),
            menu: pick("#project-more-menu"),
            importItem: pick("#project-import-menu-btn"),
            exportItem: pick("#project-export-menu-btn"),
            viewToggle: pick(".view-toggle"),
            viewSelect: pick("#project-view-select"),
            importButton: pick("#project-import-btn"),
            exportButton: pick("#project-export-btn"),
            addTask: pick("#add-task-btn"),
            listRow: query ? pick(".task-list-table tbody tr") : null,
            exported: window.__exported || null,
            imported: window.__imported || false,
            selectedView: document.getElementById("project-view-select")
                ? document.getElementById("project-view-select").value : null,
        };
    }, true);
}

function inside(part, viewport, label) {
    check(!!part && part.width > 0 && part.height > 0, label + " is rendered", part);
    if (!part) return;
    check(part.left >= -0.5 && part.right <= viewport.width + 0.5,
        label + " stays inside the viewport horizontally", part);
    check(part.top >= -0.5 && part.bottom <= viewport.height + 0.5,
        label + " stays inside the viewport vertically", part);
}

function tapTarget(part, label) {
    check(!!part && part.width >= 44 && part.height >= 44,
        label + " keeps a 44x44 tap target", part);
}

async function runPhone(browser, width, height) {
    const label = width + "x" + height;
    const page = await browser.newPage({ viewport: { width, height } });
    try {
        await page.setContent(fixtureHtml(), { waitUntil: "load" });

        let state = await measure(page);
        check(state.page.scrollWidth <= state.viewport.width + 1,
            label + " has no horizontal page overflow", state.page);
        check(state.bar.display === "flex", label + " mobile bar is visible", state.bar);
        tapTarget(state.sidebarToggle, label + " project picker toggle");
        tapTarget(state.detailsToggle, label + " details toggle");
        tapTarget(state.moreToggle, label + " More toggle");
        check(state.selectedView === "list", label + " starts on the list view", state.selectedView);
        check(state.viewToggle.display === "none", label + " segmented view toggle is hidden");
        check(state.importButton.display === "none" && state.exportButton.display === "none",
            label + " desktop Open/Export buttons are hidden");
        inside(state.viewSelect, state.viewport, label + " view picker");

        /* Project picker drawer. */
        await page.click("#project-sidebar-toggle");
        state = await measure(page);
        check(state.sidebar.position === "absolute", label + " picker is an overlay drawer", state.sidebar);
        check(state.sidebar.right > 0 && state.sidebar.right <= state.viewport.width,
            label + " open drawer fits the viewport", state.sidebar);
        check(state.sidebar.left >= -0.5, label + " open drawer starts at the frame edge", state.sidebar);
        inside(state.sidebarToggle, state.viewport, label + " picker toggle while open");
        tapTarget(state.sidebarClose, label + " drawer close control");
        inside(state.sidebarClose, state.viewport, label + " drawer close control");
        check(state.sidebarBackdrop.width >= state.viewport.width - 1,
            label + " drawer scrim covers the frame", state.sidebarBackdrop);
        await page.click("#project-sidebar-close");
        state = await measure(page);
        check(state.sidebar.right <= 0.5, label + " closing the drawer parks it off-canvas", state.sidebar);

        /* Task-detail bottom sheet. */
        await page.click("#project-details-toggle");
        state = await measure(page);
        check(state.sheet.position === "fixed", label + " details panel is a fixed sheet", state.sheet);
        check(Math.abs(state.sheet.width - state.viewport.width) <= 1,
            label + " detail sheet spans the phone width", state.sheet);
        check(Math.abs(state.sheet.bottom - state.viewport.height) <= 1,
            label + " detail sheet sits on the bottom edge", state.sheet);
        check(state.sheet.top >= 0, label + " detail sheet never starts above the frame", state.sheet);
        tapTarget(state.sheetClose, label + " detail sheet close control");
        inside(state.sheetClose, state.viewport, label + " detail sheet close control");
        inside(state.sheetContent, state.viewport, label + " detail sheet content");
        check(state.detailsBackdrop.width >= state.viewport.width - 1,
            label + " detail sheet scrim covers the frame", state.detailsBackdrop);
        await page.click("#project-details-close");
        state = await measure(page);
        check(state.sheet.visibility === "hidden" && state.sheet.pointerEvents === "none",
            label + " closing the sheet removes it from hit testing", state.sheet);
        check(state.detailsBackdrop.display === "none",
            label + " closing the sheet removes its scrim", state.detailsBackdrop);
        check(state.sheet.top >= state.viewport.height - 1,
            label + " the closed sheet sits below the frame instead of squeezing the main column", state.sheet);

        /* More menu: Open and Export are real taps. */
        await page.click("#project-more-toggle");
        state = await measure(page);
        inside(state.menu, state.viewport, label + " More menu");
        tapTarget(state.importItem, label + " Open item");
        tapTarget(state.exportItem, label + " Export item");
        inside(state.importItem, state.viewport, label + " Open item");
        inside(state.exportItem, state.viewport, label + " Export item");
        await page.click("#project-export-menu-btn");
        state = await measure(page);
        check(state.exported === "xml", label + " Export item calls exportProject('xml')", state.exported);
        check(state.menu.display === "none", label + " Export closes the menu", state.menu);
        await page.click("#project-more-toggle");
        await page.click("#project-import-menu-btn");
        state = await measure(page);
        check(state.imported === true, label + " Open item calls triggerImportPicker()");
        check(state.menu.display === "none", label + " Open closes the menu", state.menu);

        /* List rows are tap targets and never widen the page. */
        check(!!state.listRow && state.listRow.height >= 44,
            label + " task list row is at least 44px tall", state.listRow);
        check(state.page.scrollWidth <= state.viewport.width + 1,
            label + " still has no horizontal page overflow after interactions", state.page);
        inside(state.addTask, state.viewport, label + " Add Task");
        tapTarget(state.addTask, label + " Add Task");
    } finally {
        await page.close();
    }
}

async function runDesktop(browser) {
    const width = 1024;
    const height = 768;
    const label = "desktop " + width + "x" + height;
    const page = await browser.newPage({ viewport: { width, height } });
    try {
        await page.setContent(fixtureHtml(), { waitUntil: "load" });
        /* The real app expands this column when a task is selected. */
        await page.evaluate(() => {
            const panel = document.getElementById("details-panel");
            if (panel) panel.classList.remove("collapsed");
        });
        const state = await measure(page);
        check(state.bar.display === "none", label + " hides the phone bar", state.bar);
        check(state.sidebar.position !== "absolute", label + " keeps the sidebar in the layout", state.sidebar);
        check(Math.abs(state.sidebar.width - 260) <= 1, label + " keeps the 260px project sidebar", state.sidebar);
        check(Math.abs(state.sheet.width - 320) <= 1, label + " keeps the 320px details column", state.sheet);
        check(state.viewToggle.display === "flex", label + " keeps the segmented view toggle", state.viewToggle);
        check(state.importButton.display !== "none" && state.exportButton.display !== "none",
            label + " keeps the Open/Export header buttons", {
                open: state.importButton.display, export: state.exportButton.display,
            });
        check(state.page.scrollWidth <= state.viewport.width + 1,
            label + " has no horizontal page overflow", state.page);
        inside(state.importButton, state.viewport, label + " Open button");
        inside(state.exportButton, state.viewport, label + " Export button");
        check(state.selectedView === "gantt", label + " keeps the desktop Gantt default", state.selectedView);
    } finally {
        await page.close();
    }
}

async function runAll() {
    const browser = await firefox.launch({
        headless: true,
        executablePath: findFirefox(),
        firefoxUserPrefs: {
            "browser.sessionstore.resume_from_crash": false,
            "datareporting.policy.dataSubmissionEnabled": false,
        },
    });
    try {
        await runPhone(browser, 360, 740);
        await runPhone(browser, 390, 844);
        await runPhone(browser, 768, 1024);
        await runDesktop(browser);
    } finally {
        try {
            await browser.close();
        } catch (error) {
            /* the crash path is already reported by the failing call */
        }
    }
}

function browserCrashed(error) {
    return /browser has been closed|Target page, context or browser|NS_ERROR|crash/i
        .test(String(error && error.message ? error.message : error));
}

(async () => {
    try {
        await runAll();
    } catch (error) {
        /* Headless Firefox can be OOM-killed when the host is busy; one clean
         * relaunch distinguishes that from a layout regression. */
        if (!browserCrashed(error)) throw error;
        console.error("WARN: Firefox closed mid-run, retrying once:", error.message);
        passed = 0;
        failed = 0;
        await runAll();
    }
    console.log("issue_3749_project_mobile_geometry: " + passed + " passed, " + failed + " failed");
    process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
    console.error("FAIL:", error && error.stack ? error.stack : error);
    process.exit(1);
});
