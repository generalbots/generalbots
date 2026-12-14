#!/usr/bin/env node
"use strict";

/*
 * #3824 — Docs mobile: previewing Find and replace pushed the query above the
 * visible window. The dialog was a centered flex column with no height limit,
 * so at 360x300 its top sat at -147px and the Find input at -75px.
 *
 * This offline geometry contract renders the shipped Docs CSS and the shipped
 * docs/modules/21_find_replace.js (no server, no network, no cargo) with 25
 * "Budget supplies" paragraphs. It opens the real dialog, types "Budget" and
 * activates #fr-preview-btn, then asserts:
 *   - the Find input stays inside the visual viewport (top >= 0);
 *   - the Find input and the bounded preview are both inside the viewport;
 *   - the dialog itself fits the viewport and is the one form scroll owner;
 *   - the backdrop/document do not scroll behind the modal;
 *   - every text/select/button target is at least 44px;
 *   - neither the page nor the dialog has horizontal overflow.
 *
 * The 390x844 -> 390x390 -> 360x300 sequence mirrors the issue repro: open a
 * preview at full height, then shrink the window without reopening the dialog.
 *
 * Run: node botui/ui/suite/tests/issue_3824_docs_mobile_find_offline.js
 * Browser override: ISSUE_3824_BROWSER=/path/to/chromium
 */

const fs = require("fs");
const path = require("path");
const { chromium } = require("../../../node_modules/playwright");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const MODULE = path.join(SUITE, "docs/modules/21_find_replace.js");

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
        process.env.ISSUE_3824_BROWSER,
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

const css = [
    readCss(path.join(SUITE, "css/identity-tokens.css")),
    readCss(path.join(SUITE, "css/base/01_root.css")),
    readCss(path.join(SUITE, "css/suite.css")),
    readCss(path.join(SUITE, "docs/docs-mobile.css")),
    readCss(path.join(SUITE, "docs/docs-nav.css")),
].join("\n");

const paragraphs = Array.from({ length: 25 }, (_unused, index) =>
    `<p>Budget supplies paragraph ${index + 1} for the quarterly review.</p>`
).join("");

function fixtureHtml() {
    return `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${css}
  html, body { margin: 0; }
  #docs-app { min-height: 100vh; }
</style></head>
<body>
  <div class="gb-app docs-app" id="docs-app" data-gb-app="docs">
    <div class="docs-toolbar" role="toolbar"><div class="docs-toolbar-row">Docs</div></div>
    <div class="docs-main">
      <article class="docs-doc-view" id="fixture-article">${paragraphs}</article>
    </div>
  </div>
  <div class="modal-host" id="docs-modal-container"></div>
</body></html>`;
}

const navStub = `
window.DocsNav = {
  tr: function (key, fallback, params) {
    var text = fallback || key;
    if (params && typeof params.n !== "undefined") {
      text = text.replace("{$n}", String(params.n));
    }
    return text;
  },
  escapeHtml: function (value) {
    return String(value).replace(/[&<>"']/g, function (character) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[character];
    });
  },
  status: function (message) { window.__statuses.push(message); },
  save: function () {},
  validateHtml: function () { return { ok: true, error: "" }; },
  getArticle: function () { return document.getElementById("fixture-article"); },
  searchScopes: function (article) {
    return Array.prototype.map.call(article.querySelectorAll("p"), function (block) {
      return { scope: "body", node: block, text: block.textContent };
    });
  },
  undoReplace: function () { return true; },
  currentMatch: function () { return null; },
  refreshPane: function () {},
  jumpTo: function () {}
};
window.__statuses = [];
`;

async function openPreview(page) {
    await page.setContent(fixtureHtml(), { waitUntil: "load" });
    await page.evaluate(navStub);
    await page.addScriptTag({ content: fs.readFileSync(MODULE, "utf8") });
    await page.evaluate(() => {
        window.DocsNav.openFindReplace();
        document.getElementById("fr-find").value = "Budget";
        document.getElementById("fr-replace").value = "Supplies";
        document.getElementById("fr-preview-btn").click();
    });
    await page.evaluate(() =>
        new Promise((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(resolve))
        )
    );
}

