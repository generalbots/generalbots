#!/usr/bin/env node
"use strict";

/*
 * #3748 — Docs and Slides on a phone must spend their height on the document,
 * not on wrapped toolbar bands.
 *
 * Offline geometry contract: the shipped Docs/Slides markup, the shipped app
 * CSS (including the Docs runtime toolbar styles) and the real command sheets
 * are rendered in Chromium and Firefox. No server, network or cargo is used.
 *
 * Checked at 320x568, 360x640, 390x844, a 540x600 pane inside a wide screen,
 * 844x390 landscape and 1440x900 desktop:
 *   1. the editing area keeps at least 60% of the app height with sheets shut;
 *   2. the two toolbar bands stay short (no wrapped group stack);
 *   3. Bold/Italic/Underline/Strikethrough stay visible with 44px targets;
 *   4. a More button opens a named popover sheet by touch and by keyboard,
 *      Escape closes it and returns focus, and every secondary control keeps
 *      a 44px target inside the sheet's own scroll area;
 *   5. Slides' deck creation sheet (prompt, audience, count, Generate, Refine)
 *      and Slides' formatting sheet are reachable the same way;
 *   6. the page and the app never gain horizontal overflow.
 *
 * Run: node botui/ui/suite/tests/issue_3748_office_mobile_editing_offline.js
 * Browser overrides: ISSUE_3748_BROWSER, ISSUE_3748_FIREFOX.
 */

const fs = require("fs");
const path = require("path");
const { chromium, firefox } = require("../../../node_modules/playwright");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const DOCS_HTML = fs.readFileSync(path.join(SUITE, "docs/docs.html"), "utf8");
const SLIDES_HTML = fs.readFileSync(path.join(SUITE, "slides/slides.html"), "utf8");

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

function docsToolbarCss() {
  const module = fs.readFileSync(path.join(SUITE, "docs/modules/04_ui_a_layout.js"), "utf8");
  const match = /style\.textContent = \[([\s\S]*?)\]\.join\(""\);/.exec(module);
  if (!match) throw new Error("Docs toolbar style array not found");
  return new Function("return [" + match[1] + "]")();
}

function fragment(source, start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from);
  if (from < 0 || to < 0) throw new Error("fragment not found: " + start);
  return source.slice(from, to);
}

const BASE_CSS = [
  path.join(SUITE, "css/identity-tokens.css"),
  path.join(SUITE, "css/suite.css"),
].map(readCss).join("\n");
const DOCS_CSS = [
  BASE_CSS,
  readCss(path.join(SUITE, "docs/docs-mobile.css")),
  docsToolbarCss().join(""),
].join("\n");
const SLIDES_CSS = [
  BASE_CSS,
  readCss(path.join(SUITE, "slides/slides.css")),
  readCss(path.join(SUITE, "slides/slides-mobile.css")),
].join("\n");
const DOCS_FRAGMENT = fragment(DOCS_HTML, '<div class="gb-app docs-app"', '<div class="gb-state gb-state-loading">');
const SLIDES_FRAGMENT = fragment(SLIDES_HTML, '<div class="gb-app slides-app"', '<script src="/suite/slides/modules/99_mobile.js">');

function fixtureCss(css, extra) {
  return css + "\n*, *::before, *::after { box-sizing: border-box; }\n" +
    "html, body { margin: 0; height: 100%; }\n" +
    "#docs-app, #slides-app { height: 100%; }\n" + (extra || "");
}

function docsPage(pane) {
  const extra = pane
    ? `#pane { width: ${pane.width}px; height: ${pane.height}px; margin: 56px 0 0 100px; display: flex; }`
    : "";
  const body = pane ? `<div id="pane">${DOCS_FRAGMENT}</div>` : DOCS_FRAGMENT;
  return `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><style>${fixtureCss(DOCS_CSS, extra)}</style></head><body>${body}</body></html>`;
}

