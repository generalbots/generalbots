#!/usr/bin/env node
"use strict";

/*
 * #3825 — the Sheet overflow menu presented the two hidden colour storage
 * fields as user commands. Because those inputs have no accessible name, the
 * builder fell back to the literal "Command", so the phone menu read:
 *
 *   Font size / Command / Fill color / Command / Text color / Align left
 *
 * This offline contract loads the shipped Sheet toolbar markup, the shipped
 * overflow CSS and sheet-inline/04_toolbar_overflow.js at 320, 390 and 760 px.
 * It opens the real overflow menu and asserts:
 *   - no entry is labelled "Command" (or any other placeholder);
 *   - neither #fillColorBtn nor #textColorBtn (hidden storage inputs) becomes
 *     an entry; the visible button triggers remain;
 *   - Fill color and Text color appear once, in that order, after Font size;
 *   - every entry either is an enabled button that dispatches its action or is
 *     aria-disabled with a visible reason;
 *   - arrow/Home/End/Escape keyboard navigation works and Escape returns focus
 *     to the chevron;
 *   - every row keeps the 44px touch target.
 *
 * Run: node botui/ui/suite/tests/issue_3825_sheet_command_entries_offline.js
 * Browser override: ISSUE_3825_BROWSER=/path/to/chromium
 */

const fs = require("fs");
const path = require("path");
const { chromium } = require("../../../node_modules/playwright");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const SHEET = path.join(SUITE, "sheet");
const MODULE = path.join(SHEET, "sheet-inline/04_toolbar_overflow.js");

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

function findBrowser() {
    const candidates = [
        process.env.ISSUE_3825_BROWSER,
        process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE,
        "/usr/bin/brave-browser",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
    ].filter(Boolean);
    for (const candidate of candidates) {
        if (fs.existsSync(candidate)) return candidate;
    }
    try {
        const bundled = chromium.executablePath();
        if (bundled && fs.existsSync(bundled)) return bundled;
    } catch (_error) {
        /* no bundled browser */
    }
    return null;
}

const css = [
    readCss(path.join(SUITE, "css/identity-tokens.css")),
    readCss(path.join(SUITE, "css/palette-tokens.css")),
    readCss(path.join(SUITE, "css/palette-tokens-part2.css")),
    readCss(path.join(SHEET, "css/00_palette.css")),
    readCss(path.join(SHEET, "css/00_base.css")),
    readCss(path.join(SHEET, "css/01_toolbar.css")),
    readCss(path.join(SHEET, "css/04_context_menus.css")),
].join("\n");

async function readToolbarMarkup(browser) {
    const page = await browser.newPage();
    const sheetHtml = fs.readFileSync(path.join(SHEET, "sheet.html"), "utf8");
    const markupOnly = sheetHtml
        .replace(/<script\b[\s\S]*?<\/script>/gi, "")
        .replace(/<link\b[^>]*\/?>/gi, "");
    await page.setContent(
        `<!doctype html><html><body>${markupOnly}</body></html>`,
        { waitUntil: "domcontentloaded" },
    );
    const toolbar = await page.evaluate(() => {
        const app = document.querySelector("#sheet-app");
        const row = app && app.querySelector(".sheet-toolbar");
        return row ? row.outerHTML : "";
    });
    await page.close();
    return toolbar;
}

function fixtureHtml(toolbarMarkup) {
    return `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${css}
  html, body { margin: 0; height: 100%; }
  #sheet-app { height: 100vh; }
  .sheet-content { flex: 1 1 auto; min-height: 0; }
</style></head>
<body>
  <div class="gb-app sheet-app" id="sheet-app" data-gb-app="sheets">
    ${toolbarMarkup}
    <div class="sheet-content"></div>
  </div>
</body></html>`;
}

async function openMenu(page) {
    const chevron = "#sheet-app .sheet-toolbar-row-main > .toolbar-overflow-btn";
    await page.waitForFunction(
        (selector) => {
            const button = document.querySelector(selector);
            return !!button && button.classList.contains("visible");
        },
        chevron,
    );
    await page.click(chevron);
    await page.waitForFunction(() => {
        return Array.from(document.querySelectorAll(".toolbar-overflow-menu"))
            .some((menu) => !menu.hidden);
    });
}