async function measure(page) {
    return page.evaluate(() => {
        const box = (selector) => {
            const el = document.querySelector(selector);
            if (!el) return null;
            const rect = el.getBoundingClientRect();
            const style = getComputedStyle(el);
            return {
                top: rect.top,
                bottom: rect.bottom,
                left: rect.left,
                right: rect.right,
                width: rect.width,
                height: rect.height,
                clientH: el.clientHeight,
                scrollH: el.scrollHeight,
                clientW: el.clientWidth,
                scrollW: el.scrollWidth,
                overflowY: style.overflowY,
                position: style.position,
                topInset: style.top,
                overscrollY: style.overscrollBehaviorY,
                maxHeight: style.maxHeight,
            };
        };
        const dialog = document.querySelector(".gb-fr-dialog");
        const preview = document.querySelector("#fr-result");
        return {
            viewport: { width: innerWidth, height: innerHeight },
            document: {
                scrollWidth: document.documentElement.scrollWidth,
                scrollHeight: document.documentElement.scrollHeight,
                scrollY: window.scrollY,
                bodyOverflowY: getComputedStyle(document.body).overflowY,
            },
            dialog: box(".gb-fr-dialog"),
            backdrop: box(".gb-fr-backdrop"),
            title: box("#gb-fr-title"),
            find: box("#fr-find"),
            replace: box("#fr-replace"),
            preview: box("#fr-result"),
            rows: document.querySelectorAll(".gb-fr-preview-row").length,
            status: (window.__statuses || []).slice(-1)[0] || "",
            controls: Array.from(dialog.querySelectorAll(
                'input[type="text"], select, button'
            )).map((el) => ({
                id: el.id || el.tagName,
                height: el.getBoundingClientRect().height,
            })),
            furtherFormScrollers: Array.from(dialog.children).filter((el) =>
                el !== preview &&
                /(auto|scroll)/.test(getComputedStyle(el).overflowY) &&
                el.scrollHeight > el.clientHeight + 1
            ).map((el) => el.id || el.className),
        };
    });
}