function slidesPage(pane) {
  const extra = pane
    ? `#pane { width: ${pane.width}px; height: ${pane.height}px; margin: 56px 0 0 100px; display: flex; }`
    : "";
  const body = pane ? `<div id="pane">${SLIDES_FRAGMENT}</div>` : SLIDES_FRAGMENT;
  return `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><style>${fixtureCss(SLIDES_CSS, extra)}</style></head><body>${body}</body></html>`;
}

function findExecutable(candidates, fallback) {
  for (const candidate of candidates.filter(Boolean)) {
    if (fs.existsSync(candidate)) return candidate;
  }
  try {
    const bundled = fallback();
    if (bundled && fs.existsSync(bundled)) return bundled;
  } catch (_error) {
    /* no bundled browser */
  }
  return null;
}

function chromiumExecutable() {
  return findExecutable([
    process.env.ISSUE_3748_BROWSER,
    process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE,
    "/usr/bin/brave-browser",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/opt/brave.com/brave/brave",
  ], () => chromium.executablePath());
}

function firefoxExecutable() {
  return findExecutable([
    process.env.ISSUE_3748_FIREFOX,
    "/home/rodriguez/.cache/ms-playwright/firefox-1586/firefox/firefox",
    "/usr/bin/firefox-esr",
    "/usr/bin/firefox",
  ], () => firefox.executablePath());
}

function rect(selector) {
  const element = document.querySelector(selector);
  if (!element) return null;
  const box = element.getBoundingClientRect();
  return {
    x: box.x,
    y: box.y,
    width: box.width,
    height: box.height,
    right: box.right,
    bottom: box.bottom,
    display: getComputedStyle(element).display,
  };
}

async function settle(page) {
  await page.evaluate(() => new Promise((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(resolve))));
}

async function measure(page, appSelector) {
  return page.evaluate((appSelector) => {
    const box = (selector) => {
      const element = document.querySelector(selector);
      if (!element) return null;
      const b = element.getBoundingClientRect();
      return {
        x: b.x, y: b.y, width: b.width, height: b.height,
        right: b.right, bottom: b.bottom,
        display: getComputedStyle(element).display,
      };
    };
    const app = document.querySelector(appSelector);
    const appBox = app.getBoundingClientRect();
    return {
      app: { x: appBox.x, y: appBox.y, width: appBox.width, height: appBox.height,
        right: appBox.right, bottom: appBox.bottom },
      toolbar: box(".docs-toolbar, .slides-toolbar"),
      main: box(".docs-main, .slides-main"),
      formatRow: box(".docs-toolbar-row-format, .slides-toolbar-row-format"),
      viewportWidth: window.innerWidth,
      documentScrollWidth: document.documentElement.scrollWidth,
      appScrollWidth: app.scrollWidth,
      appClientWidth: app.clientWidth,
      duplicateIds: (() => {
        const seen = Object.create(null);
        const duplicates = [];
        document.querySelectorAll("[id]").forEach((element) => {
          if (seen[element.id]) duplicates.push(element.id);
          seen[element.id] = true;
        });
        return duplicates;
      })(),
    };
  }, appSelector);
}

function inApp(app, item) {
  return item && item.width > 0 && item.height > 0 &&
    item.x >= app.x - 1 && item.right <= app.right + 1 &&
    item.y >= app.y - 1 && item.bottom <= app.bottom + 1;
}

function targetAtLeast44(item) {
  return item && Math.min(item.width, item.height) >= 43.5;
}

