#!/usr/bin/env node
"use strict";

/*
 * #4800 — Honest canvas/hidden-target fallbacks for office pages.
 * Google Docs hidden event-target fields and canvas-backed Sheets/Slides must
 * stay copy-only/unreadable and never expose an Apply target.
 * Run: node botui/ui/suite/tests/issue_4800_botplugin_office_fallbacks_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));

function loadContext(urlString, extra) {
  const origin = new URL(urlString).origin;
  const context = vm.createContext(Object.assign({
    URL,
    URLSearchParams,
    console,
    location: {
      href: urlString,
      origin,
      pathname: new URL(urlString).pathname,
      searchParams: new URLSearchParams("")
    },
    navigator: { language: "en" },
    window: {
      getSelection: () => ({ rangeCount: 0, isCollapsed: true }),
      addEventListener() {},
      removeEventListener() {}
    },
    document: {
      activeElement: null,
      getElementById: () => null,
      querySelectorAll: () => [],
      addEventListener() {},
      removeEventListener() {}
    },
    globalThis: null
  }, extra || {}));
  context.globalThis = context;
  for (const file of [
    "botplugin/office/00_i18n.js",
    "botplugin/office/00_office_i18n.js",
    "botplugin/office/00_core.js",
    "botplugin/office/00_selection.js",
    "botplugin/office/02_context.js"
  ]) {
    vm.runInContext(read(file), context);
  }
  return context;
}

// Visible DOM fields still capture normally (empty inline styles are not hidden).
const visibleField = {
  tagName: "TEXTAREA",
  className: "",
  id: "",
  hidden: false,
  disabled: false,
  readOnly: false,
  value: "hello world",
  selectionStart: 0,
  selectionEnd: 5,
  style: { display: "", visibility: "", opacity: "" },
  getBoundingClientRect: () => ({ width: 120, height: 24 }),
  focus() {},
  dispatchEvent() {}
};
const docsVisible = loadContext("https://docs.google.com/document/d/doc-visible/edit", {
  document: {
    activeElement: visibleField,
    getElementById: () => null,
    querySelectorAll: () => []
  }
});
const visibleCapture = docsVisible.GBOfficePage.capture();
assert.strictEqual(visibleCapture.context.text, "hello");
assert.strictEqual(visibleCapture.context.editable, true);
assert.strictEqual(visibleCapture.target.kind, "field");

// Google Docs hidden IME/event-target textarea is never an editable target.
const hiddenField = {
  tagName: "TEXTAREA",
  className: "docs-texteventtarget",
  id: "docs-texteventtarget",
  hidden: false,
  disabled: false,
  readOnly: false,
  value: "helo wrld",
  selectionStart: 0,
  selectionEnd: 4,
  focus() {},
  dispatchEvent() {},
  setRangeText() { throw new Error("hidden target must not mutate"); }
};
const docsHidden = loadContext("https://docs.google.com/document/d/doc-hidden/edit", {
  document: {
    activeElement: hiddenField,
    getElementById: () => null,
    querySelectorAll: () => []
  }
});
const hiddenCapture = docsHidden.GBOfficePage.capture();
assert.strictEqual(hiddenCapture.context.selectionUnavailable, true);
assert.strictEqual(hiddenCapture.context.editable, false);
assert.strictEqual(hiddenCapture.target, null, "hidden Docs field is not an Apply target");
assert.deepStrictEqual(
  plain(docsHidden.GBOffice.buildRequest("docs", "grammar", hiddenCapture.context)),
  { ok: false, error: "selection_unavailable" });
assert.deepStrictEqual(
  plain(docsHidden.GBOfficePage.applyDetailed({
    kind: "field", element: hiddenField, start: 0, end: 4
  }, "hello")),
  { ok: false, reason: "invalid_target" });

// Google Sheets/Slides canvas pages without DOM selection are selection-unreadable.
(async () => {
  for (const [url, app, actionId] of [
    ["https://docs.google.com/spreadsheets/d/s1/edit#gid=0", "sheets", "formulaExplain"],
    ["https://sheets.google.com/spreadsheets/d/s1/edit", "sheets", "grammar"],
    ["https://docs.google.com/presentation/d/p1/edit", "slides", "speakerNotes"],
    ["https://slides.google.com/presentation/d/p1/edit", "slides", "translate"]
  ]) {
    const ctx = loadContext(url);
    const captured = await ctx.GBOfficePage.captureAsync({ timeoutMs: 10 });
    assert.strictEqual(captured.context.selectionUnavailable, true, `${app} unreadable`);
    assert.strictEqual(captured.target, null, `${app} has no apply target`);
    assert.deepStrictEqual(
      plain(ctx.GBOffice.buildRequest(app, actionId, captured.context)),
      { ok: false, error: "selection_unavailable" });
    const key = ctx.GBOffice.statusKeyForError("selection_unavailable");
    assert.strictEqual(key, "office-status-selection-unreadable");
    assert.ok(ctx.GBOfficeI18n.t("en", key).trim().length > 0);
    assert.notStrictEqual(ctx.GBOfficeI18n.t("en", key), ctx.GBOfficeI18n.t("pt-BR", key));
  }

  // Boot/UI source contracts: Apply is only offered for editable DOM targets,
  // and failed undo-safe insertion switches to copy-only feedback.
  const boot = read("botplugin/office/03_boot.js");
  assert.match(boot, /currentTarget && def && def\.replace/);
  assert.match(boot, /currentContext\.editable/);
  assert.match(boot, /office-status-apply-non-undoable/);
  const ui = read("botplugin/office/01_ui.js");
  assert.match(ui, /applyButton\.hidden = !state\.canApply/);
  const context = read("botplugin/office/02_context.js");
  assert.ok(!/collectSheetSelection\s*\(\s*window/.test(context));
  assert.ok(!/collectSlidesContext\s*\(\s*document\s*,\s*window/.test(context));
  assert.match(read("botplugin/office/00_suite_provider.js"), /GB_OFFICE_CONTEXT_REQUEST/);
  assert.match(read("botplugin/README.md"), /docs-texteventtarget/);
  console.log("issue 4800 BotPlugin office fallbacks: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
