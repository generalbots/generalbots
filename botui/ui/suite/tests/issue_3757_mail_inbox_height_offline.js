#!/usr/bin/env node
"use strict";

/*
 * #3757 — a populated inbox must stay inside its window.
 *
 * Offline geometry contract: a real Chromium engine renders the shipped Mail
 * CSS, the shipped mail-layout.js rail and synthetic rows. The 738px window
 * body must not grow, #mail-list is the one internal scroll owner, and adding
 * 988 rows must not move the page. No server, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3757_mail_inbox_height_offline.js
 * Browser override: ISSUE_3757_BROWSER=/path/to/chromium
 */

const fs = require("fs");
const path = require("path");
const { chromium } = require("../../../node_modules/playwright");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE_CSS = path.join(ROOT, "botui/ui/suite/css");
const MAIL = path.join(ROOT, "botui/ui/suite/mail");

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
        (_match, _quote, href) => readCss(path.resolve(path.dirname(file), href.split("?")[0])),
    );
}

function findBrowser() {
    const candidates = [
        process.env.ISSUE_3757_BROWSER,
        process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE,
        "/usr/bin/brave-browser",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/opt/brave.com/brave/brave",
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

function rowMarkup(index) {
    const unread = index % 7 === 0 ? " unread" : "";
    return `<div class="mail-item-thread${unread}" data-index="${index}">
      <input class="mail-item-checkbox" type="checkbox" aria-label="Select message ${index}">
      <div class="mail-header">
        <span class="account-dot" style="color:#F28C28"></span>
        <span class="mail-from">Sender number ${index} with a deliberately long display name</span>
        <span class="mail-time">10:${String(index % 60).padStart(2, "0")}</span>
      </div>
      <div class="mail-subject">Subject line ${index} — a realistic conversation title that stays on one line</div>
      <div class="mail-preview">Preview text ${index} with enough words for two rendered lines of message body summary and no accidental overflow.</div>
    </div>`;
}

function rowsMarkup(from, count) {
    const rows = [];
    for (let i = from; i < from + count; i += 1) rows.push(rowMarkup(i));
    return rows.join("");
}

const fixtureCss = `
  *, *::before, *::after { box-sizing: border-box; }
  html, body { margin: 0; min-height: 100%; }
  :root {
    --text: #333; --text-secondary: #666; --surface: #fff; --surface-hover: #f5f5f5;
    --border: #ddd; --bg: #fff; --text-2xs: 11px; --text-sm: 13px;
    --primary-hover: #d4751c; --primary-light: #fff1e2; --z-sticky: 10;
  }
  #window {
    position: absolute; left: 56px; top: 94px;
    width: min(1280px, 100vw); height: min(738px, 100vh);
    overflow-y: auto;
  }
  @media (max-width: 720px) { #window { left: 0; top: 0; } }
  #window > .gb-window-content { height: 100%; min-height: 0; }
`;

const css = [
    readCss(path.join(SUITE_CSS, "identity-tokens.css")),
    readCss(path.join(MAIL, "mail.css")),
    readCss(path.join(SUITE_CSS, "gb-panes.css")),
    fixtureCss,
].join("\n");
const layoutJs = fs.readFileSync(path.join(MAIL, "mail-layout.js"), "utf8");

function fixtureHtml() {
    return `<!doctype html><html><head><meta charset="utf-8"><style>${css}</style></head>
<body>
  <div id="window" class="window-body gb-window-surface" data-gb-window-app="mail">
    <div class="gb-window-content">
      <div id="mailTplSlot1"></div>
      <div id="mailTplSlot4"></div>
    </div>
  </div>
  <script>${layoutJs}</script>
</body></html>`;
}

async function seed(page, count) {
    await page.evaluate((rows) => {
        document.getElementById("mail-list").innerHTML = rows;
    }, rowsMarkup(0, count));
}

async function appendRows(page, from, count) {
    await page.evaluate(({ html }) => {
        document.getElementById("mail-list").insertAdjacentHTML("beforeend", html);
    }, { html: rowsMarkup(from, count) });
}

async function measure(page) {
    return page.evaluate(() => {
        const one = (selector) => {
            const el = document.querySelector(selector);
            if (!el) throw new Error("missing " + selector);
            const style = getComputedStyle(el);
            return {
                cw: el.clientWidth,
                ch: el.clientHeight,
                sw: el.scrollWidth,
                sh: el.scrollHeight,
                oy: style.overflowY,
                top: el.getBoundingClientRect().top,
                bottom: el.getBoundingClientRect().bottom,
            };
        };
        const list = document.getElementById("mail-list");
        const toolbar = document.querySelector(".mail-toolbar");
        const last = list.lastElementChild;
        const scrollOwners = Array.from(document.querySelectorAll("#mailTplSlot1 *"))
            .filter((el) => el.scrollHeight > el.clientHeight + 1)
            .filter((el) => /(auto|scroll)/.test(getComputedStyle(el).overflowY))
            .map((el) => el.id || el.className);
        return {
            viewport: { w: innerWidth, h: innerHeight },
            page: {
                sw: document.documentElement.scrollWidth,
                sh: document.documentElement.scrollHeight,
            },
            body: one("#window"),
            content: one(".gb-window-content"),
            slot: one("#mailTplSlot1"),
            layout: one(".mail-layout"),
            main: one(".mail-main"),
            panes: one(".mail-panes"),
            list: one("#mail-list"),
            reader: one("#mail-content"),
            rail: one(".mail-rail-body"),
            toolbarTop: toolbar.getBoundingClientRect().top,
            lastRowBottom: last ? last.getBoundingClientRect().bottom : 0,
            scrollOwners: scrollOwners,
        };
    });
}

function bounded(part, label) {
    check(
        part.sh <= part.ch + 1,
        label + " scrollHeight stays inside clientHeight",
        { scrollHeight: part.sh, clientHeight: part.ch },
    );
}

(async () => {
    const executablePath = findBrowser();
    if (!executablePath) {
        console.error("FAIL: no Chromium-family browser found for the #3757 geometry contract");
        process.exit(2);
    }

    const browser = await chromium.launch({
        executablePath,
        headless: true,
        args: ["--no-sandbox", "--disable-dev-shm-usage"],
    });

    try {
        const page = await browser.newPage({ viewport: { width: 1363, height: 936 } });
        await page.setContent(fixtureHtml(), { waitUntil: "load" });

        await seed(page, 12);
        const baseline = await measure(page);
        await appendRows(page, 12, 988);
        const full = await measure(page);

        check(full.body.ch === 738, "the fixture window body keeps its 738px client height", full.body);
        bounded(full.body, "window body");
        bounded(full.content, ".gb-window-content");
        bounded(full.slot, "#mailTplSlot1");
        bounded(full.layout, ".mail-layout");
        bounded(full.main, ".mail-main");
        bounded(full.panes, ".mail-panes");

        check(full.list.sh > full.list.ch + 1, "#mail-list scrolls its 1000 rows", {
            scrollHeight: full.list.sh,
            clientHeight: full.list.ch,
        });
        check(/(auto|scroll)/.test(full.list.oy), "#mail-list is a scroll container", full.list.oy);
        check(
            full.scrollOwners.length === 1 && full.scrollOwners[0] === "mail-list",
            "#mail-list is the single internal scroll owner",
            full.scrollOwners,
        );

        check(
            Math.abs(full.page.sh - baseline.page.sh) <= 1,
            "the page scrollHeight does not grow when 988 rows are added",
            { before: baseline.page.sh, after: full.page.sh },
        );
        check(full.page.sh <= full.viewport.h + 1, "the page stays inside the viewport", full.page);
        check(full.page.sw <= full.viewport.w + 1, "the page has no horizontal overflow", full.page);
        check(full.body.sw <= full.body.cw + 1, "the window body has no horizontal overflow", full.body);
        check(full.slot.sw <= full.slot.cw + 1, "#mailTplSlot1 has no horizontal overflow", full.slot);
        check(full.list.sw <= full.list.cw + 1, "#mail-list has no horizontal overflow", full.list);

        await page.evaluate(() => {
            const list = document.getElementById("mail-list");
            list.scrollTop = list.scrollHeight;
        });
        const scrolled = await measure(page);
        check(
            Math.abs(scrolled.toolbarTop - full.toolbarTop) <= 1,
            "scrolling the list leaves the window toolbar in place",
            { before: full.toolbarTop, after: scrolled.toolbarTop },
        );
        check(scrolled.list.bottom >= scrolled.lastRowBottom - 1, "the last message row is reachable", {
            listBottom: scrolled.list.bottom,
            lastRowBottom: scrolled.lastRowBottom,
        });
        check(scrolled.list.sh > scrolled.list.ch + 1, "the list still owns its internal scroll", scrolled.list);

        const compact = await browser.newPage({ viewport: { width: 390, height: 660 } });
        await compact.setContent(fixtureHtml(), { waitUntil: "load" });
        await seed(compact, 1000);
        const narrow = await measure(compact);
        bounded(narrow.body, "390px window body");
        bounded(narrow.content, "390px .gb-window-content");
        bounded(narrow.slot, "390px #mailTplSlot1");
        check(narrow.list.sh > narrow.list.ch + 1, "the compact list scrolls", narrow.list);
        check(narrow.page.sw <= narrow.viewport.w + 1, "the 390px page has no horizontal overflow", narrow.page);
        check(narrow.body.sw <= narrow.body.cw + 1, "the 390px window body has no horizontal overflow", narrow.body);
        await compact.close();
    } finally {
        await browser.close();
    }

    console.log(`issue_3757_mail_inbox_height_offline: ${passed} passed, ${failed} failed`);
    process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
    console.error("FAIL:", error && error.stack ? error.stack : error);
    process.exit(1);
});