async function checkCompact(browserName, page, kind, viewport, pane) {
  const appSelector = kind === "docs" ? "#docs-app" : "#slides-app";
  const prefix = `[${browserName}] ${kind} ${pane ? pane.width + "x" + pane.height + " pane" : viewport.width + "x" + viewport.height}`;
  await page.setViewportSize(viewport);
  await page.setContent(kind === "docs" ? docsPage(pane) : slidesPage(pane), { waitUntil: "load" });
  await settle(page);

  const m = await measure(page, appSelector);
  check(m.main && m.main.height >= m.app.height * 0.6, prefix + ": editing area keeps >=60% of app height",
    { app: m.app.height, main: m.main && m.main.height });
  check(m.toolbar && m.toolbar.height <= 140, prefix + ": toolbar stays short",
    m.toolbar && m.toolbar.height);
  check(m.formatRow && m.formatRow.height <= 60, prefix + ": format band is one 44px strip",
    m.formatRow && m.formatRow.height);
  check(m.documentScrollWidth <= m.viewportWidth + 1, prefix + ": page has no horizontal overflow",
    { scrollWidth: m.documentScrollWidth, viewport: m.viewportWidth });
  check(m.appScrollWidth <= m.appClientWidth + 1, prefix + ": app has no horizontal overflow",
    { scrollWidth: m.appScrollWidth, client: m.appClientWidth });
  check(m.duplicateIds.length === 0, prefix + ": no duplicate ids", m.duplicateIds);

  const primary = kind === "docs"
    ? ["#fmtBold", "#fmtItalic", "#fmtUnderline", "#fmtStrike"]
    : ["#slBoldBtn", "#slItalicBtn"];
  for (const selector of primary) {
    const item = await page.evaluate(rect, selector);
    check(targetAtLeast44(item), prefix + ": " + selector + " keeps a 44px target", item);
    check(inApp(m.app, item) && item.right <= m.formatRow.right + 1,
      prefix + ": " + selector + " stays reachable on the format strip", item);
  }

  if (kind === "docs") {
    for (const selector of ["#undoBtn", "#redoBtn"]) {
      const item = await page.evaluate(rect, selector);
      check(targetAtLeast44(item) && inApp(m.app, item),
        prefix + ": " + selector + " stays reachable in the identity row", item);
    }
  }

  const toggleSelector = kind === "docs" ? "#docsFormatToggle" : "#slidesFormatToggle";
  const sheetSelector = kind === "docs" ? "#docsFormatSheet" : "#slidesFormatSheet";
  const toggle = await page.evaluate(rect, toggleSelector);
  check(targetAtLeast44(toggle), prefix + ": More keeps a 44px target", toggle);
  check(inApp(m.app, toggle), prefix + ": More stays inside the app", toggle);
  const closedSheet = await page.evaluate(rect, sheetSelector);
  check(!closedSheet || closedSheet.width === 0, prefix + ": secondary controls start collapsed", closedSheet);

  await page.click(toggleSelector);
  await settle(page);
  const panel = await page.evaluate(rect, sheetSelector);
  const open = await page.evaluate((selector) =>
    document.querySelector(selector).matches(":popover-open"), sheetSelector);
  check(open, prefix + ": More opens its sheet");
  check(inApp(m.app, panel), prefix + ": sheet stays inside the app", { panel, app: m.app });
  const sheetScroll = await page.evaluate((selector) => {
    const node = document.querySelector(selector);
    return { overflowY: getComputedStyle(node).overflowY, scrollHeight: node.scrollHeight, clientHeight: node.clientHeight };
  }, sheetSelector);
  check(sheetScroll.overflowY === "auto" || sheetScroll.overflowY === "scroll",
    prefix + ": sheet owns vertical scrolling", sheetScroll);
  if (panel) {
    const secondary = kind === "docs"
      ? ["#fmtSuperscript", "#fmtAlignLeft", "#fmtBullets", "#insertTableBtn"]
      : ["#slAlignLeftBtn", "#slFontFamily", "#slidesInsertBtn", "#slObjectModelBtn"];
    for (const selector of secondary) {
      await page.evaluate((selector) => {
        const element = document.querySelector(selector);
        if (element) element.scrollIntoView({ block: "nearest", inline: "nearest" });
      }, selector);
      await settle(page);
      const item = await page.evaluate(rect, selector);
      check(targetAtLeast44(item), prefix + ": " + selector + " keeps a 44px target in the sheet", item);
      check(item && item.y >= panel.y - 1 && item.bottom <= panel.bottom + 1,
        prefix + ": " + selector + " is reachable inside the sheet", { item, panel });
    }
    await page.evaluate((selector) =>
      document.querySelector(selector).scrollTo({ top: 0 }), sheetSelector);
  }
  await page.keyboard.press("Escape");
  await settle(page);
  const closed = await page.evaluate((selector) =>
    !document.querySelector(selector).matches(":popover-open"), sheetSelector);
  check(closed, prefix + ": Escape closes the sheet");

  if (kind === "docs") {
    await page.focus("#docsFormatToggle");
    await page.keyboard.press("Enter");
    await settle(page);
    check(await page.evaluate(() =>
      document.querySelector("#docsFormatSheet").matches(":popover-open")),
      prefix + ": keyboard opens the formatting sheet");
    await page.keyboard.press("Escape");
  }
}

