#!/usr/bin/env node
"use strict";

/*
 * #4798 — BotPlugin Docs/Sheets/Slides office parity slice.
 * Covers the prioritized selection assistant, spreadsheet/slide helpers,
 * settings toggles, context-menu translation, privacy/redaction and the safe
 * page handshake. Pure offline VM + source contracts.
 * Run: node botui/ui/suite/tests/issue_4798_botplugin_office_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));
const plain = (value) => JSON.parse(JSON.stringify(value));

function walkElements(node, visit) {
  if (!node) return;
  visit(node);
  for (const child of node.children || []) walkElements(child, visit);
}

function makeFakeElement(tag) {
  const element = {
    tagName: String(tag).toUpperCase(),
    children: [],
    parentNode: null,
    attributes: {},
    dataset: {},
    style: {},
    className: "",
    id: "",
    hidden: false,
    disabled: false,
    value: "",
    _text: "",
    _listeners: {},
    setAttribute(name, value) {
      this.attributes[name] = String(value);
      if (name === "id") this.id = String(value);
      if (name === "class") this.className = String(value);
      if (name === "hidden") this.hidden = true;
    },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(this.attributes, name)
        ? this.attributes[name] : null;
    },
    removeAttribute(name) { delete this.attributes[name]; },
    appendChild(child) {
      if (child.parentNode) child.parentNode.removeChild(child);
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    removeChild(child) {
      const index = this.children.indexOf(child);
      if (index >= 0) this.children.splice(index, 1);
      child.parentNode = null;
      return child;
    },
    addEventListener(type, fn) {
      (this._listeners[type] = this._listeners[type] || []).push(fn);
    },
    removeEventListener(type, fn) {
      const list = this._listeners[type] || [];
      const index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    },
    dispatchEvent() {},
    focus() {},
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; },
    querySelectorAll(selector) {
      const found = [];
      for (const child of this.children) {
        walkElements(child, (node) => {
          if (selector === "button" && node.tagName === "BUTTON") found.push(node);
          else if (selector.startsWith(".") &&
            String(node.className).split(/\s+/).includes(selector.slice(1))) found.push(node);
        });
      }
      return found;
    },
    getBoundingClientRect() { return { left: 0, top: 0, right: 0, bottom: 0 }; },
    closest() { return null; }
  };
  Object.defineProperty(element, "textContent", {
    get() { return element._text; },
    set(value) {
      element._text = String(value);
      if (element._text === "") {
        for (const child of element.children) child.parentNode = null;
        element.children.length = 0;
      }
    }
  });
  return element;
}

function makeFakeDocument() {
  const doc = {
    readyState: "complete",
    activeElement: null,
    _listeners: {},
    documentElement: makeFakeElement("html"),
    head: makeFakeElement("head"),
    body: makeFakeElement("body"),
    createElement(tag) { return makeFakeElement(tag); },
    createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
    addEventListener(type, fn) {
      (this._listeners[type] = this._listeners[type] || []).push(fn);
    },
    removeEventListener() {},
    getElementById(id) {
      let found = null;
      walkElements(this.documentElement, (node) => {
        if (!found && node.id === id) found = node;
      });
      return found;
    }
  };
  doc.documentElement.appendChild(doc.head);
  doc.documentElement.appendChild(doc.body);
  return doc;
}

function runOfficeBoot(urlString, settingsOverride, options) {
  const opts = options || {};
  const doc = makeFakeDocument();
  const windowStub = {
    innerWidth: 1024,
    innerHeight: 768,
    addEventListener() {},
    removeEventListener() {},
    postMessage() {},
    getSelection() { return { rangeCount: 0, isCollapsed: true }; },
    matchMedia(query) {
      return {
        media: query,
        matches: Boolean(opts.dark),
        addEventListener() {},
        removeEventListener() {}
      };
    }
  };
  const origin = new URL(urlString).origin;
  const locationStub = {
    href: urlString,
    origin,
    pathname: new URL(urlString).pathname,
    searchParams: new URLSearchParams("")
  };
  windowStub.location = locationStub;
  const stored = Object.assign({
    officeAssistantEnabled: true,
    officeDocsEnabled: true,
    officeSheetsEnabled: true,
    officeSlidesEnabled: true,
    officeTargetLanguage: "English"
  }, settingsOverride || {});
  const chromeStub = {
    runtime: {
      lastError: null,
      getURL: (file) => "chrome-extension://test/" + file,
      onMessage: { addListener() {} }
    },
    storage: {
      sync: {
        get(defaults, callback) {
          const value = Object.assign({}, defaults, stored);
          if (callback) callback(value);
          return Promise.resolve(value);
        },
        set() {}
      },
      onChanged: { addListener() {} }
    }
  };
  const context = vm.createContext({
    URL,
    URLSearchParams,
    console,
    setTimeout,
    clearTimeout,
    location: locationStub,
    navigator: { language: "en" },
    window: windowStub,
    document: doc,
    chrome: chromeStub,
    globalThis: null
  });
  context.globalThis = context;
  for (const file of [
    "botplugin/office/00_i18n.js",
    "botplugin/office/00_office_i18n.js",
    "botplugin/office/00_core.js",
    "botplugin/office/01_ui.js",
    "botplugin/office/02_context.js",
    "botplugin/office/03_boot.js"
  ]) {
    vm.runInContext(read(file), context);
  }
  const actions = [];
  let badge = null;
  walkElements(doc.documentElement, (node) => {
    const action = node.getAttribute("data-office-action");
    if (action) actions.push({ id: action, disabled: Boolean(node.disabled) });
    if (String(node.className).split(/\s+/).includes("gb-office-badge")) badge = node;
  });
  return {
    doc,
    actions,
    badgeText: badge ? badge.textContent : "",
    root: doc.getElementById("gb-office-root")
  };
}

function loadOfficeContext(extra) {
  const context = vm.createContext(Object.assign({
    URL,
    URLSearchParams,
    console,
    globalThis: null
  }, extra || {}));
  context.globalThis = context;
  vm.runInContext(read("botplugin/office/00_i18n.js"), context);
  vm.runInContext(read("botplugin/office/00_office_i18n.js"), context);
  vm.runInContext(read("botplugin/office/00_core.js"), context);
  vm.runInContext(read("botplugin/office/00_selection.js"), context);
  return context;
}

const manifest = JSON.parse(read("botplugin/manifest.json"));
const officeContent = manifest.content_scripts.find((entry) =>
  Array.isArray(entry.js) && entry.js.includes("office/00_core.js"));
assert.ok(officeContent, "manifest injects the office content script");
const officeMatches = officeContent.matches.join(" ");
for (const pattern of [
  "docs.google.com/document/*",
  "docs.google.com/spreadsheets/*",
  "docs.google.com/presentation/*",
  "sheets.google.com/*",
  "slides.google.com/*",
  "localhost/suite/docs/*",
  "localhost/suite/sheet/*",
  "localhost/suite/slides/*",
  "127.0.0.1/suite/docs/*"
]) {
  assert.ok(officeMatches.includes(pattern), `office content target ${pattern}`);
}
assert.ok(officeContent.js.includes("office/00_selection.js"));
assert.ok(officeContent.js.includes("office/02_context.js"));
assert.ok(officeContent.js.includes("office/03_boot.js"));
assert.ok(officeContent.css.includes("office/office.css"));
const providerContent = manifest.content_scripts.find((entry) =>
  Array.isArray(entry.js) && entry.js.includes("office/00_suite_provider.js"));
assert.ok(providerContent, "manifest injects a MAIN-world suite context provider");
assert.strictEqual(providerContent.world, "MAIN");
assert.strictEqual(providerContent.run_at, "document_start");
for (const permission of ["scripting", "webNavigation"]) {
  assert.ok(manifest.permissions.includes(permission), `manifest permission ${permission}`);
}
assert.ok(providerContent.matches.some((m) => m.includes("/suite/sheet/*")));
assert.ok(providerContent.matches.some((m) => m.includes("/suite/slides/*")));
assert.ok(!providerContent.matches.some((m) => m.includes("docs.google.com")),
  "suite provider is not injected on Google pages");
assert.ok(exists("botplugin/office/00_suite_provider.js"));
for (const file of [
  ...officeContent.js,
  ...providerContent.js,
  ...officeContent.css,
  manifest.background.service_worker,
  "office/00_core.js",
  "office/background.js",
  "options.html",
  "popup.html"
]) {
  assert.ok(exists("botplugin/" + file), `manifest-referenced file exists: ${file}`);
}
for (const permission of [
  "https://docs.google.com/document/*",
  "https://docs.google.com/spreadsheets/*",
  "https://docs.google.com/presentation/*",
  "https://sheets.google.com/*",
  "https://slides.google.com/*"
]) {
  assert.ok(manifest.host_permissions.includes(permission), `host permission ${permission}`);
}
assert.ok(!manifest.host_permissions.includes("<all_urls>"), "no broad all_urls host permission");
assert.ok(!manifest.permissions.includes("clipboardRead"), "no clipboardRead permission");
assert.ok(manifest.web_accessible_resources[0].matches.includes("https://docs.google.com/*"),
  "icons are accessible on office pages");
const workflow = read(".github/workflows/botplugin.yml");
assert.ok(workflow.includes('"office/00_core.js"'));
assert.ok(workflow.includes('"office/background.js"'));

const office = loadOfficeContext();
const { GBOffice, GBOfficeI18n } = office;
assert.ok(GBOffice && GBOfficeI18n);

// Localized strings: every locale has the full English key set.
const keys = Object.keys(GBOfficeI18n.CATALOGS.en).sort();
for (const locale of GBOfficeI18n.LOCALES) {
  const catalog = GBOfficeI18n.CATALOGS[locale];
  assert.ok(catalog, `catalog exists for ${locale}`);
  assert.deepStrictEqual(Object.keys(catalog).sort(), keys, `catalog keys for ${locale}`);
  for (const key of keys) {
    assert.ok(String(catalog[key] || "").trim(), `${locale}:${key} is not blank`);
  }
}
assert.strictEqual(GBOfficeI18n.resolveLocale("pt_BR"), "pt-BR");
assert.strictEqual(GBOfficeI18n.resolveLocale("xx-YY"), "en");
assert.strictEqual(GBOfficeI18n.t("pt-BR", "office-action-summarize"), "Resumir");
const englishLocale = GBOfficeI18n.LOCALES.find((locale) => locale === "en");
assert.strictEqual(
  GBOfficeI18n.t(englishLocale, "office-status-busy"),
  GBOfficeI18n.CATALOGS.en["office-status-busy"]);
for (const key of [
  "office-title", "office-action-summarize", "office-action-formula-explain",
  "office-action-slide-outline", "office-privacy", "office-status-ai-unavailable",
  "office-status-apply-failed", "office-readonly-hint",
  "office-status-selection-unreadable", "office-status-auth-required",
  "office-status-apply-non-undoable", "office-options-title",
  "office-options-auth-note", "office-popup-label"
]) {
  assert.ok(keys.includes(key), `required i18n key ${key}`);
}
assert.strictEqual(GBOffice.statusKeyForError("selection_unavailable"),
  "office-status-selection-unreadable");
assert.strictEqual(GBOffice.statusKeyForError("auth_required"),
  "office-status-auth-required");
assert.strictEqual(GBOffice.statusKeyForError("http_403"),
  "office-status-auth-required");
assert.strictEqual(GBOffice.statusKeyForError("non_undoable"),
  "office-status-apply-non-undoable");
assert.strictEqual(GBOffice.statusKeyForError("ai_unavailable"),
  "office-status-ai-unavailable");

// App detection and endpoint resolution.
const appCases = [
  ["https://docs.google.com/document/d/abc/edit", "docs"],
  ["https://docs.google.com/spreadsheets/d/abc/edit#gid=0", "sheets"],
  ["https://docs.google.com/presentation/d/abc/edit", "slides"],
  ["https://sheets.google.com/spreadsheets/d/abc", "sheets"],
  ["https://slides.google.com/presentation/d/abc", "slides"],
  ["https://suite.generalbots.com/suite/docs/docs.html?id=x", "docs"],
  ["http://localhost:3000/suite/sheet/sheet.html", "sheets"],
  ["http://127.0.0.1:3000/suite/slides/slides.html", "slides"],
  ["https://web.whatsapp.com/", null],
  ["https://example.com/suite/docs/", null],
  ["https://docs.google.com/forms/d/x", null]
];
for (const [url, expected] of appCases) {
  assert.strictEqual(GBOffice.detectApp(url), expected, `detectApp(${url})`);
}
assert.strictEqual(
  GBOffice.resolveBaseUrl("http://localhost:3000/suite/docs/docs.html", "https://api.example.test/"),
  "http://localhost:3000");
assert.strictEqual(
  GBOffice.resolveBaseUrl("https://docs.google.com/document/d/a/edit", "https://api.example.test/"),
  "https://api.example.test");
assert.strictEqual(GBOffice.endpointFor("docs"), "/api/docs/ai");
assert.strictEqual(GBOffice.endpointFor("sheets"), "/api/sheet/ai");
assert.strictEqual(GBOffice.endpointFor("slides"), "/api/slides/ai");
assert.ok(GBOffice.actionsFor("docs").includes("translate"));
assert.ok(GBOffice.actionsFor("sheets").includes("formulaExplain"));
assert.ok(GBOffice.actionsFor("sheets").includes("cleanData"));
assert.ok(GBOffice.actionsFor("slides").includes("speakerNotes"));
assert.ok(GBOffice.actionsFor("slides").includes("slideTranslate"));

// Request builders per app.
const docsBuilt = GBOffice.buildRequest("docs", "improve", { text: "helo wrld" });
assert.ok(docsBuilt.ok);
assert.strictEqual(docsBuilt.payload.action, "improve");
assert.strictEqual(docsBuilt.payload.selected_text, "helo wrld");
assert.strictEqual(docsBuilt.payload.text, "helo wrld");
assert.match(docsBuilt.payload.prompt, /Improve/);
const docsTranslate = GBOffice.buildRequest("docs", "translate", { text: "olá" }, { targetLanguage: "English" });
assert.strictEqual(docsTranslate.payload.action, "translate");
assert.strictEqual(docsTranslate.payload.command, "translate");
assert.strictEqual(docsTranslate.payload.prompt, "English");
assert.deepStrictEqual(
  plain(GBOffice.buildRequest("docs", "summarize", { text: "" })),
  { ok: false, error: "empty" });
assert.deepStrictEqual(
  plain(GBOffice.buildRequest("docs", "formulaExplain", { text: "x" })),
  { ok: false, error: "unsupported_action" });
assert.deepStrictEqual(
  plain(GBOffice.buildRequest("docs", "summarize", { text: "x".repeat(8001) })),
  { ok: false, error: "too_long" });

const sheetSelection = {
  sheet_id: "sheet-1",
  range: "A1:B1",
  cells: [
    { address: "A1", row: 0, col: 0, value: "2" },
    { address: "B1", row: 0, col: 1, value: "3", formula: "=A1+1" }
  ]
};
const sheetBuilt = GBOffice.buildRequest("sheets", "formulaExplain", {
  text: "A1: 2\nB1: =A1+1",
  sheetId: "sheet-1",
  activeCell: { address: "A1", row: 0, col: 0, value: "2" },
  sheetSelection
});
assert.ok(sheetBuilt.ok);
assert.match(sheetBuilt.payload.command, /formula/i);
assert.strictEqual(sheetBuilt.payload.sheet_id, "sheet-1");
assert.deepStrictEqual(plain(sheetBuilt.payload.selection.cells), sheetSelection.cells);
assert.strictEqual(sheetBuilt.payload.active_cell.address, "A1");
const bigCells = Array.from({ length: 600 }, (_, i) => ({ address: "A" + (i + 1), value: String(i) }));
const cappedSheet = GBOffice.buildRequest("sheets", "cleanData", {
  sheetSelection: { range: "A1:A600", cells: bigCells }
});
assert.ok(cappedSheet.ok);
assert.strictEqual(cappedSheet.payload.selection.cells.length, GBOffice.MAX_SHEET_CELLS);
assert.strictEqual(cappedSheet.payload.selection.truncated, true);

const slideContext = {
  presentationId: "deck-1",
  slideIndex: 2,
  slideTitle: "Plan",
  slideContent: "title: Plan\nbody: Ship the fix"
};
const slideBuilt = GBOffice.buildRequest("slides", "speakerNotes", slideContext);
assert.ok(slideBuilt.ok);
assert.strictEqual(slideBuilt.payload.slide_index, 2);
assert.strictEqual(slideBuilt.payload.presentation_id, "deck-1");
assert.strictEqual(slideBuilt.payload.slide_title, "Plan");
assert.match(slideBuilt.payload.command, /speaker notes/i);
assert.strictEqual(slideBuilt.payload.slide_content, slideContext.slideContent);
const slideTranslated = GBOffice.buildRequest(
  "slides", "translate", Object.assign({}, slideContext, { text: "Ship it" }),
  { targetLanguage: "Portuguese" });
assert.match(slideTranslated.payload.command, /Portuguese/);
assert.match(slideTranslated.payload.command, /Selected text:\nShip it/);
assert.deepStrictEqual(plain(GBOffice.buildRequest("slides", "summarize", {})), { ok: false, error: "empty" });
assert.deepStrictEqual(
  plain(GBOffice.buildRequest("sheets", "formulaExplain", { selectionUnavailable: true })),
  { ok: false, error: "selection_unavailable" });
assert.deepStrictEqual(
  plain(GBOffice.buildRequest("slides", "speakerNotes", { selectionUnavailable: true })),
  { ok: false, error: "selection_unavailable" });

// Suite provider context validation: bounded size and notes/unknown fields dropped.
const oversizedProviderContext = GBOffice.sanitizeSuiteContext("sheets", {
  text: "A1: 1",
  sheetId: "sheet-1",
  activeCell: { address: "A1", row: 0, col: 0, value: "1" },
  sheetSelection: {
    range: "A1:A600",
    worksheet_index: 0,
    cells: Array.from({ length: 600 }, (_, i) => ({
      address: "A" + (i + 1), row: i, col: 0, value: String(i), extra: "drop"
    }))
  }
});
assert.strictEqual(oversizedProviderContext.sheetSelection.cells.length,
  GBOffice.MAX_SHEET_CELLS);
assert.strictEqual(oversizedProviderContext.sheetSelection.truncated, true);
assert.ok(!("extra" in oversizedProviderContext.sheetSelection.cells[0]));
const sanitizedSlideContext = GBOffice.sanitizeSuiteContext("slides", {
  presentationId: "deck-9",
  slideIndex: 1,
  slideTitle: "Plan",
  slideContent: "title: Plan\nbody: Ship",
  text: "title: Plan\nbody: Ship",
  speakerNotes: "Secret notes",
  notes: "Secret notes"
});
assert.ok(sanitizedSlideContext);
assert.ok(!JSON.stringify(sanitizedSlideContext).includes("Secret notes"));
assert.strictEqual(GBOffice.sanitizeSuiteContext("slides", { slideIndex: -1 }), null);
assert.strictEqual(GBOffice.sanitizeSuiteContext("sheets", null), null);

assert.deepStrictEqual(
  plain(GBOffice.parseResponse({ response: "  Result text  " })),
  { ok: true, text: "Result text" });
assert.deepStrictEqual(
  plain(GBOffice.parseResponse({ content: "Legacy result" })),
  { ok: true, text: "Legacy result" });
assert.deepStrictEqual(
  plain(GBOffice.parseResponse({ error: "ai_unavailable", reason: "not_configured" })),
  { ok: false, error: "ai_unavailable", reason: "not_configured" });
assert.deepStrictEqual(
  plain(GBOffice.parseResponse({ response: "  " })),
  { ok: false, error: "empty_response" });
const sanitized = GBOffice.sanitizeErrorMessage(
  "Bearer secret-token-4798 failed for alice@example.com sk-abcdef123456 password=hunter2");
assert.ok(!sanitized.includes("secret-token-4798"));
assert.ok(!sanitized.includes("alice@example.com"));
assert.ok(!sanitized.includes("sk-abcdef123456"));
assert.ok(!sanitized.includes("hunter2"));
assert.ok(sanitized.includes("[redacted]"));

const handshake = GBOffice.buildHandshake();
assert.strictEqual(handshake.type, "GB_BOTPLUGIN_READY");
assert.deepStrictEqual(plain(handshake.apps), ["docs", "sheets", "slides"]);
assert.ok(!JSON.stringify(handshake).toLowerCase().includes("token"));
assert.ok(!JSON.stringify(handshake).toLowerCase().includes("credential"));

// Suite-native selection readers.
const sheetWin = {
  SheetAdvanced: {
    worksheetIndex: 0,
    getSelection: () => ({ startRow: 0, startCol: 0, endRow: 1, endCol: 1 })
  },
  SheetVirtualGrid: {
    selectedRow: 0,
    selectedCol: 0,
    cells: new Map([
      ["0,0", { value: "2", formula: "=1+1" }],
      ["0,1", { value: "3" }],
      ["1,0", { value: "4" }]
    ])
  },
  __LOADED_SHEET: { id: "sheet-id-1", worksheets: [{ name: "Sheet1" }], data: {} }
};
const collectedSheet = GBOffice.collectSheetSelection(sheetWin, 500);
assert.strictEqual(collectedSheet.sheetId, "sheet-id-1");
assert.strictEqual(collectedSheet.range, "A1:B2");
assert.strictEqual(collectedSheet.activeCell.address, "A1");
assert.strictEqual(collectedSheet.sheetSelection.worksheet_name, "Sheet1");
assert.strictEqual(collectedSheet.sheetSelection.cells.length, 4);
assert.strictEqual(collectedSheet.sheetSelection.cells[0].formula, "=1+1");
assert.match(collectedSheet.text, /A1: =1\+1/);
assert.strictEqual(collectedSheet.sheetSelection.truncated, false);
assert.strictEqual(GBOffice.collectSheetSelection({}, 500), null);

const slideElements = [
  {
    textContent: "Deck Title",
    getAttribute: (name) => name === "data-type" ? "title" : name === "data-id" ? "t1" : null
  },
  {
    textContent: "Point one",
    getAttribute: (name) => name === "data-type" ? "body" : name === "data-id" ? "b1" : null
  },
  {
    textContent: "Secret speaker note",
    getAttribute: (name) => name === "data-type" ? "notes" : name === "data-id" ? "n1" : null,
    closest: () => null
  }
];
const slideCanvas = {
  getAttribute: (name) => name === "data-slide-id" ? "2" : null,
  querySelectorAll: (selector) => selector === ".sl-element" ? slideElements : []
};
const slideDoc = { getElementById: (id) => id === "slide-canvas" ? slideCanvas : null };
const collectedSlide = GBOffice.collectSlidesContext(slideDoc, { __SLIDES_PRESENTATION_ID: "deck-2" });
assert.strictEqual(collectedSlide.slideIndex, 2);
assert.strictEqual(collectedSlide.presentationId, "deck-2");
assert.strictEqual(collectedSlide.slideTitle, "Deck Title");
assert.match(collectedSlide.slideContent, /body: Point one/);
assert.ok(!collectedSlide.slideContent.includes("Secret speaker note"));
assert.strictEqual(collectedSlide.slideIdentity, "t1,b1");

// Content context capture + editable field apply (Docs).
const field = {
  tagName: "TEXTAREA",
  disabled: false,
  readOnly: false,
  value: "hello world",
  selectionStart: 0,
  selectionEnd: 5,
  events: [],
  focus() {},
  setRangeText(text, start, end) {
    this.value = this.value.slice(0, start) + text + this.value.slice(end);
  },
  dispatchEvent(event) { this.events.push(event); }
};
const docsContext = loadOfficeContext({
  location: {
    href: "https://docs.google.com/document/d/doc-123/edit",
    pathname: "/document/d/doc-123/edit",
    searchParams: new URLSearchParams("")
  },
  navigator: { language: "en" },
  document: {
    activeElement: field,
    getElementById: () => null
  },
  window: {
    getSelection: () => ({ rangeCount: 0, isCollapsed: true })
  },
  InputEvent: class InputEvent {
    constructor(type, init) { this.type = type; Object.assign(this, init || {}); }
  }
});
vm.runInContext(read("botplugin/office/02_context.js"), docsContext);
const captured = docsContext.GBOfficePage.capture();
assert.strictEqual(captured.context.text, "hello");
assert.strictEqual(captured.context.editable, true);
assert.strictEqual(captured.context.docId, "doc-123");
assert.strictEqual(captured.target.kind, "field");
assert.strictEqual(docsContext.GBOfficePage.apply(captured.target, "howdy"), true);
assert.strictEqual(field.value, "howdy world");
assert.strictEqual(field.events.length, 1);

// Undo-safe apply: if execCommand insertText fails, never mutate the DOM and
// return an explicit non-undoable/copy-only result.
let unsafeRangeMutations = 0;
const unsafeEditable = {
  isConnected: true,
  focus() {},
  dispatchEvent() {}
};
const unsafeSelection = {
  removeAllRanges() {},
  addRange() {}
};
const unsafeDoc = {
  defaultView: { getSelection: () => unsafeSelection },
  execCommand: () => false,
  createTextNode: () => { unsafeRangeMutations += 1; return {}; }
};
unsafeEditable.ownerDocument = unsafeDoc;
const unsafeRange = {
  collapsed: false,
  deleteContents() { unsafeRangeMutations += 1; },
  insertNode() { unsafeRangeMutations += 1; }
};
const unsafeTarget = { kind: "range", element: unsafeEditable, range: unsafeRange, text: "helo" };
const unsafeDetailed = docsContext.GBOfficePage.applyDetailed(unsafeTarget, "hello");
assert.deepStrictEqual(plain(unsafeDetailed), { ok: false, reason: "non_undoable" });
assert.strictEqual(docsContext.GBOfficePage.apply(unsafeTarget, "hello"), false);
assert.strictEqual(unsafeRangeMutations, 0, "failed undo-safe insertion never mutates the DOM");

// Content context capture (Sheets suite grid) is read-only unless editable DOM.
// Page globals are NOT read from the isolated content script; without the
// validated MAIN-world provider the context is explicitly selection-unavailable.
const sheetsContext = loadOfficeContext({
  location: {
    href: "http://localhost:3000/suite/sheet/sheet.html",
    pathname: "/suite/sheet/sheet.html",
    searchParams: new URLSearchParams("")
  },
  navigator: { language: "en" },
  document: { activeElement: null, getElementById: () => null },
  window: Object.assign({
    getSelection: () => ({ rangeCount: 0, isCollapsed: true })
  }, sheetWin)
});
vm.runInContext(read("botplugin/office/02_context.js"), sheetsContext);
const fallbackCaptured = sheetsContext.GBOfficePage.capture();
assert.strictEqual(fallbackCaptured.context.selectionUnavailable, true);
assert.ok(!fallbackCaptured.context.sheetSelection,
  "content script ignores page globals without the MAIN-world provider");
assert.strictEqual(fallbackCaptured.target, null);
assert.deepStrictEqual(
  plain(GBOffice.buildRequest("sheets", "formulaExplain", fallbackCaptured.context)),
  { ok: false, error: "selection_unavailable" });

// Background service worker simulation.
const storedSettings = {
  serverUrl: "https://api.example.test/",
  authToken: "test-token-4798",
  officeTargetLanguage: "Portuguese"
};
const listeners = {};
const fetchCalls = [];
const sentTabs = [];
const notifications = [];
const csrfRequests = [];
const scriptingCalls = [];
let defaultCsrfToken = "csrf-suite-token";
const csrfTokenQueue = [];
let nextFetch = async () => ({
  ok: true,
  status: 200,
  json: async () => ({ response: "AI result" })
});
const chromeStub = {
  runtime: {
    lastError: null,
    onInstalled: { addListener() {} },
    onMessage: { addListener(fn) { listeners.onMessage = fn; } }
  },
  tabs: {
    onUpdated: { addListener() {} },
    query: async () => [],
    sendMessage: async (id, msg) => {
      if (msg && msg.action === "gbOfficeGetCsrfToken") {
        csrfRequests.push({ id, msg });
        const token = csrfTokenQueue.length ? csrfTokenQueue.shift() : defaultCsrfToken;
        return token === null ? { success: false } : { success: true, token };
      }
      sentTabs.push({ id, msg });
      return { success: true };
    }
  },
  webNavigation: {
    onCommitted: { addListener(fn) { listeners.webNavigationCommitted = fn; } }
  },
  scripting: {
    executeScript: async (options) => {
      scriptingCalls.push(options);
      if (options && typeof options.func === "function") {
        return [{ result: "csrf-script-token" }];
      }
      return [];
    }
  },
  contextMenus: {
    create() {},
    onClicked: { addListener(fn) { listeners.onClicked = fn; } }
  },
  storage: {
    sync: {
      get: async (defaults) => Object.assign({}, defaults || {}, storedSettings),
      set: async () => {}
    }
  },
  notifications: { create(options) { notifications.push(options); } },
  alarms: { create() {}, onAlarm: { addListener() {} } }
};
const bgContext = vm.createContext({
  URL,
  URLSearchParams,
  chrome: chromeStub,
  console: { log() {}, warn() {}, error() {} },
  fetch: (url, options) => {
    fetchCalls.push({ url, options });
    return nextFetch(url, options);
  },
  setTimeout,
  clearTimeout,
  AbortController,
  globalThis: null
});
bgContext.globalThis = bgContext;
for (const file of [
  "botplugin/office/00_core.js",
  "botplugin/office/background.js",
  "botplugin/background.js"
]) {
  vm.runInContext(read(file), bgContext);
}
assert.ok(listeners.onMessage && listeners.onClicked, "background listeners registered");

function dispatchToBackground(message, sender) {
  return new Promise((resolve) => {
    listeners.onMessage(message, sender || { tab: { url: "https://docs.google.com/document/d/d1/edit" } }, resolve);
  });
}

(async () => {
  function wireWorldPair(contentWindow, pageWindow, origin) {
    const contentListeners = [];
    const pageListeners = [];
    function add(list, fn) { if (list.indexOf(fn) < 0) list.push(fn); }
    function remove(list, fn) {
      const index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    }
    contentWindow.addEventListener = (type, fn) => { if (type === "message") add(contentListeners, fn); };
    contentWindow.removeEventListener = (type, fn) => { if (type === "message") remove(contentListeners, fn); };
    contentWindow.postMessage = (data, targetOrigin) => {
      if (targetOrigin !== origin) return;
      const event = { origin, source: pageWindow, data: JSON.parse(JSON.stringify(data)) };
      pageListeners.slice().forEach((fn) => fn(event));
    };
    pageWindow.addEventListener = (type, fn) => { if (type === "message") add(pageListeners, fn); };
    pageWindow.removeEventListener = (type, fn) => { if (type === "message") remove(pageListeners, fn); };
    pageWindow.postMessage = (data, targetOrigin) => {
      if (targetOrigin !== origin) return;
      const event = { origin, source: contentWindow, data: JSON.parse(JSON.stringify(data)) };
      contentListeners.slice().forEach((fn) => fn(event));
    };
  }

  function makeSuiteContentWorld(urlString, providerDocument) {
    const origin = new URL(urlString).origin;
    const contentWindow = {
      getSelection: () => ({ rangeCount: 0, isCollapsed: true })
    };
    const context = vm.createContext({
      URL,
      URLSearchParams,
      console,
      setTimeout,
      clearTimeout,
      location: {
        href: urlString,
        origin,
        pathname: new URL(urlString).pathname,
        searchParams: new URLSearchParams("")
      },
      navigator: { language: "en" },
      window: contentWindow,
      document: providerDocument || {
        activeElement: null,
        getElementById: () => null,
        querySelectorAll: () => []
      },
      globalThis: null
    });
    context.globalThis = context;
    for (const file of [
      "botplugin/office/00_i18n.js",
      "botplugin/office/00_office_i18n.js",
      "botplugin/office/00_core.js",
      "botplugin/office/00_selection.js",
      "botplugin/office/00_suite_transport.js",
      "botplugin/office/02_context.js"
    ]) {
      vm.runInContext(read(file), context);
    }
    return { context, contentWindow, origin };
  }

  function makeSuitePageWorld(urlString) {
    const origin = new URL(urlString).origin;
    const context = vm.createContext({
      URL,
      URLSearchParams,
      console,
      setTimeout,
      clearTimeout,
      location: {
        href: urlString,
        origin,
        pathname: new URL(urlString).pathname,
        searchParams: new URLSearchParams("")
      },
      globalThis: null
    });
    context.globalThis = context;
    context.window = context;
    for (const file of [
      "botplugin/office/00_core.js",
      "botplugin/office/00_selection.js"
    ]) {
      vm.runInContext(read(file), context);
    }
    const pageWindow = vm.runInContext("globalThis", context);
    return { context, pageWindow, origin };
  }

  function loadSuiteProvider(world) {
    vm.runInContext(read("botplugin/office/00_suite_provider.js"), world.context);
  }

  // Two-world bridge: suite Sheets page globals live only in the MAIN world;
  // the isolated content script receives a validated context response.
  const sheetUrl = "http://localhost:3000/suite/sheet/sheet.html";
  const sheetPage = makeSuitePageWorld(sheetUrl);
  sheetPage.context.SheetAdvanced = sheetWin.SheetAdvanced;
  sheetPage.context.SheetVirtualGrid = sheetWin.SheetVirtualGrid;
  sheetPage.context.__LOADED_SHEET = sheetWin.__LOADED_SHEET;
  const sheetContent = makeSuiteContentWorld(sheetUrl);
  wireWorldPair(sheetContent.contentWindow, sheetPage.pageWindow, sheetPage.origin);
  loadSuiteProvider(sheetPage);
  const bridgedSheet = await sheetContent.context.GBOfficePage.captureAsync({ timeoutMs: 50 });
  assert.strictEqual(bridgedSheet.context.sheetId, "sheet-id-1");
  assert.strictEqual(bridgedSheet.context.sheetSelection.range, "A1:B2");
  assert.strictEqual(bridgedSheet.context.sheetSelection.cells.length, 4);
  assert.strictEqual(bridgedSheet.context.editable, false);
  assert.notStrictEqual(bridgedSheet.context.selectionUnavailable, true);
  assert.strictEqual(bridgedSheet.target, null);
  const capturedSheet = bridgedSheet;

  // Provider injection is idempotent when both the manifest MAIN script and
  // the background scripting fallback reach the same document.
  const idempotentWorld = makeSuitePageWorld(sheetUrl);
  let providerMessageListeners = 0;
  const providerReadyMessages = [];
  idempotentWorld.pageWindow.addEventListener = (type) => {
    if (type === "message") providerMessageListeners += 1;
  };
  idempotentWorld.pageWindow.postMessage = (data, targetOrigin) => {
    providerReadyMessages.push({ data, targetOrigin });
  };
  loadSuiteProvider(idempotentWorld);
  loadSuiteProvider(idempotentWorld);
  assert.strictEqual(providerMessageListeners, 1,
    "duplicate MAIN-world injection registers one message listener");
  assert.ok(idempotentWorld.context.GBOfficeSuiteProvider,
    "MAIN-world provider global is installed");
  const readyMessages = providerReadyMessages.filter((entry) =>
    entry.data && entry.data.type === "GB_OFFICE_PROVIDER_READY");
  assert.strictEqual(readyMessages.length, 1, "provider announces readiness once");
  assert.strictEqual(readyMessages[0].targetOrigin, idempotentWorld.origin,
    "provider handshake uses exact page origin");

  // Content transport reads the JS-readable CSRF token from cookie or meta.
  const csrfCookieWorld = makeSuiteContentWorld(sheetUrl, {
    cookie: "foo=1; csrf_token=csrf%2Fcookie; bar=2",
    querySelector: () => null,
    getElementById: () => null,
    querySelectorAll: () => []
  });
  assert.strictEqual(csrfCookieWorld.context.GBOfficeTransport.readCsrfToken(),
    "csrf/cookie");
  const csrfMetaWorld = makeSuiteContentWorld(sheetUrl, {
    cookie: "",
    querySelector: (selector) =>
      String(selector).includes("csrf") ? { content: "meta-token-1" } : null,
    getElementById: () => null,
    querySelectorAll: () => []
  });
  assert.strictEqual(csrfMetaWorld.context.GBOfficeTransport.readCsrfToken(),
    "meta-token-1");
  const csrfInvalidWorld = makeSuiteContentWorld(sheetUrl, {
    cookie: "csrf_token=bad%0Avalue",
    querySelector: () => null,
    getElementById: () => null,
    querySelectorAll: () => []
  });
  assert.strictEqual(csrfInvalidWorld.context.GBOfficeTransport.readCsrfToken(), "");

  // Provider request validation rejects wrong origin/source/shape.
  const providerValid = sheetPage.context.GBOfficeSuiteProvider.validRequest;
  const baseMeta = {
    origin: sheetPage.origin,
    expectedOrigin: sheetPage.origin,
    sourceMatches: true
  };
  const validRequestData = {
    type: "GB_OFFICE_CONTEXT_REQUEST", requestId: "req-1", app: "sheets"
  };
  assert.strictEqual(providerValid(validRequestData, baseMeta), true);
  assert.strictEqual(providerValid(validRequestData, Object.assign({}, baseMeta, {
    origin: "https://evil.example"
  })), false);
  assert.strictEqual(providerValid(validRequestData, Object.assign({}, baseMeta, {
    sourceMatches: false
  })), false);
  assert.strictEqual(providerValid(Object.assign({}, validRequestData, {
    requestId: "x".repeat(65)
  }), baseMeta), false);
  assert.strictEqual(providerValid(Object.assign({}, validRequestData, {
    app: "docs"
  }), baseMeta), false);

  // Two-world bridge: suite Slides title/body arrives and speaker notes never do.
  const slideUrl = "http://localhost:3000/suite/slides/slides.html";
  const slidePage = makeSuitePageWorld(slideUrl);
  slidePage.context.document = slideDoc;
  slidePage.context.__SLIDES_PRESENTATION_ID = "deck-2";
  const slideContent = makeSuiteContentWorld(slideUrl, {
    activeElement: null,
    getElementById: () => null,
    querySelectorAll: () => []
  });
  wireWorldPair(slideContent.contentWindow, slidePage.pageWindow, slidePage.origin);
  loadSuiteProvider(slidePage);
  const bridgedSlide = await slideContent.context.GBOfficePage.captureAsync({ timeoutMs: 50 });
  assert.strictEqual(bridgedSlide.context.slideIndex, 2);
  assert.strictEqual(bridgedSlide.context.presentationId, "deck-2");
  assert.strictEqual(bridgedSlide.context.slideTitle, "Deck Title");
  assert.match(bridgedSlide.context.slideContent, /body: Point one/);
  assert.ok(!bridgedSlide.context.slideContent.includes("Secret speaker note"));
  assert.ok(!JSON.stringify(bridgedSlide.context).includes("Secret speaker note"));
  assert.notStrictEqual(bridgedSlide.context.selectionUnavailable, true);

  // Fallback: without a provider, suite/Google canvas surfaces are explicitly
  // selection-unreadable (not falsely "nothing selected").
  const fallbackWorld = makeSuiteContentWorld(slideUrl);
  const fallbackSlides = await fallbackWorld.context.GBOfficePage.captureAsync({ timeoutMs: 10 });
  assert.strictEqual(fallbackSlides.context.selectionUnavailable, true);
  assert.deepStrictEqual(
    plain(GBOffice.buildRequest("slides", "speakerNotes", fallbackSlides.context)),
    { ok: false, error: "selection_unavailable" });
  const googleWorld = makeSuiteContentWorld("https://docs.google.com/presentation/d/p1/edit");
  const googleFallback = await googleWorld.context.GBOfficePage.captureAsync({ timeoutMs: 10 });
  assert.strictEqual(googleFallback.context.selectionUnavailable, true);
  assert.strictEqual(
    GBOfficeI18n.t("pt-BR", GBOffice.statusKeyForError("selection_unavailable")).trim().length > 0,
    true);

  // Docs transform from Google Docs uses configured server + auth header.
  let response = await dispatchToBackground({
    action: "officeTransform",
    app: "docs",
    actionId: "summarize",
    context: { text: "Hello office" },
    targetLanguage: "English"
  });
  assert.deepStrictEqual(plain(response), { success: true, text: "AI result" });
  assert.strictEqual(fetchCalls[fetchCalls.length - 1].url, "https://api.example.test/api/docs/ai");
  let sent = fetchCalls[fetchCalls.length - 1].options;
  assert.strictEqual(sent.method, "POST");
  assert.strictEqual(sent.headers.Authorization, "Bearer test-token-4798");
  assert.ok(!sent.headers["X-CSRF-Token"], "non-suite requests never read/send CSRF token");
  assert.strictEqual(sent.credentials, "omit");
  assert.strictEqual(JSON.parse(sent.body).selected_text, "Hello office");
  assert.ok(!JSON.stringify(response).includes("test-token-4798"));

  // Suite Sheets request uses same-origin base and sheet helper payload.
  response = await dispatchToBackground({
    action: "officeTransform",
    app: "sheets",
    actionId: "formulaExplain",
    context: capturedSheet.context
  }, { tab: { id: 21, url: "http://localhost:3000/suite/sheet/sheet.html" } });
  assert.deepStrictEqual(plain(response), { success: true, text: "AI result" });
  const sheetCall = fetchCalls[fetchCalls.length - 1];
  assert.strictEqual(sheetCall.url, "http://localhost:3000/api/sheet/ai");
  assert.strictEqual(sheetCall.options.credentials, "include");
  assert.ok(!sheetCall.options.headers.Authorization,
    "suite requests use same-origin session cookies, not the stored Bearer token");
  assert.strictEqual(sheetCall.options.headers["X-CSRF-Token"], "csrf-suite-token",
    "suite POST forwards the page CSRF token");
  assert.ok(csrfRequests.some((entry) =>
    entry.id === 21 && entry.msg.action === "gbOfficeGetCsrfToken"),
  "background asks the suite tab content script for the CSRF token");
  const sheetBody = JSON.parse(sheetCall.options.body);
  assert.match(sheetBody.command, /formula/i);
  assert.strictEqual(sheetBody.sheet_id, "sheet-id-1");

  // Slides helper payload includes slide context and excludes notes.
  response = await dispatchToBackground({
    action: "officeTransform",
    app: "slides",
    actionId: "speakerNotes",
    context: collectedSlide
  }, { tab: { url: "https://docs.google.com/presentation/d/p1/edit" } });
  assert.deepStrictEqual(plain(response), { success: true, text: "AI result" });
  const slideCall = fetchCalls[fetchCalls.length - 1];
  assert.strictEqual(slideCall.url, "https://api.example.test/api/slides/ai");
  assert.ok(!slideCall.options.headers["X-CSRF-Token"],
    "Google Slides requests do not send a page CSRF token");
  const slideBody = JSON.parse(slideCall.options.body);
  assert.strictEqual(slideBody.slide_index, 2);
  assert.strictEqual(slideBody.slide_title, "Deck Title");
  assert.ok(!slideBody.slide_content.includes("Secret speaker note"));

  // Invalid action, mismatch and too-long are rejected before fetch.
  const beforeInvalid = fetchCalls.length;
  response = await dispatchToBackground({
    action: "officeTransform", app: "docs", actionId: "formulaExplain",
    context: { text: "x" }
  });
  assert.deepStrictEqual(plain(response), { success: false, error: "unsupported_action" });
  response = await dispatchToBackground({
    action: "officeTransform", app: "docs", actionId: "summarize",
    context: { text: "x" }
  }, { tab: { url: "https://docs.google.com/spreadsheets/d/s1/edit" } });
  assert.deepStrictEqual(plain(response), { success: false, error: "unsupported_app" });
  response = await dispatchToBackground({
    action: "officeTransform", app: "docs", actionId: "summarize",
    context: { text: "x".repeat(8001) }
  });
  assert.deepStrictEqual(plain(response), { success: false, error: "too_long" });
  assert.strictEqual(fetchCalls.length, beforeInvalid, "invalid requests never reach fetch");

  // 503 ai_unavailable returns a sanitized visible-error envelope.
  nextFetch = async () => ({
    ok: false,
    status: 503,
    json: async () => ({ error: "ai_unavailable", reason: "not_configured" })
  });
  response = await dispatchToBackground({
    action: "officeTransform", app: "docs", actionId: "improve",
    context: { text: "do not echo this document text" }
  });
  assert.deepStrictEqual(plain(response), {
    success: false, error: "ai_unavailable", reason: "not_configured"
  });
  assert.ok(!JSON.stringify(response).includes("do not echo"));

  // 401/403 map to an explicit sign-in/configure-token status without leaking.
  for (const status of [401, 403]) {
    nextFetch = async () => ({
      ok: false,
      status,
      json: async () => ({ error: "unauthorized", detail: "Bearer test-token-4798" })
    });
    response = await dispatchToBackground({
      action: "officeTransform", app: "docs", actionId: "improve",
      context: { text: "do not echo this document text" }
    });
    assert.deepStrictEqual(plain(response), { success: false, error: "auth_required" });
    assert.strictEqual(GBOffice.statusKeyForError(response.error),
      "office-status-auth-required");
    assert.ok(!JSON.stringify(response).includes("test-token-4798"));
    assert.ok(!JSON.stringify(response).includes("do not echo"));
  }
  response = await dispatchToBackground({
    action: "officeTransform", app: "sheets", actionId: "formulaExplain",
    context: capturedSheet.context
  }, { tab: { id: 22, url: "http://localhost:3000/suite/sheet/sheet.html" } });
  assert.deepStrictEqual(plain(response), { success: false, error: "auth_required" });

  // Suite 403 csrf_validation_failed is reported honestly, never mislabeled as
  // auth_required, and the token never leaks into the envelope.
  nextFetch = async () => ({
    ok: false,
    status: 403,
    json: async () => ({
      error: "csrf_validation_failed",
      message: "CSRF token missing"
    })
  });
  response = await dispatchToBackground({
    action: "officeTransform", app: "sheets", actionId: "formulaExplain",
    context: capturedSheet.context
  }, { tab: { id: 23, url: "http://localhost:3000/suite/sheet/sheet.html" } });
  assert.deepStrictEqual(plain(response), { success: false, error: "csrf_required" });
  assert.strictEqual(GBOffice.statusKeyForError("csrf_required"),
    "office-status-csrf-required");
  assert.ok(GBOfficeI18n.t("en", "office-status-csrf-required").trim().length > 0);
  assert.ok(!JSON.stringify(response).includes("csrf-suite-token"));

  // A stale CSRF token triggers one refresh retry with the new header.
  csrfTokenQueue.push("csrf-old", "csrf-new");
  let csrfAttempts = 0;
  nextFetch = async (url, options) => {
    csrfAttempts += 1;
    if (csrfAttempts === 1) {
      return {
        ok: false,
        status: 403,
        json: async () => ({ error: "csrf_validation_failed", message: "token invalid" })
      };
    }
    assert.strictEqual(options.headers["X-CSRF-Token"], "csrf-new");
    return { ok: true, status: 200, json: async () => ({ response: "retried result" }) };
  };
  response = await dispatchToBackground({
    action: "officeTransform", app: "sheets", actionId: "formulaExplain",
    context: capturedSheet.context
  }, { tab: { id: 24, url: "http://localhost:3000/suite/sheet/sheet.html" } });
  assert.deepStrictEqual(plain(response), { success: true, text: "retried result" });
  assert.strictEqual(csrfAttempts, 2, "CSRF refresh retries exactly once");
  assert.strictEqual(fetchCalls[fetchCalls.length - 1].options.headers["X-CSRF-Token"],
    "csrf-new");

  // If the content-script token response is unavailable, the background uses
  // the isolated scripting fallback on the same tab.
  defaultCsrfToken = null;
  nextFetch = async () => ({
    ok: true, status: 200, json: async () => ({ response: "fallback token result" })
  });
  response = await dispatchToBackground({
    action: "officeTransform", app: "sheets", actionId: "formulaExplain",
    context: capturedSheet.context
  }, { tab: { id: 25, url: "http://localhost:3000/suite/sheet/sheet.html" } });
  assert.deepStrictEqual(plain(response), { success: true, text: "fallback token result" });
  assert.strictEqual(fetchCalls[fetchCalls.length - 1].options.headers["X-CSRF-Token"],
    "csrf-script-token");
  assert.ok(scriptingCalls.some((call) =>
    typeof call.func === "function" && call.target && call.target.tabId === 25),
  "isolated scripting fallback reads token from the suite tab");
  defaultCsrfToken = "csrf-suite-token";

  // Background navigation hook injects the MAIN provider only on suite
  // Sheets/Slides URLs, with the exact file order and world.
  assert.ok(listeners.webNavigationCommitted,
    "background registers webNavigation.onCommitted");
  await listeners.webNavigationCommitted({
    frameId: 0, tabId: 71, url: "http://localhost:3000/suite/sheet/sheet.html"
  });
  await new Promise((resolve) => setTimeout(resolve, 0));
  const providerCall = scriptingCalls.find((call) =>
    Array.isArray(call.files) && call.target && call.target.tabId === 71);
  assert.ok(providerCall, "committed suite Sheet navigation injects provider");
  assert.strictEqual(providerCall.world, "MAIN");
  assert.deepStrictEqual(plain(providerCall.files), [
    "office/00_core.js",
    "office/00_selection.js",
    "office/00_suite_provider.js"
  ]);
  const injectionCount = scriptingCalls.length;
  await listeners.webNavigationCommitted({
    frameId: 1, tabId: 72, url: "http://localhost:3000/suite/sheet/sheet.html"
  });
  await listeners.webNavigationCommitted({
    frameId: 0, tabId: 73, url: "https://docs.google.com/spreadsheets/d/s1/edit"
  });
  await listeners.webNavigationCommitted({
    frameId: 0, tabId: 74, url: "http://localhost:3000/suite/docs/docs.html"
  });
  await listeners.webNavigationCommitted({
    frameId: 0, tabId: 75, url: "https://web.whatsapp.com/"
  });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.strictEqual(scriptingCalls.length, injectionCount,
    "subframes, Google, suite Docs and WhatsApp never get the suite provider");

  response = await dispatchToBackground({
    action: "officeEnsureProvider", app: "slides"
  }, { tab: { id: 76, url: "http://localhost:3000/suite/slides/slides.html" } });
  assert.deepStrictEqual(plain(response), { success: true });
  assert.ok(scriptingCalls.some((call) =>
    Array.isArray(call.files) && call.target && call.target.tabId === 76),
  "on-demand provider handshake injects into MAIN world");
  response = await dispatchToBackground({
    action: "officeEnsureProvider", app: "docs"
  }, { tab: { id: 77, url: "http://localhost:3000/suite/slides/slides.html" } });
  assert.deepStrictEqual(plain(response), { success: false },
    "provider handshake rejects an app/URL mismatch");

  // Network failures never leak tokens or document text.
  nextFetch = async () => {
    throw new Error("Bearer test-token-4798 failed for do not echo this document text");
  };
  response = await dispatchToBackground({
    action: "officeTransform", app: "docs", actionId: "improve",
    context: { text: "do not echo this document text" }
  });
  assert.deepStrictEqual(plain(response), { success: false, error: "network_error" });
  assert.ok(!JSON.stringify(response).includes("test-token-4798"));
  assert.ok(!JSON.stringify(response).includes("do not echo"));

  // Context menu Fix grammar and Translate on office pages produce previews.
  nextFetch = async () => ({ ok: true, status: 200, json: async () => ({ response: "Fixed text" }) });
  const grammarFetches = fetchCalls.length;
  await listeners.onClicked(
    { menuItemId: "gb-correct-grammar", selectionText: "helo wrld" },
    { id: 7, url: "https://docs.google.com/document/d/d1/edit" }
  );
  assert.strictEqual(fetchCalls.length, grammarFetches + 1);
  const grammarBody = JSON.parse(fetchCalls[fetchCalls.length - 1].options.body);
  assert.strictEqual(grammarBody.action, "grammar");
  assert.strictEqual(grammarBody.selected_text, "helo wrld");
  let lastTabMessage = sentTabs[sentTabs.length - 1];
  assert.strictEqual(lastTabMessage.id, 7);
  assert.strictEqual(lastTabMessage.msg.action, "gbOfficeShowResult");
  assert.strictEqual(lastTabMessage.msg.actionId, "grammar");
  assert.strictEqual(lastTabMessage.msg.text, "Fixed text");

  nextFetch = async () => ({ ok: true, status: 200, json: async () => ({ response: "Texto traduzido" }) });
  await listeners.onClicked(
    { menuItemId: "gb-translate", selectionText: "Some text" },
    { id: 8, url: "https://docs.google.com/document/d/d1/edit" }
  );
  const translateBody = JSON.parse(fetchCalls[fetchCalls.length - 1].options.body);
  assert.strictEqual(translateBody.action, "translate");
  assert.strictEqual(translateBody.prompt, "Portuguese");
  lastTabMessage = sentTabs[sentTabs.length - 1];
  assert.strictEqual(lastTabMessage.msg.actionId, "translate");
  assert.strictEqual(lastTabMessage.msg.text, "Texto traduzido");

  nextFetch = async () => ({
    ok: false, status: 503,
    json: async () => ({ error: "ai_unavailable", reason: "not_configured" })
  });
  await listeners.onClicked(
    { menuItemId: "gb-translate", selectionText: "Some text" },
    { id: 9, url: "https://docs.google.com/document/d/d1/edit" }
  );
  lastTabMessage = sentTabs[sentTabs.length - 1];
  assert.strictEqual(lastTabMessage.id, 9);
  assert.strictEqual(lastTabMessage.msg.action, "gbOfficeShowError");
  assert.strictEqual(lastTabMessage.msg.key, "office-status-ai-unavailable");

  // Translate outside office has an honest fallback notification, not a dead break.
  const beforeNotification = notifications.length;
  const fetchesBefore = fetchCalls.length;
  await listeners.onClicked(
    { menuItemId: "gb-translate", selectionText: "Some text" },
    { id: 10, url: "https://web.whatsapp.com/" }
  );
  assert.strictEqual(fetchCalls.length, fetchesBefore);
  assert.strictEqual(notifications.length, beforeNotification + 1);
  assert.strictEqual(notifications[notifications.length - 1].title,
    "General Bots - Translate with AI");

  // Existing WhatsApp/Free AI Router handlers remain present.
  const backgroundSource = read("botplugin/background.js");
  assert.match(backgroundSource, /case "processText"/);
  assert.match(backgroundSource, /case "correctGrammar"/);
  assert.match(backgroundSource, /case "generateAutoReply"/);
  assert.ok(!/case "gb-translate":\s*break;/.test(backgroundSource),
    "gb-translate is no longer an empty stub");
  assert.match(read("botplugin/llm-router.js"), /clearProviders\(\)/);

  // Privacy, accessibility and UI contracts.
  const officeSources = [
    "botplugin/office/00_i18n.js",
    "botplugin/office/00_office_i18n.js",
    "botplugin/office/00_shortcuts_i18n.js",
    "botplugin/office/00_core.js",
    "botplugin/office/00_selection.js",
    "botplugin/office/00_suite_transport.js",
    "botplugin/office/00_suite_provider.js",
    "botplugin/office/01_ui.js",
    "botplugin/office/02_context.js",
    "botplugin/office/03_boot.js",
    "botplugin/office/background.js"
  ].map(read).join("\n");
  assert.ok(!/navigator\.clipboard\.readText|clipboard\.read\s*\(/.test(officeSources),
    "office scripts never read the clipboard");
  assert.match(read("botplugin/office/03_boot.js"), /navigator\.clipboard\.writeText/);
  assert.ok(!/console\.(log|info|warn|error)\s*\(/.test(officeSources),
    "office scripts do not log content or credentials");
  assert.ok(!/postMessage\([^)]*,\s*["']\*["']/.test(officeSources),
    "handshake does not post to wildcard origin");
  assert.match(officeSources, /event\.origin !== location\.origin/);
  const uiSource = read("botplugin/office/01_ui.js");
  assert.match(uiSource, /role:\s*"complementary"/);
  assert.match(uiSource, /role:\s*"status"/);
  assert.match(uiSource, /"aria-live":\s*"polite"/);
  assert.match(uiSource, /aria-expanded/);
  assert.match(uiSource, /event\.key === "Escape"/);
  assert.match(uiSource, /event\.altKey && event\.shiftKey/);
  const css = read("botplugin/office/office.css");
  assert.match(css, /:focus-visible/);
  assert.match(css, /@media \(max-width: 640px\)/);
  assert.match(css, /@media print/);
  assert.ok(!/#[0-9a-fA-F]{3,8}\b/.test(css), "office CSS uses identity tokens, not ad-hoc colors");

  // Boot identity: ui.setApp(app) runs before configure so per-app actions and
  // per-app toggles are evaluated for the actual detected app.
  const bootSource = read("botplugin/office/03_boot.js");
  assert.ok(bootSource.indexOf("ui.setApp(app)") >= 0,
    "boot sets app identity before configure");
  assert.ok(bootSource.indexOf("ui.setApp(app)") < bootSource.indexOf("configure();"),
    "ui.setApp(app) precedes configure()");
  assert.ok(!/collectSheetSelection\s*\(\s*window/.test(read("botplugin/office/02_context.js")),
    "content script never reads suite page globals");
  assert.ok(!/collectSlidesContext\s*\(\s*document\s*,\s*window/.test(
    read("botplugin/office/02_context.js")), "content script never reads suite slide globals");
  const sheetBoot = runOfficeBoot(
    "http://localhost:3000/suite/sheet/sheet.html",
    { officeSheetsEnabled: true, officeSlidesEnabled: false });
  assert.strictEqual(sheetBoot.badgeText, "Sheets");
  const sheetActionIds = sheetBoot.actions.map((entry) => entry.id);
  for (const action of ["formulaExplain", "formulaGenerate", "cleanData"]) {
    assert.ok(sheetActionIds.includes(action), `Sheets boot exposes ${action}`);
  }
  assert.ok(!sheetActionIds.includes("slideOutline"), "Sheets boot omits slide actions");
  assert.ok(sheetBoot.actions.every((entry) => entry.disabled === false),
    "Sheets buttons are enabled when Sheets is enabled");
  const slidesBoot = runOfficeBoot(
    "http://localhost:3000/suite/slides/slides.html",
    { officeSheetsEnabled: false, officeSlidesEnabled: true });
  assert.strictEqual(slidesBoot.badgeText, "Slides");
  const slideActionIds = slidesBoot.actions.map((entry) => entry.id);
  for (const action of ["slideOutline", "speakerNotes", "slideTranslate"]) {
    assert.ok(slideActionIds.includes(action), `Slides boot exposes ${action}`);
  }
  assert.ok(!slideActionIds.includes("formulaExplain"), "Slides boot omits sheet actions");
  assert.ok(slidesBoot.actions.every((entry) => entry.disabled === false),
    "Slides buttons stay enabled while Sheets is disabled (per-app toggle isolation)");
  const disabledSheetsBoot = runOfficeBoot(
    "http://localhost:3000/suite/sheet/sheet.html",
    { officeSheetsEnabled: false, officeSlidesEnabled: true });
  assert.strictEqual(disabledSheetsBoot.badgeText, "Sheets");
  assert.ok(disabledSheetsBoot.actions.length > 0);
  assert.ok(disabledSheetsBoot.actions.every((entry) => entry.disabled === true),
    "disabling Sheets disables only its own actions");
  const darkBoot = runOfficeBoot(
    "http://localhost:3000/suite/sheet/sheet.html", {}, { dark: true });
  assert.strictEqual(darkBoot.root.getAttribute("data-gb-office-scheme"), "dark");
  assert.strictEqual(darkBoot.doc.documentElement.getAttribute("data-color-scheme"), null,
    "office dark scheme does not mutate the host document root");
  assert.match(read("botplugin/office/01_ui.js"), /matchMedia\("\(prefers-color-scheme: dark\)"\)/);
  assert.match(read("botplugin/identity-tokens.css"),
    /\.gb-office-root\[data-gb-office-scheme="dark"\]/);
  assert.match(read("botplugin/office/03_boot.js"), /applyDetailed/);
  assert.match(read("botplugin/office/02_context.js"), /non_undoable/);
  assert.match(read("botplugin/office/background.js"), /credentials: suiteRequest \? "include" : "omit"/);
  assert.match(read("botplugin/office/background.js"), /response\.status === 401 \|\| response\.status === 403/);

  const optionsHtml = read("botplugin/options.html");
  const optionsSettings = read("botplugin/options/01_tabs_settings.js");
  const optionsSave = read("botplugin/options/02_actions_boot.js");
  const popupHtml = read("botplugin/popup.html");
  const popupJs = read("botplugin/popup.js");
  for (const id of [
    "office-assistant-enabled", "office-docs-enabled",
    "office-sheets-enabled", "office-slides-enabled", "office-target-language"
  ]) {
    assert.ok(optionsHtml.includes(`id="${id}"`), `options UI has ${id}`);
  }
  assert.ok(optionsSettings.includes("officeAssistantEnabled"));
  assert.ok(optionsSave.includes("officeSheetsEnabled"));
  assert.ok(popupHtml.includes('id="office-assistant-enabled"'));
  assert.ok(popupJs.includes("officeAssistantEnabled"));
  for (const labelId of [
    "office-assistant-label", "office-docs-label",
    "office-sheets-label", "office-slides-label"
  ]) {
    assert.ok(optionsHtml.includes(`id="${labelId}"`), `options switch label ${labelId}`);
  }
  assert.ok(optionsHtml.includes('aria-labelledby="office-assistant-label"'));
  assert.ok(popupHtml.includes('aria-labelledby="office-assistant-label"'));
  assert.ok(optionsHtml.includes('src="office/00_office_i18n.js"'));
  assert.ok(popupHtml.includes('src="office/00_office_i18n.js"'));
  assert.ok(optionsHtml.includes("data-office-i18n="));
  assert.ok(popupHtml.includes("data-office-i18n="));
  assert.match(optionsSettings, /GBOfficeI18n/);
  assert.match(popupJs, /GBOfficeI18n/);
  assert.match(optionsSave, /setAttribute\("role", "status"\)/);
  assert.match(optionsSave, /aria-live/);
  assert.match(popupJs, /setAttribute\("role", "status"\)/);
  assert.match(popupHtml, /role="status"/);
  assert.ok(GBOfficeI18n.CATALOGS["pt-BR"]["office-options-auth-note"] !==
    GBOfficeI18n.CATALOGS.en["office-options-auth-note"]);
  const readme = read("botplugin/README.md");
  assert.match(readme, /Docs, Sheets and Slides assistant/);
  assert.match(readme, /Selection assistant/);
  assert.match(readme, /Explain formula/);
  assert.match(readme, /Speaker notes/);
  assert.match(readme, /Deferred —/);
  assert.match(readme, /No clipboard read API/);
  assert.match(readme, /clipboard only after the user presses/);
  assert.match(readme, /Kilo Free/);
  assert.match(readme, /Free AI Router/);
  assert.match(readme, /MAIN-world provider/);
  assert.match(readme, /same-origin session cookie/);
  assert.match(readme, /non-undoable\/copy-only/);

  console.log("issue 4798 BotPlugin office parity: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
