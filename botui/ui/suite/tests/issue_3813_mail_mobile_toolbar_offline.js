#!/usr/bin/env node
"use strict";

/*
 * #3813 — Mail mobile Compose removed Attach and the whole message toolbar.
 *
 * Offline geometry contract: a real Chromium renders the shipped Mail CSS
 * (manifest order), the shipped mail-templates.js composer and the desktop
 * modal/button components. No server, network or cargo is used.
 *
 * At 320, 360, 390, 720 and 768 CSS px (the broken mobile band), with the
 * compose dialog open:
 *   1. the toolbar is visible (the <=768px rule that hid it is neutralised);
 *   2. Attach, the formatting essentials (B/I/U) and Send sit inside the
 *      viewport, each with a 44x44 tap target;
 *   3. the page has no horizontal overflow; the toolbar itself is the
 *      horizontal scroller when its tools do not fit, so nothing is clipped;
 *   4. at normal phone heights the message body is the single vertical scroll
 *      owner — long text scrolls inside it while the toolbar and Send stay in
 *      place, and the dialog/form never grow a second vertical scroller.
 *
 * A short window (<=600px tall, keyboard open or landscape) is the one case
 * where the body cannot be the scroll owner. #3820 measured that a form taller
 * than the dialog leaves the account and To rows above a body-only scroll
 * origin, so below that height the anchored slot (#mailTplSlot2) is the single
 * vertical scroll owner and the whole form — account, recipients, toolbar,
 * growing body and Send — scrolls inside it. That behaviour is pinned by
 * issue_3820_mail_short_compose_offline.js and must not be weakened here; the
 * short-window branch below asserts it instead of the tall-phone contract.
 *
 * The 769 and 820 widths are the first desktop widths and must keep the same
 * guarantees without the phone-only row rules.
 *
 * Run: node botui/ui/suite/tests/issue_3813_mail_mobile_toolbar_offline.js
 * Browser override: ISSUE_3813_BROWSER=/path/to/chromium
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
        process.env.ISSUE_3813_BROWSER,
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

const fixtureCss = `
  *, *::before, *::after { box-sizing: border-box; }
  html, body { margin: 0; padding: 0; }
  body {
    min-height: 100vh;
    background: var(--id-paper);
    color: var(--id-text);
    font-family: var(--id-font-sans);
    font-size: var(--id-text-base);
  }
`;

const css = [
    readCss(path.join(SUITE_CSS, "identity-tokens.css")),
    readCss(path.join(SUITE_CSS, "palette-tokens.css")),
    readCss(path.join(SUITE_CSS, "components/01_button.css")),
    readCss(path.join(SUITE_CSS, "components/02_form_actions.css")),
    readCss(path.join(MAIL, "mail.css")),
    fixtureCss,
].join("\n");

const templatesJs = fs.readFileSync(path.join(MAIL, "mail-templates.js"), "utf8");

function fixtureHtml() {
    return `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${css}</style></head>
<body>
  <dialog id="compose-modal" class="modal">
    <div id="mailTplSlot2"></div>
  </dialog>
  <div id="mailTplSlot3" hidden></div>
  <script>${templatesJs}</script>
</body></html>`;
}

function longBodyHtml() {
    const paragraphs = [];
    for (let i = 0; i < 40; i += 1) {
        paragraphs.push(
            `<p>Paragraph ${i + 1}: a realistic message body line that wraps at phone width and keeps the composer useful.</p>`,
        );
    }
    return paragraphs.join("");
}

async function openComposer(page) {
    await page.setContent(fixtureHtml(), { waitUntil: "load" });
    await page.evaluate(() => {
        const dialog = document.getElementById("compose-modal");
        dialog.showModal();
    });
}

async function measure(page) {
    return page.evaluate(() => {
        const rect = (element) => {
            if (!element) throw new Error("missing element");
            const box = element.getBoundingClientRect();
            const style = getComputedStyle(element);
            return {
                x: box.x,
                y: box.y,
                left: box.left,
                top: box.top,
                right: box.right,
                bottom: box.bottom,
                width: box.width,
                height: box.height,
                display: style.display,
                overflowX: style.overflowX,
                overflowY: style.overflowY,
                clientWidth: element.clientWidth,
                clientHeight: element.clientHeight,
                scrollWidth: element.scrollWidth,
                scrollHeight: element.scrollHeight,
                scrollLeft: element.scrollLeft,
                scrollTop: element.scrollTop,
            };
        };

        const dialog = document.getElementById("compose-modal");
        const slot = document.getElementById("mailTplSlot2");
        const form = document.getElementById("compose-form");
        const toolbar = document.querySelector("#compose-form .compose-toolbar");
        const body = document.getElementById("compose-body");
        const account = document.getElementById("compose-account");
        const attach = document.querySelector('#compose-form [data-gb-command="mail.attach"]');
        const bold = document.querySelector('#compose-form [data-gb-command="mail.bold"]');
        const italic = document.querySelector('#compose-form [data-gb-command="mail.italic"]');
        const underline = document.querySelector('#compose-form [data-gb-command="mail.underline"]');
        const send = document.querySelector('#compose-form button[type="submit"]');
        /* Direct command buttons plus the schedule toggle: the schedule menu
         * items (inside .schedule-wrap) are not toolbar controls until opened. */
        const buttons = toolbar
            ? Array.from(toolbar.querySelectorAll(':scope > button, :scope > .schedule-wrap > button'))
            : [];

        return {
            viewport: { width: innerWidth, height: innerHeight },
            page: {
                scrollWidth: document.documentElement.scrollWidth,
                clientWidth: document.documentElement.clientWidth,
                scrollHeight: document.documentElement.scrollHeight,
            },
            dialog: rect(dialog),
            slot: rect(slot),
            form: rect(form),
            toolbar: rect(toolbar),
            body: rect(body),
            account: rect(account),
            attach: rect(attach),
            bold: rect(bold),
            italic: rect(italic),
            underline: rect(underline),
            send: rect(send),
            attachLabel: attach ? attach.getAttribute("aria-label") : null,
            attachDisabled: attach ? attach.disabled : null,
            toolbarButtons: buttons.map(rect),
            visibleToolbarButtons: buttons.filter((button) => {
                const box = button.getBoundingClientRect();
                return box.width > 0 && box.height > 0;
            }).length,
        };
    });
}