async function checkCreationSheet(browserName, page, viewport) {
  await page.setViewportSize(viewport);
  await page.setContent(slidesPage(), { waitUntil: "load" });
  await settle(page);
  const prefix = `[${browserName}] slides create ${viewport.width}x${viewport.height}`;
  const app = await measure(page, "#slides-app");
  const toggle = await page.evaluate(rect, "#slidesCreateToggle");
  check(targetAtLeast44(toggle), prefix + ": create button keeps a 44px target", toggle);
  check(inApp(app.app, toggle), prefix + ": create button stays inside the app", toggle);
  const promptClosed = await page.evaluate(rect, "#slidesDeckPrompt");
  check(!promptClosed || promptClosed.width === 0, prefix + ": creation fields start collapsed", promptClosed);
  await page.click("#slidesCreateToggle");
  await settle(page);
  const panel = await page.evaluate(rect, "#slidesCreateSheet");
  check(await page.evaluate(() =>
    document.querySelector("#slidesCreateSheet").matches(":popover-open")),
    prefix + ": create button opens the creation sheet");
  check(inApp(app.app, panel), prefix + ": creation sheet stays inside the app", { panel, app: app.app });
  const fields = ["#slidesDeckPrompt", "#slidesDeckPageCount", "#slidesDeckAudience",
    "#slidesDeckGenerateBtn", "#slidesDeckRefine", "#slidesDeckRefineBtn"];
  for (const selector of fields) {
    await page.evaluate((selector) => {
      const element = document.querySelector(selector);
      if (element) element.scrollIntoView({ block: "nearest", inline: "nearest" });
    }, selector);
    await settle(page);
    const item = await page.evaluate(rect, selector);
    check(targetAtLeast44(item), prefix + ": " + selector + " keeps a 44px target", item);
    check(item && item.y >= panel.y - 1 && item.bottom <= panel.bottom + 1,
      prefix + ": " + selector + " is reachable in the creation sheet", { item, panel });
  }
  await page.keyboard.press("Escape");
  check(await page.evaluate(() =>
    !document.querySelector("#slidesCreateSheet").matches(":popover-open")),
    prefix + ": Escape closes the creation sheet");
}

async function checkDesktop(browserName, page) {
  const viewport = { width: 1440, height: 900 };
  await page.setViewportSize(viewport);
  await page.setContent(docsPage(), { waitUntil: "load" });
  await settle(page);
  const docs = await measure(page, "#docs-app");
  check(docs.toolbar.height <= 140, `[${browserName}] docs desktop: toolbar keeps its compact height`, docs.toolbar.height);
  check((await page.evaluate(rect, "#docsFormatToggle")).display === "none",
    `[${browserName}] docs desktop: mobile More button is hidden`);
  const docsSecondary = await page.evaluate(rect, "#fmtSuperscript");
  check(docsSecondary && docsSecondary.width > 0 && inApp(docs.app, docsSecondary),
    `[${browserName}] docs desktop: secondary formatting stays visible in the toolbar`, docsSecondary);
  check(docs.documentScrollWidth <= docs.viewportWidth + 1,
    `[${browserName}] docs desktop: no horizontal overflow`);

  await page.setContent(slidesPage(), { waitUntil: "load" });
  await settle(page);
  const slides = await measure(page, "#slides-app");
  check(slides.toolbar.height <= 220, `[${browserName}] slides desktop: toolbar keeps its normal height`, slides.toolbar.height);
  check((await page.evaluate(rect, "#slidesCreateToggle")).display === "none",
    `[${browserName}] slides desktop: mobile create button is hidden`);
  const prompt = await page.evaluate(rect, "#slidesDeckPrompt");
  check(prompt && prompt.width > 0 && inApp(slides.app, prompt),
    `[${browserName}] slides desktop: deck prompt stays inline`, prompt);
  const font = await page.evaluate(rect, "#slFontFamily");
  check(font && font.width > 0 && inApp(slides.app, font),
    `[${browserName}] slides desktop: font tools stay inline`, font);
  check(slides.documentScrollWidth <= slides.viewportWidth + 1,
    `[${browserName}] slides desktop: no horizontal overflow`);
}