function assertGeometry(measured, label) {
    const viewportHeight = measured.viewport.height;
    const viewportWidth = measured.viewport.width;
    const { find, preview, dialog, backdrop, document: page } = measured;

    check(measured.rows === 25, `${label}: the preview rendered 25 matches`, measured.rows);
    check(find != null && preview != null && dialog != null, `${label}: dialog nodes exist`);

    check(find.top >= -0.5, `${label}: Find input top is not above the viewport`, {
        top: find.top,
    });
    check(find.bottom <= viewportHeight + 0.5, `${label}: Find input bottom stays in the viewport`, {
        bottom: find.bottom,
        viewportHeight,
    });
    check(preview.top >= -0.5, `${label}: preview top is not above the viewport`, {
        top: preview.top,
    });
    check(preview.bottom <= viewportHeight + 0.5, `${label}: preview bottom stays in the viewport`, {
        bottom: preview.bottom,
        viewportHeight,
    });
    check(preview.top >= find.bottom - 0.5, `${label}: the preview follows the Find input`, {
        findBottom: find.bottom,
        previewTop: preview.top,
    });
    check(
        preview.height > 0 && preview.height <= 162.5 &&
            parseFloat(preview.maxHeight) <= 160.5,
        `${label}: the preview height is bounded`,
        { height: preview.height, maxHeight: preview.maxHeight },
    );

    check(dialog.top >= -0.5, `${label}: the dialog starts inside the viewport`, { top: dialog.top });
    check(dialog.bottom <= viewportHeight + 0.5, `${label}: the dialog ends inside the viewport`, {
        bottom: dialog.bottom,
        viewportHeight,
    });
    check(/auto|scroll/.test(dialog.overflowY), `${label}: the dialog owns the form scroll`, {
        overflowY: dialog.overflowY,
    });
    check(
        measured.furtherFormScrollers.length === 0,
        `${label}: no nested form section competes with the dialog scroll`,
        measured.furtherFormScrollers,
    );

    check(backdrop.overflowY === "hidden", `${label}: the backdrop never scrolls`, {
        overflowY: backdrop.overflowY,
    });
    check(
        backdrop.scrollH <= backdrop.clientH + 1,
        `${label}: the backdrop has no scrollable overflow`,
        { scrollHeight: backdrop.scrollH, clientHeight: backdrop.clientH },
    );
    check(page.bodyOverflowY === "hidden", `${label}: the document behind the modal is locked`, {
        bodyOverflowY: page.bodyOverflowY,
    });

    check(measured.title.position === "sticky", `${label}: the dialog title is sticky`, {
        position: measured.title.position,
        top: measured.title.topInset,
    });
    check(
        measured.preview.overscrollY !== "contain",
        `${label}: the preview list does not trap touch scrolling`,
        { overscrollBehaviorY: measured.preview.overscrollY },
    );

    const shortTargets = measured.controls.filter((control) => control.height < 43.5);
    check(shortTargets.length === 0, `${label}: every control keeps a 44px target`, shortTargets);

    check(page.scrollWidth <= viewportWidth + 1, `${label}: the page has no horizontal overflow`, {
        scrollWidth: page.scrollWidth,
        viewportWidth,
    });
    check(
        dialog.scrollW <= dialog.clientW + 1,
        `${label}: the dialog has no horizontal overflow`,
        { scrollWidth: dialog.scrollW, clientWidth: dialog.clientW },
    );
}

(async () => {
    const executablePath = findBrowser();
    if (!executablePath) {
        console.error("FAIL: no Chromium-family browser found for the #3824 geometry contract");
        process.exit(2);
    }

    const browser = await chromium.launch({
        executablePath,
        headless: true,
        args: ["--no-sandbox", "--disable-dev-shm-usage"],
    });

    try {
        // The reported repro: open the preview at 390x844, then shrink the
        // window to 390x390 and 360x300 without reopening the dialog.
        const repro = await browser.newPage({ viewport: { width: 390, height: 844 } });
        await openPreview(repro);

        const full = await measure(repro);
        assertGeometry(full, "390x844");

        await repro.setViewportSize({ width: 390, height: 390 });
        await repro.evaluate(() =>
            new Promise((resolve) =>
                requestAnimationFrame(() => requestAnimationFrame(resolve))
            )
        );
        const square = await measure(repro);
        assertGeometry(square, "390x390");

        await repro.setViewportSize({ width: 360, height: 300 });
        await repro.evaluate(() =>
            new Promise((resolve) =>
                requestAnimationFrame(() => requestAnimationFrame(resolve))
            )
        );
        const short = await measure(repro);
        assertGeometry(short, "360x300");
        check(short.find.top >= 0, "360x300: the original regression is gone (Find top >= 0)", {
            top: short.find.top,
        });
        await repro.close();

        // A dialog opened straight into the short window must behave the same.
        const direct = await browser.newPage({ viewport: { width: 360, height: 300 } });
        await openPreview(direct);
        const opened = await measure(direct);
        assertGeometry(opened, "360x300 fresh open");
        await direct.close();

        // A normal phone portrait keeps the same contract.
        const portrait = await browser.newPage({ viewport: { width: 360, height: 640 } });
        await openPreview(portrait);
        const tall = await measure(portrait);
        assertGeometry(tall, "360x640");
        await portrait.close();
    } finally {
        await browser.close();
    }

    console.log(`issue_3824_docs_mobile_find_offline: ${passed} passed, ${failed} failed`);
    process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
    console.error("FAIL:", error && error.stack ? error.stack : error);
    process.exit(1);
});