function readMenu(page) {
    return page.evaluate(() => {
        const menu = Array.from(document.querySelectorAll(".toolbar-overflow-menu"))
            .find((candidate) => !candidate.hidden);
        if (!menu) return null;
        const entries = Array.from(menu.querySelectorAll('.tb-overflow-item'));
        const viewport = { width: innerWidth, height: innerHeight };
        const menuRect = menu.getBoundingClientRect();
        return {
            viewport,
            menu: {
                left: menuRect.left,
                right: menuRect.right,
                width: menuRect.width,
                scrollWidth: menu.scrollWidth,
                clientWidth: menu.clientWidth,
            },
            entries: entries.map((entry) => {
                const reason = entry.querySelector(".tb-overflow-reason");
                const rect = entry.getBoundingClientRect();
                return {
                    tag: entry.tagName,
                    label: entry.getAttribute("data-command-label") || "",
                    text: (entry.textContent || "").trim(),
                    sourceId: entry.getAttribute("data-source-id") || "",
                    sourceTag: entry.getAttribute("data-source-tag") || "",
                    role: entry.getAttribute("role") || "",
                    type: entry.type || "",
                    ariaDisabled: entry.getAttribute("aria-disabled") || "",
                    reason: reason ? (reason.textContent || "").trim() : "",
                    height: rect.height,
                    active: document.activeElement === entry,
                };
            }),
        };
    });
}

function assertMenu(measured, label) {
    check(measured != null, `${label}: overflow menu exists`);
    if (!measured) return;

    const entries = measured.entries;
    const labels = entries.map((entry) => entry.label);
    const enabled = entries.filter((entry) => entry.ariaDisabled !== "true");
    const disabled = entries.filter((entry) => entry.ariaDisabled === "true");

    check(labels.length > 0, `${label}: menu lists commands`, labels);
    check(
        labels.every((text) => text && !/^command$/i.test(text)),
        `${label}: no placeholder "Command" entry survives`,
        labels,
    );
    check(
        !/\bCommand\b/.test(entries.map((entry) => entry.text).join(" ")),
        `${label}: no visible row reads as the raw "Command" placeholder`,
        entries.map((entry) => entry.text),
    );

    const hiddenFieldEntries = entries.filter((entry) =>
        entry.sourceTag === "input" &&
        (entry.sourceId === "fillColorBtn" || entry.sourceId === "textColorBtn")
    );
    check(
        hiddenFieldEntries.length === 0,
        `${label}: hidden colour storage fields are not menu entries`,
        hiddenFieldEntries,
    );

    const fill = labels.filter((text) => text === "Fill color").length;
    const text = labels.filter((text) => text === "Text color").length;
    check(fill === 1, `${label}: one Fill color entry`, fill);
    check(text === 1, `${label}: one Text color entry`, text);
    const fillIndex = labels.indexOf("Fill color");
    const textIndex = labels.indexOf("Text color");
    const fontSizeIndex = labels.indexOf("Font size");
    check(
        fillIndex >= 0 && textIndex > fillIndex,
        `${label}: Fill color precedes Text color`,
        { fillIndex, textIndex },
    );
    if (fontSizeIndex >= 0) {
        check(
            fontSizeIndex < fillIndex,
            `${label}: colour pickers follow Font size`,
            { fontSizeIndex, fillIndex },
        );
    }

    for (const entry of entries) {
        if (entry.ariaDisabled === "true") {
            check(
                entry.reason.length > 0,
                `${label}: disabled entry "${entry.label}" shows a reason`,
                entry,
            );
            continue;
        }
        check(
            entry.tag === "BUTTON" && entry.type === "button" && entry.role === "menuitem",
            `${label}: enabled entry "${entry.label}" is an activatable menuitem`,
            entry,
        );
        check(
            entry.label.length > 0,
            `${label}: enabled entry has an accessible command name`,
            entry,
        );
    }
    check(
        enabled.length + disabled.length === entries.length,
        `${label}: every entry is either enabled or explicitly disabled`,
    );

    const shortRows = entries.filter((entry) => entry.height < 43.5);
    check(shortRows.length === 0, `${label}: every menu row keeps a 44px target`, shortRows);

    check(
        measured.menu.scrollWidth <= measured.menu.clientWidth + 1,
        `${label}: the menu has no horizontal overflow`,
        measured.menu,
    );
    check(
        measured.menu.left >= 0 && measured.menu.right <= measured.viewport.width + 1,
        `${label}: the menu stays inside the viewport`,
        { menu: measured.menu, viewport: measured.viewport },
    );
}

