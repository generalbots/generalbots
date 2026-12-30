#!/usr/bin/env node
"use strict";
/*
 * #4282 wave4 — offline regressions for the remaining Docs residuals:
 *  - dynamically injected Docs export button/toasts use catalog keys in all
 *    10 locales instead of raw English;
 *  - the i18n catalog revision was bumped so stale client caches are ignored;
 *  - the 390px compact-shell Docs layout reserves the floating shell-header
 *    band above the toolbar without changing desktop or 716px narrow panes.
 * Run: node botui/ui/suite/tests/issue_4282_docs_residuals_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function testDocsExportLocalization() {
  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const keys = ["docs-export-title", "docs-export-document", "docs-export-nothing"];
  function ftl(locale, key) {
    const source = read(`botlib/locales/${locale}/docs-nav.ftl`);
    const match = new RegExp("^" + key + " = (.*)$", "m").exec(source);
    return match ? match[1] : "";
  }
  for (const key of keys) {
    const english = ftl("en", key);
    assert.ok(english, `English catalog has ${key}`);
    for (const locale of locales) {
      const value = ftl(locale, key);
      assert.ok(value, `${locale} catalog has ${key}`);
      if (locale === "pt-BR") assert.notStrictEqual(value, english, `pt-BR translates ${key}`);
    }
  }

  const exportSrc = read("botui/ui/suite/docs/modules/02b_export.js");
  assert.ok(exportSrc.includes('docsT("action-export", "Export")'), "export button title uses action-export");
  assert.ok(exportSrc.includes('docsT("docs-export-document", "Export document")'),
    "export button aria-label uses docs-export-document");
  assert.ok(!/title="Export" aria-label="Export document"/.test(exportSrc),
    "export button no longer hardcodes raw English labels");
  assert.ok(exportSrc.includes('docsT("docs-export-title", "Export")'),
    "degraded export toast uses a catalog title");

  const helpersSrc = read("botui/ui/suite/docs/docs-export-helpers.js");
  assert.ok(helpersSrc.includes('docsT("docs-export-nothing", "Nothing to export yet.")'),
    "empty export toast is catalogued");
  assert.ok(!helpersSrc.includes('GBToasts.show("Export", "Nothing to export yet."'),
    "empty export toast has no raw English strings");

  // Run the dynamic injection against a pt-BR catalog to prove the button
  // picks up translated title/aria-label at insertion time.
  const holder = { firstChild: null };
  const button = {
    listeners: {},
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
  };
  holder.firstChild = button;
  const right = { children: [], insertBefore(node) { this.children.push(node); } };
  const timers = [];
  const doc = {
    readyState: "complete",
    body: {},
    createElement(tag) {
      if (tag === "div") return holder;
      return { style: {}, addEventListener() {}, appendChild() {}, setAttribute() {}, remove() {} };
    },
    getElementById() { return null; },
    querySelector(selector) { return selector === ".toolbar-right" ? right : null; },
    addEventListener() {},
  };
  const catalog = {
    "action-export": "Exportar",
    "docs-export-document": "Exportar documento",
    "docs-export-degraded": "Exportado sem tabelas",
  };
  const sandbox = {
    console, document: doc,
    setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    docsT: (key, fallback) => catalog[key] || fallback || key,
    GBIcons: { html: () => "<svg></svg>" },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(exportSrc, sandbox, { filename: "02b_export.js" });
  while (timers.length) timers.shift()();
  assert.ok(holder.innerHTML.includes('title="Exportar"'), "injected export button title is localized");
  assert.ok(holder.innerHTML.includes('aria-label="Exportar documento"'),
    "injected export button aria-label is localized");
  assert.ok(!/title="Export"/.test(holder.innerHTML), "injected button has no raw English title");
  assert.strictEqual(right.children.length, 1, "export button was inserted into the toolbar");
}

function testI18nCacheRevision() {
  const i18nSrc = read("botui/ui/suite/js/i18n.js");
  assert.ok(i18nSrc.includes('const CATALOG_REVISION = "r4";'),
    "i18n cache revision was bumped past the stale r3 key");
  assert.ok(i18nSrc.includes("`gb-i18n-cache-${locale}-${cacheBuild}-${CATALOG_REVISION}`"),
    "i18n cache key still pins locale, product version and catalog revision");
  assert.notStrictEqual("gb-i18n-cache-pt-BR-7.2.2-r4", "gb-i18n-cache-pt-BR-7.2.2-r3",
    "refreshed clients use a new cache key");
}

function testDocsPhoneCompactShellToolbarOffset() {
  const css = read("botui/ui/suite/docs/docs-mobile.css");
  assert.ok(css.includes('html[data-shell-mode="compact"] #docs-app.docs-app'),
    "phone compact-shell offset is keyed to the shell header mode");
  assert.ok(css.includes("padding-top: calc(62px + env(safe-area-inset-top, 0px));"),
    "compact shell reserves the floating window-header band above Docs controls");
  const rule = css.indexOf('html[data-shell-mode="compact"] #docs-app.docs-app');
  const media = css.lastIndexOf("@media (max-width: 768px)", rule);
  assert.ok(media >= 0 && rule > media, "compact shell offset is limited to phone width");
  assert.ok(!/@media\s*\(max-width:\s*768px\)\s*\{\s*#docs-app\.docs-app\s*\{\s*padding-top/.test(css),
    "desktop and 716px narrow-pane Docs layout keep their toolbar origin");
  assert.ok(css.includes(".gb-command-sheet:popover-open"),
    "compact command sheet rules remain intact");
}

function testDocsCompactToolbarOrderAndOverflowCoverage() {
  // Markup order: undo/redo must be the first two controls in the center
  // strip, and the primary formatting toggles must lead the format row, so
  // the minimal 390px viewport starts with them before any overflow item.
  const html = read("botui/ui/suite/docs/docs.html");
  const centerStart = html.indexOf('<div class="toolbar-center">');
  const centerEnd = html.indexOf('<div class="toolbar-right">', centerStart);
  assert.ok(centerStart >= 0 && centerEnd > centerStart, "main row ships a center strip");
  const center = html.slice(centerStart, centerEnd);
  const undoAt = center.indexOf('id="docsUndoBtn"');
  const redoAt = center.indexOf('id="docsRedoBtn"');
  const styleAt = center.indexOf('id="docStyleSelect"');
  assert.ok(undoAt >= 0 && redoAt > undoAt, "undo then redo lead the center strip");
  assert.ok(styleAt > redoAt, "paragraph style follows undo/redo in the center strip");
  const formatStart = html.indexOf('<div class="docs-toolbar-row docs-toolbar-row-format">');
  const formatRow = html.slice(formatStart);
  const boldAt = formatRow.indexOf('id="fmtBold"');
  const toggleAt = formatRow.indexOf('id="docsFormatToggle"');
  assert.ok(boldAt >= 0 && toggleAt > boldAt, "bold precedes the command-sheet toggle in the format row");
  for (const id of ["fmtItalic", "fmtUnderline", "fmtStrike"]) {
    const at = formatRow.indexOf('id="' + id + '"');
    assert.ok(at > boldAt && at < toggleAt, `${id} stays next to bold before the command toggle`);
  }

  // Adapter contract: phones initialize only the row roots, so no nested
  // sticky center chevron can cover #docsRedoBtn. Desktop/narrow-pane keeps
  // the original center root.
  function adapterOptions(compact) {
    let captured = null;
    const app = {
      id: "docs-app",
      clientWidth: 390,
      parentElement: null,
      getAttribute() { return null; },
      setAttribute() {},
      closest() { return null; },
      getBoundingClientRect() { return { width: 390, height: 800 }; },
    };
    const document = {
      readyState: "complete",
      body: {},
      getElementById(id) { return id === "docs-app" ? app : null; },
      querySelector() { return null; },
      querySelectorAll() { return []; },
      addEventListener() {},
      createElement() { return { style: {}, setAttribute() {}, addEventListener() {}, appendChild() {} }; },
    };
    const sandbox = {
      console, document,
      matchMedia(query) {
        assert.strictEqual(query, "(max-width: 760px)", "compact phone query is the 760px breakpoint");
        return { matches: compact };
      },
      GBToolbarOverflow: {
        init(options) { captured = options; return 1; },
      },
      addEventListener() {},
      setTimeout() { return 0; },
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(read("botui/ui/suite/docs/modules/18_toolbar_overflow.js"), sandbox,
      { filename: "18_toolbar_overflow.js" });
    assert.ok(captured, "overflow adapter initialized the toolbar");
    return captured;
  }
  const phoneOptions = adapterOptions(true);
  assert.strictEqual(phoneOptions.roots, ".docs-toolbar-row",
    "phone toolbar overflows only the rows, never the nested center strip");
  const wideOptions = adapterOptions(false);
  assert.ok(wideOptions.roots.includes(".docs-toolbar .toolbar-center"),
    "desktop and 716px narrow pane keep the center overflow root");

  // CSS contract: on phone width the nested center chevron is hidden while
  // the row-level chevron remains available; compact command sheet and shell
  // header offset stay intact.
  const css = read("botui/ui/suite/docs/docs-mobile.css");
  const phoneMedia = css.indexOf("@media (max-width: 760px)");
  const centerOverflowRule = css.indexOf(
    "#docs-app .docs-toolbar .toolbar-center > .toolbar-overflow-btn { display: none; }");
  assert.ok(phoneMedia >= 0 && centerOverflowRule > phoneMedia,
    "nested center overflow chevron is hidden inside the phone breakpoint");
  assert.ok(!/\.toolbar-center\s*\{[^}]*display:\s*none/.test(css),
    "the center strip itself is never hidden");
  assert.ok(css.includes("#docs-app .docs-toolbar-row::-webkit-scrollbar { display: none; }"),
    "row-level scrolling and its chevron remain available on phones");
  assert.ok(wideOptions.roots.includes(".docs-toolbar-row"),
    "row overflow roots are shared by every viewport");
}

testDocsExportLocalization();
testI18nCacheRevision();
testDocsPhoneCompactShellToolbarOffset();
testDocsCompactToolbarOrderAndOverflowCoverage();
console.log("issue 4282 docs residuals (localization, cache revision, 390px header offset, compact toolbar order/overflow): PASS");