function inViewport(part, viewport, label) {
    check(part.width > 0 && part.height > 0, label + " has a rendered box", part);
    check(part.left >= -0.5, label + " is not left of the viewport", part);
    check(part.right <= viewport.width + 0.5, label + " is not right of the viewport", part);
    check(part.top >= -0.5, label + " is not above the viewport", part);
    check(part.bottom <= viewport.height + 0.5, label + " is not below the viewport", part);
}

function tapTarget(part, label) {
    check(part.width >= 44, label + " keeps a 44px wide tap target", part);
    check(part.height >= 44, label + " keeps a 44px tall tap target", part);
}

async function runWidth(browser, width, height) {
    const label = width + "x" + height;
    const mobile = width <= 768;
    const page = await browser.newPage({ viewport: { width, height } });
    try {
        await openComposer(page);
        const base = await measure(page);
        const viewport = base.viewport;

        check(base.toolbar.display === "flex", label + " compose toolbar is display:flex", base.toolbar);
        check(base.toolbar.height >= 44, label + " toolbar row is at least 44px tall", base.toolbar);
        check(base.visibleToolbarButtons === base.toolbarButtons.length,
            label + " every toolbar control is rendered (none collapsed)",
            { visible: base.visibleToolbarButtons, total: base.toolbarButtons.length });
        check(base.visibleToolbarButtons >= 6,
            label + " the toolbar keeps attach plus the formatting controls",
            base.toolbarButtons.length);

        inViewport(base.attach, viewport, label + " Attach");
        tapTarget(base.attach, label + " Attach");
        check(base.attachLabel === "Attach file", label + " Attach keeps its accessible name", base.attachLabel);
        check(base.attachDisabled === false, label + " Attach is enabled before a file is chosen");

        /* Attach is ordered first on phones; the formatting essentials fit
         * next to it without scrolling. */
        inViewport(base.bold, viewport, label + " Bold");
        inViewport(base.italic, viewport, label + " Italic");
        inViewport(base.underline, viewport, label + " Underline");
        tapTarget(base.bold, label + " Bold");
        tapTarget(base.italic, label + " Italic");
        tapTarget(base.underline, label + " Underline");
        if (mobile) {
            check(base.attach.right <= base.bold.left + 0.5,
                label + " Attach is the first toolbar control",
                { attachRight: base.attach.right, boldLeft: base.bold.left });
        }

        inViewport(base.send, viewport, label + " Send");
        tapTarget(base.send, label + " Send");

        check(base.page.scrollWidth <= viewport.width + 1,
            label + " page has no horizontal overflow",
            { scrollWidth: base.page.scrollWidth, width: viewport.width });
        check(base.page.scrollWidth <= base.page.clientWidth + 1,
            label + " document has no horizontal overflow",
            base.page);
        check(base.dialog.left >= -0.5 && base.dialog.right <= viewport.width + 0.5,
            label + " compose dialog sits inside the viewport", base.dialog);

        /* Off-screen tools are reachable by scrolling the toolbar itself:
         * the row must never spill onto the page or be clipped vertically. */
        const toolbarScrolls = base.toolbar.scrollWidth > base.toolbar.clientWidth + 1;
        const offscreen = base.toolbarButtons.some((button) =>
            button.left < -0.5 || button.right > viewport.width + 0.5);
        check(!offscreen || toolbarScrolls,
            label + " off-screen tools live in the toolbar scroller, not on the page",
            { offscreen: offscreen, scrollWidth: base.toolbar.scrollWidth, clientWidth: base.toolbar.clientWidth });
        if (toolbarScrolls) {
            check(/(auto|scroll)/.test(base.toolbar.overflowX),
                label + " toolbar is the horizontal scroll owner", base.toolbar.overflowX);
        }
        if (mobile) {
            check(base.toolbar.overflowY === "hidden" || base.toolbar.overflowY === "clip",
                label + " toolbar never becomes a vertical scroller", base.toolbar.overflowY);
        }
        base.toolbarButtons.forEach((button, index) => {
            check(button.width >= 44 && button.height >= 44,
                label + " toolbar button " + index + " keeps a 44px target", button);
            check(button.top >= base.toolbar.top - 0.5 && button.bottom <= base.toolbar.bottom + 0.5,
                label + " toolbar button " + index + " is not clipped vertically",
                { button: button, toolbar: base.toolbar });
        });

        /* A long message scrolls inside the body at normal phone heights. In a
         * short window the corrected #3820 layout makes the anchored slot the
         * single scroll owner instead, so the form scrolls as a whole and the
         * account, recipients and Send stay reachable. Both branches keep the
         * dialog/form from adding a second vertical scroller. */
        await page.evaluate((html) => {
            document.getElementById("compose-body").innerHTML = html;
        }, longBodyHtml());
        const long = await measure(page);
        const shortWindow = mobile && height <= 600;
        if (shortWindow) {
            check(long.slot.scrollHeight > long.slot.clientHeight + 1,
                label + " short window the anchored slot owns the overflow",
                { scrollHeight: long.slot.scrollHeight, clientHeight: long.slot.clientHeight });
            check(/(auto|scroll)/.test(long.slot.overflowY),
                label + " short window the slot is the vertical scroll owner",
                long.slot.overflowY);
            check(long.body.overflowY === "visible",
                label + " short window the body grows instead of scrolling",
                long.body.overflowY);
            check(long.body.scrollHeight <= long.body.clientHeight + 1,
                label + " short window the body shows its whole message",
                { scrollHeight: long.body.scrollHeight, clientHeight: long.body.clientHeight });
            check(long.form.scrollHeight <= long.form.clientHeight + 1,
                label + " compose form is not a second vertical scroller",
                { scrollHeight: long.form.scrollHeight, clientHeight: long.form.clientHeight });
            check(long.dialog.scrollHeight <= long.dialog.clientHeight + 1,
                label + " compose dialog is not a second vertical scroller",
                { scrollHeight: long.dialog.scrollHeight, clientHeight: long.dialog.clientHeight });
            check(long.account.top >= long.dialog.top - 0.5 &&
                long.account.top < long.dialog.bottom,
                label + " short window the account row starts inside the dialog",
                { account: long.account, dialog: long.dialog });

            await page.evaluate(() => {
                const slot = document.getElementById("mailTplSlot2");
                slot.scrollTop = slot.scrollHeight;
            });
            const bottom = await measure(page);
            check(bottom.slot.scrollTop > 0,
                label + " short window the slot actually scrolled", bottom.slot.scrollTop);
            check(bottom.send.top >= -0.5 && bottom.send.bottom <= viewport.height + 0.5,
                label + " short window Send is reachable at the bottom of the form", bottom.send);
        } else {
            check(long.body.scrollHeight > long.body.clientHeight + 1,
                label + " compose body scrolls its long message",
                { scrollHeight: long.body.scrollHeight, clientHeight: long.body.clientHeight });
            check(/(auto|scroll)/.test(long.body.overflowY),
                label + " compose body owns the vertical scroll", long.body.overflowY);
            check(long.form.scrollHeight <= long.form.clientHeight + 1,
                label + " compose form is not a second vertical scroller",
                { scrollHeight: long.form.scrollHeight, clientHeight: long.form.clientHeight });
            check(long.dialog.scrollHeight <= long.dialog.clientHeight + 1,
                label + " compose dialog is not a second vertical scroller",
                { scrollHeight: long.dialog.scrollHeight, clientHeight: long.dialog.clientHeight });

            await page.evaluate(() => {
                const body = document.getElementById("compose-body");
                body.scrollTop = body.scrollHeight;
            });
            const scrolled = await measure(page);
            check(scrolled.body.scrollTop > 0, label + " the body actually scrolled", scrolled.body.scrollTop);
            check(Math.abs(scrolled.toolbar.top - long.toolbar.top) <= 1,
                label + " scrolling the body leaves the toolbar in place",
                { before: long.toolbar.top, after: scrolled.toolbar.top });
            check(Math.abs(scrolled.send.top - long.send.top) <= 1,
                label + " scrolling the body leaves Send in place",
                { before: long.send.top, after: scrolled.send.top });
            check(scrolled.send.bottom <= viewport.height + 0.5,
                label + " Send stays inside the viewport after the body scrolls", scrolled.send);
        }
    } finally {
        await page.close();
    }
}

(async () => {
    const executablePath = findBrowser();
    if (!executablePath) {
        console.error("FAIL: no Chromium-family browser found for the #3813 geometry contract");
        process.exit(2);
    }

    const browser = await chromium.launch({
        executablePath,
        headless: true,
        args: ["--no-sandbox", "--disable-dev-shm-usage"],
    });

    try {
        /* The issue measured 320 through 768 as the broken band; 769 and 820
         * are the first desktop widths and must stay unchanged. */
        await runWidth(browser, 320, 568);
        await runWidth(browser, 320, 480);
        await runWidth(browser, 360, 740);
        await runWidth(browser, 390, 844);
        await runWidth(browser, 390, 500);
        await runWidth(browser, 720, 720);
        await runWidth(browser, 768, 1024);
        await runWidth(browser, 769, 1024);
        await runWidth(browser, 820, 768);
    } finally {
        await browser.close();
    }

    console.log(`issue_3813_mail_mobile_toolbar_offline: ${passed} passed, ${failed} failed`);
    process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
    console.error("FAIL:", error && error.stack ? error.stack : error);
    process.exit(1);
});