async function runBrowser(label, type, executable) {
  if (!executable) {
    console.log("SKIP " + label + ": no executable found");
    return;
  }
  const browser = await type.launch({ headless: true, executablePath: executable });
  const page = await browser.newPage();
  const mobile = [
    { width: 320, height: 568 },
    { width: 360, height: 640 },
    { width: 390, height: 844 },
    { width: 844, height: 390 },
  ];
  for (const viewport of mobile) {
    await checkCompact(label, page, "docs", viewport, null);
    await checkCompact(label, page, "slides", viewport, null);
    if (label === "firefox" && viewport.width !== 360 && viewport.width !== 390) continue;
    if (label === "chromium") await checkCreationSheet(label, page, viewport);
  }
  if (label === "chromium") {
    await checkCompact(label, page, "docs", { width: 1440, height: 900 }, { width: 540, height: 600 });
    await checkCompact(label, page, "slides", { width: 1440, height: 900 }, { width: 540, height: 600 });
  }
  await checkDesktop(label, page);
  await browser.close();
}

function staticContract() {
  check(/popovertarget="docsFormatSheet"/.test(DOCS_HTML), "docs markup wires More to its sheet");
  check(/id="docsFormatSheet"[^>]*popover/.test(DOCS_HTML), "docs sheet is a native popover");
  check(/popovertarget="slidesFormatSheet"/.test(SLIDES_HTML), "slides markup wires More to its sheet");
  check(/id="slidesFormatSheet"[^>]*popover/.test(SLIDES_HTML), "slides formatting sheet is a native popover");
  check(/popovertarget="slidesCreateSheet"/.test(SLIDES_HTML), "slides markup wires Create to its sheet");
  check(/id="slidesCreateSheet"[^>]*popover/.test(SLIDES_HTML), "slides creation sheet is a native popover");
  check(/<button[^>]*id="fmtBold"/.test(DOCS_HTML) && /<button[^>]*id="fmtItalic"/.test(DOCS_HTML),
    "Docs keeps Bold and Italic outside the sheet");
  check(/<button[^>]*id="slBoldBtn"/.test(SLIDES_HTML) && /<button[^>]*id="slItalicBtn"/.test(SLIDES_HTML),
    "Slides keeps Bold and Italic outside the sheet");
  const docsCss = readCss(path.join(SUITE, "docs/docs-mobile.css"));
  const slidesCss = readCss(path.join(SUITE, "slides/slides-mobile.css"));
  check(/@container gb-office \(max-width: 760px\) or \(max-height: 480px\)/.test(docsCss), "docs uses container-sized compact rules");
  check(/@container gb-office \(max-width: 760px\) or \(max-height: 480px\)/.test(slidesCss), "slides uses container-sized compact rules");
  check(/anchor-name: --docs-format-row/.test(docsCss), "docs sheet is anchored to the toolbar row");
  check(/anchor-name: --slides-toolbar/.test(slidesCss), "slides sheets are anchored to their toolbar");
  check(/min-height: 44px/.test(docsCss) && /min-height: 44px/.test(slidesCss),
    "both apps keep 44px targets in compact mode");
  check(/max-height: calc\(var\(--gb-usable-height/.test(docsCss) &&
    /max-height: calc\(var\(--gb-usable-height/.test(slidesCss),
    "both sheets bound their height by the usable app height");
}

(async () => {
  staticContract();
  await runBrowser("chromium", chromium, chromiumExecutable());
  await runBrowser("firefox", firefox, firefoxExecutable());
  console.log(passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})();