async function runWidth(browser, width, toolbarMarkup) {
    const label = `${width}px`;
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    try {
        await page.setContent(fixtureHtml(toolbarMarkup), { waitUntil: "load" });
        await page.addScriptTag({ content: fs.readFileSync(MODULE, "utf8") });

        await page.evaluate(() => {
            window.__fillClicks = 0;
            window.__textClicks = 0;
            const fill = document.querySelector('[data-gb-color-for="fillColorBtn"]');
            const text = document.querySelector('[data-gb-color-for="textColorBtn"]');
            if (fill) fill.addEventListener("click", (event) => {
                event.preventDefault();
                window.__fillClicks += 1;
            });
            if (text) text.addEventListener("click", (event) => {
                event.preventDefault();
                window.__textClicks += 1;
            });
        });

        await openMenu(page);
        const measured = await readMenu(page);
        assertMenu(measured, label);

        const firstFocused = await page.evaluate(() => ({
            label: (document.activeElement &&
                document.activeElement.getAttribute("data-command-label")) || "",
            role: (document.activeElement &&
                document.activeElement.getAttribute("role")) || "",
        }));
        check(
            firstFocused.role === "menuitem" && firstFocused.label.length > 0,
            `${label}: opening the menu focuses its first command`,
            firstFocused,
        );

        await page.keyboard.press("ArrowDown");
        const second = await page.evaluate(() => ({
            label: (document.activeElement &&
                document.activeElement.getAttribute("data-command-label")) || "",
            index: Array.from(document.querySelectorAll(
                ".toolbar-overflow-menu:not([hidden]) .tb-overflow-item[role='menuitem']"
            )).indexOf(document.activeElement),
        }));
        check(second.index === 1, `${label}: ArrowDown moves to the second command`, second);

        await page.keyboard.press("End");
        const last = await page.evaluate(() => {
            const items = Array.from(document.querySelectorAll(
                ".toolbar-overflow-menu:not([hidden]) .tb-overflow-item[role='menuitem']"
            ));
            return { index: items.indexOf(document.activeElement), count: items.length };
        });
        check(
            last.count > 1 && last.index === last.count - 1,
            `${label}: End moves to the last command`,
            last,
        );

        await page.keyboard.press("Home");
        const home = await page.evaluate(() => {
            const items = Array.from(document.querySelectorAll(
                ".toolbar-overflow-menu:not([hidden]) .tb-overflow-item[role='menuitem']"
            ));
            return items.indexOf(document.activeElement);
        });
        check(home === 0, `${label}: Home returns to the first command`, home);

        await page.keyboard.press("Escape");
        const escaped = await page.evaluate(() => {
            const menu = Array.from(document.querySelectorAll(".toolbar-overflow-menu"))
                .find((candidate) => !candidate.hidden);
            const chevron = document.querySelector(
                "#sheet-app .sheet-toolbar-row-main > .toolbar-overflow-btn"
            );
            return {
                menuOpen: !!menu,
                focusOnChevron: document.activeElement === chevron,
                expanded: chevron ? chevron.getAttribute("aria-expanded") : null,
            };
        });
        check(
            !escaped.menuOpen && escaped.focusOnChevron && escaped.expanded === "false",
            `${label}: Escape closes the menu and returns focus to the chevron`,
            escaped,
        );

        // A disabled real command must stay visible with its reason instead of
        // closing the menu as if the tap had done something.
        await page.evaluate(() => {
            const align = document.getElementById("alignLeftBtn");
            if (align) {
                align.disabled = true;
                align.setAttribute("data-disabled-reason", "Align left is unavailable");
            }
        });
        await openMenu(page);
        const withDisabled = await readMenu(page);
        const alignEntry = withDisabled &&
            withDisabled.entries.find((entry) => entry.label === "Align left");
        check(!!alignEntry, `${label}: disabled Align left remains discoverable`, withDisabled);
        if (alignEntry) {
            check(
                alignEntry.ariaDisabled === "true" &&
                alignEntry.reason === "Align left is unavailable",
                `${label}: disabled entry shows its reason`,
                alignEntry,
            );
        }

        // Activate the real Fill color trigger through its menu entry.
        await page.evaluate(() => {
            const entries = Array.from(document.querySelectorAll(
                ".toolbar-overflow-menu:not([hidden]) .tb-overflow-item[role='menuitem']"
            ));
            const fill = entries.find((entry) =>
                entry.getAttribute("data-command-label") === "Fill color"
            );
            if (fill) fill.focus();
        });
        await page.keyboard.press("Enter");
        const fillClicks = await page.evaluate(() => window.__fillClicks);
        check(fillClicks === 1, `${label}: Enter on Fill color opens the fill picker`, fillClicks);
    } finally {
        await page.close();
    }
}

(async () => {
    const executablePath = findBrowser();
    if (!executablePath) {
        console.error("FAIL: no Chromium-family browser found for the #3825 contract");
        process.exit(2);
    }

    const browser = await chromium.launch({
        executablePath,
        headless: true,
        args: ["--no-sandbox", "--disable-dev-shm-usage"],
    });

    try {
        const toolbarMarkup = await readToolbarMarkup(browser);
        check(
            toolbarMarkup.includes('id="fillColorBtn"') &&
            toolbarMarkup.includes('data-gb-color-for="textColorBtn"'),
            "fixture carries the real Sheet colour storage fields and triggers",
        );
        for (const width of [320, 390, 760]) {
            await runWidth(browser, width, toolbarMarkup);
        }
    } finally {
        await browser.close();
    }

    console.log(`issue_3825_sheet_command_entries_offline: ${passed} passed, ${failed} failed`);
    process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
    console.error("FAIL:", error && error.stack ? error.stack : error);
    process.exit(1);
});
