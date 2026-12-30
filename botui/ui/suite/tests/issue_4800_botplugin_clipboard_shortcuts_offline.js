#!/usr/bin/env node
"use strict";

/*
 * #4800 — BotPlugin Docs/Sheets/Slides clipboard & keyboard shortcut layer.
 * Offline VM + source contracts: shortcut classification, native pass-through,
 * explicit copy/cut/paste, iframe selection apply, bridge validation and i18n.
 * Run: node botui/ui/suite/tests/issue_4800_botplugin_clipboard_shortcuts_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));
const plain = (value) => JSON.parse(JSON.stringify(value));

const manifest = JSON.parse(read("botplugin/manifest.json"));
const officeContent = manifest.content_scripts.find((entry) =>
  Array.isArray(entry.js) && entry.js.includes("office/00_core.js"));
assert.ok(officeContent, "manifest injects the office content script");
for (const file of [
  "office/00_i18n.js", "office/00_shortcuts_i18n.js", "office/00_core.js",
  "office/00_selection.js", "office/02_context.js", "office/02_shortcuts.js",
  "office/03_boot.js"
]) {
  assert.ok(officeContent.js.includes(file), `office content script includes ${file}`);
  assert.ok(exists("botplugin/" + file), `manifest-referenced file exists: ${file}`);
}
assert.ok(officeContent.js.indexOf("office/00_shortcuts_i18n.js") >
  officeContent.js.indexOf("office/00_i18n.js"), "shortcut locale merge loads after base locale");
assert.ok(officeContent.js.indexOf("office/02_shortcuts.js") <
  officeContent.js.indexOf("office/03_boot.js"), "shortcut layer loads before boot");
assert.ok(!manifest.permissions.includes("clipboardRead"), "no clipboardRead permission");
assert.ok(!manifest.host_permissions.includes("<all_urls>"), "no broad host permission");

function loadOffice(extra, withContext) {
  const files = [
    "botplugin/office/00_i18n.js", "botplugin/office/00_shortcuts_i18n.js",
    "botplugin/office/00_core.js", "botplugin/office/00_selection.js"
  ];
  if (withContext) files.push("botplugin/office/02_context.js");
  files.push("botplugin/office/02_shortcuts.js");
  const context = vm.createContext(Object.assign({
    URL, URLSearchParams, console, Date, globalThis: null
  }, extra || {}));
  context.globalThis = context;
  for (const file of files) vm.runInContext(read(file), context);
  return context;
}

// Localized shortcut status keys exist in all 10 locale catalogs.
const i18nContext = loadOffice({});
const { GBOfficeI18n, GBOfficeShortcuts } = i18nContext;
assert.ok(GBOfficeI18n && GBOfficeShortcuts);
const keys = Object.keys(GBOfficeI18n.CATALOGS.en).sort();
for (const locale of GBOfficeI18n.LOCALES) {
  const catalog = GBOfficeI18n.CATALOGS[locale];
  assert.deepStrictEqual(Object.keys(catalog).sort(), keys, `catalog keys for ${locale}`);
  for (const key of keys) {
    assert.ok(String(catalog[key] || "").trim(), `${locale}:${key} is not blank`);
  }
}
for (const key of [
  "office-status-cut", "office-status-pasted",
  "office-status-paste-failed", "office-status-shortcut-unavailable"
]) assert.ok(keys.includes(key), `shortcut i18n key ${key}`);
const ptLocale = GBOfficeI18n.LOCALES.find((locale) => locale === "pt-BR");
assert.strictEqual(GBOfficeI18n.t(ptLocale, "office-status-cut"),
  GBOfficeI18n.CATALOGS[ptLocale]["office-status-cut"]);
assert.notStrictEqual(GBOfficeI18n.CATALOGS[ptLocale]["office-status-cut"],
  GBOfficeI18n.CATALOGS.en["office-status-cut"]);

// Context-menu actions are registered for every office app.
const officeCore = i18nContext.GBOffice;
assert.ok(officeCore.actionsFor("sheets").includes("grammar"));
assert.ok(officeCore.actionsFor("sheets").includes("translate"));
assert.ok(officeCore.actionsFor("slides").includes("grammar"));
assert.ok(officeCore.actionsFor("slides").includes("translate"));

// Shortcut classification (Ctrl or Cmd, no IME/alt/shift collisions).
const classifyKeyEvent = GBOfficeShortcuts.classifyKeyEvent;
const cases = [
  [{ key: "c", ctrlKey: true }, "copy"], [{ key: "C", metaKey: true }, "copy"],
  [{ key: "x", ctrlKey: true }, "cut"], [{ key: "v", metaKey: true }, "paste"],
  [{ key: "a", ctrlKey: true }, "selectAll"], [{ key: "z", ctrlKey: true }, "undo"],
  [{ key: "z", ctrlKey: true, shiftKey: true }, "redo"], [{ key: "y", ctrlKey: true }, "redo"],
  [{ key: "s", metaKey: true }, "save"], [{ key: "f", ctrlKey: true }, "find"],
  [{ code: "KeyC", ctrlKey: true }, "copy"]
];
for (const [event, expected] of cases) {
  assert.strictEqual(classifyKeyEvent(event), expected, JSON.stringify(event));
}
for (const event of [
  null, { key: "c" }, { key: "c", ctrlKey: true, isComposing: true },
  { key: "Process", ctrlKey: true, keyCode: 229 },
  { key: "c", ctrlKey: true, altKey: true },
  { key: "c", ctrlKey: true, shiftKey: true }, { key: "b", ctrlKey: true }
]) assert.strictEqual(classifyKeyEvent(event), null, JSON.stringify(event));

// Safe handshake lists capabilities/shortcuts and no secrets.
const handshake = GBOfficeShortcuts.buildHandshake();
assert.strictEqual(handshake.type, "GB_BOTPLUGIN_READY");
assert.ok(handshake.capabilities.includes("clipboard-paste"));
assert.ok(handshake.capabilities.includes("shortcuts"));
assert.deepStrictEqual(plain(handshake.shortcuts),
  ["copy", "cut", "paste", "selectAll", "undo", "redo", "save", "find"]);
assert.ok(!JSON.stringify(handshake).toLowerCase().includes("token"));
assert.ok(!JSON.stringify(handshake).toLowerCase().includes("credential"));

// Bridge origin/shape/user-gesture validation.
const meta = {
  origin: "https://docs.google.com", expectedOrigin: "https://docs.google.com",
  sourceMatches: true, userActivated: true
};
const validateBridgeRequest = GBOfficeShortcuts.validateBridgeRequest;
const request = (data, override) =>
  validateBridgeRequest(data, Object.assign({}, meta, override || {}));
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "open" }), "");
assert.strictEqual(request({
  type: "GB_BOTPLUGIN_REQUEST", action: "clipboard", operation: "copy", text: "ok"
}), "");
assert.strictEqual(request({
  type: "GB_BOTPLUGIN_REQUEST", action: "clipboard", operation: "paste"
}), "");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "open" },
  { origin: "https://evil.example" }), "invalid_origin");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "open" },
  { sourceMatches: false }), "invalid_source");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "open" },
  { userActivated: false }), "not_user_initiated");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "transform" }),
  "unsupported_action");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "clipboard",
  operation: "copy" }), "invalid_request");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "clipboard",
  operation: "copy", text: "x".repeat(GBOfficeShortcuts.MAX_BRIDGE_TEXT + 1) }), "too_long");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "clipboard",
  operation: "copy", text: "bad\u0001text" }), "invalid_request");
assert.strictEqual(request({ type: "GB_BOTPLUGIN_REQUEST", action: "clipboard",
  operation: "paste", text: "sneaky" }), "invalid_request");

// Editable Docs context + explicit clipboard actions.
const field = {
  tagName: "TEXTAREA", disabled: false, readOnly: false, value: "hello world",
  selectionStart: 0, selectionEnd: 5, events: [], focus() {},
  setRangeText(text, start, end) {
    this.value = this.value.slice(0, start) + text + this.value.slice(end);
  },
  dispatchEvent(event) { this.events.push(event); }
};
const docsDocument = {
  activeElement: field, getElementById: () => null, querySelectorAll: () => [],
  addEventListener() {}, removeEventListener() {}
};
const docsContext = loadOffice({
  location: {
    href: "https://docs.google.com/document/d/doc-4800/edit",
    pathname: "/document/d/doc-4800/edit", searchParams: new URLSearchParams("")
  },
  navigator: { language: "en" }, document: docsDocument,
  window: {
    getSelection: () => ({ rangeCount: 0, isCollapsed: true }),
    addEventListener() {}, removeEventListener() {}
  },
  InputEvent: class InputEvent {
    constructor(type, init) { this.type = type; Object.assign(this, init || {}); }
  }
}, true);
assert.ok(docsContext.GBOfficePage && docsContext.GBOfficeShortcuts);
const statuses = [];
let opened = 0;
const controller = docsContext.GBOfficeShortcuts.create({
  onStatus: (key, kind) => statuses.push([key, kind]),
  onOpen: () => { opened += 1; return true; },
  onShortcut: () => {}
});

// Default keydown and clipboard events never swallow native behavior.
let prevented = false;
assert.strictEqual(controller.handleKeydown({
  key: "c", ctrlKey: true, preventDefault() { prevented = true; }
}), "copy");
assert.strictEqual(prevented, false, "native Ctrl+C is not cancelled by default");
let copySet = 0;
assert.strictEqual(controller.handleCopy({
  clipboardData: { setData() { copySet += 1; } },
  preventDefault() { prevented = true; }
}), false);
assert.strictEqual(copySet, 0, "copy event is ignored when no action is armed");
assert.strictEqual(prevented, false);
let getCalls = 0;
assert.strictEqual(controller.handlePaste({
  clipboardData: { getData() { getCalls += 1; return "secret"; } },
  preventDefault() { prevented = true; }
}), false);
assert.strictEqual(getCalls, 0, "paste event clipboard data is not read unless armed");
assert.strictEqual(prevented, false);

// Armed copy/cut/paste use clipboard events and mutate the real target.
assert.strictEqual(controller.arm("copy", { text: "AI result" }), true);
let clipboardText = "";
let copyPrevented = false;
assert.strictEqual(controller.handleCopy({
  clipboardData: { setData(type, value) {
    assert.strictEqual(type, "text/plain"); clipboardText = value;
  } },
  preventDefault() { copyPrevented = true; }
}), true);
assert.strictEqual(clipboardText, "AI result");
assert.strictEqual(copyPrevented, true);
assert.strictEqual(statuses[statuses.length - 1][0], "office-status-copied");

field.value = "hello world";
field.selectionStart = 0;
field.selectionEnd = 5;
assert.strictEqual(controller.arm("cut", { text: "cut text" }), true);
let cutText = "";
let cutPrevented = false;
assert.strictEqual(controller.handleCut({
  clipboardData: { setData(type, value) { cutText = value; } },
  preventDefault() { cutPrevented = true; }
}), true);
assert.strictEqual(cutText, "cut text");
assert.strictEqual(field.value, " world");
assert.strictEqual(cutPrevented, true);
assert.strictEqual(statuses[statuses.length - 1][0], "office-status-cut");

field.value = "hello world";
field.selectionStart = 5;
field.selectionEnd = 5;
field.events.length = 0;
assert.strictEqual(controller.arm("paste", {}), true);
let pastePrevented = false;
assert.strictEqual(controller.handlePaste({
  clipboardData: { getData(type) {
    assert.strictEqual(type, "text/plain"); return " there";
  } },
  preventDefault() { pastePrevented = true; }
}), true);
assert.strictEqual(field.value, "hello there world");
assert.strictEqual(pastePrevented, true);
assert.strictEqual(field.events.length, 1);
assert.strictEqual(statuses[statuses.length - 1][0], "office-status-pasted");

// Paste/cut fall back without cancelling native behavior when no target exists.
docsDocument.activeElement = null;
assert.strictEqual(controller.arm("paste", {}), true);
const fetchesBefore = getCalls;
let failedPastePrevented = false;
assert.strictEqual(controller.handlePaste({
  clipboardData: { getData() { getCalls += 1; return "text"; } },
  preventDefault() { failedPastePrevented = true; }
}), false);
assert.strictEqual(getCalls, fetchesBefore + 1);
assert.strictEqual(failedPastePrevented, false);
assert.strictEqual(statuses[statuses.length - 1][0], "office-status-paste-failed");

assert.strictEqual(controller.arm("cut", { text: "x" }), true);
let cutSet = 0;
let failedCutPrevented = false;
assert.strictEqual(controller.handleCut({
  clipboardData: { setData() { cutSet += 1; } },
  preventDefault() { failedCutPrevented = true; }
}), false);
assert.strictEqual(cutSet, 0);
assert.strictEqual(failedCutPrevented, false);

// Explicit non-clipboard shortcut is only cancelled when armed with intent.
assert.strictEqual(controller.arm("selectAll", { preventDefault: true }), true);
let selectAllPrevented = false;
assert.strictEqual(controller.handleKeydown({
  key: "a", ctrlKey: true, preventDefault() { selectAllPrevented = true; }
}), "selectAll");
assert.strictEqual(selectAllPrevented, true);
assert.strictEqual(controller.pendingAction(), null);
assert.strictEqual(controller.arm("copy", { text: "x" }), true);
assert.strictEqual(controller.handleKeydown({
  key: "c", ctrlKey: true, preventDefault() { prevented = true; }
}), "copy");
assert.strictEqual(controller.pendingAction(), "copy",
  "copy keydown is not cancelled because the copy event performs the action");

// Legacy copy fallback and bridge handler.
let legacyText = "";
docsContext.document.execCommand = function (command) {
  if (command === "copy") controller.handleCopy({
    clipboardData: { setData(type, value) { legacyText = value; } },
    preventDefault() {}
  });
  return true;
};
assert.strictEqual(controller.legacyCopy("legacy payload"), true);
assert.strictEqual(legacyText, "legacy payload");
assert.strictEqual(controller.pendingAction(), null);
docsContext.document.execCommand = () => false;
assert.strictEqual(controller.legacyCopy("nope"), false);
assert.strictEqual(controller.pendingAction(), null);

assert.strictEqual(controller.handleBridgeRequest(
  { type: "GB_BOTPLUGIN_REQUEST", action: "open" }, meta).success, true);
assert.strictEqual(opened, 1);
docsContext.document.execCommand = function (command) {
  if (command === "copy") controller.handleCopy({
    clipboardData: { setData(type, value) { legacyText = value; } },
    preventDefault() {}
  });
  return true;
};
assert.deepStrictEqual(plain(controller.handleBridgeRequest(
  { type: "GB_BOTPLUGIN_REQUEST", action: "clipboard", operation: "copy", text: "bridge" },
  meta)), { success: true });
assert.strictEqual(legacyText, "bridge");
assert.deepStrictEqual(plain(controller.handleBridgeRequest(
  { type: "GB_BOTPLUGIN_REQUEST", action: "clipboard", operation: "paste" }, meta)),
  { success: true, armed: true });
assert.strictEqual(controller.pendingAction(), "paste");
assert.deepStrictEqual(plain(controller.handleBridgeRequest(
  { type: "GB_BOTPLUGIN_REQUEST", action: "open" },
  Object.assign({}, meta, { origin: "https://evil.example" }))),
  { success: false, error: "invalid_origin" });

// Docs same-origin editor iframe selection capture and apply.
const frameEvents = [];
const frameRange = {
  commonAncestorContainer: null, collapsed: false,
  toString() { return "helo"; }, cloneRange() { return frameRange; },
  deleteContents() {}, insertNode() {}
};
const frameEditable = {
  nodeType: 1, tagName: "DIV", isConnected: true,
  closest(selector) {
    return selector.indexOf("contenteditable") >= 0 ? frameEditable : null;
  },
  focus() {}, dispatchEvent(event) { frameEvents.push(event); }
};
frameRange.commonAncestorContainer = frameEditable;
const frameSelection = {
  rangeCount: 1, isCollapsed: false, getRangeAt() { return frameRange; },
  removeAllRanges() {}, addRange() {}
};
const frameCalls = [];
const frameDoc = {
  activeElement: frameEditable, body: {},
  defaultView: {
    getSelection: () => frameSelection,
    InputEvent: class InputEvent {
      constructor(type, init) { this.type = type; Object.assign(this, init || {}); }
    }
  },
  createTextNode(text) { return { textContent: text }; },
  execCommand(command, ui, value) { frameCalls.push([command, ui, value]); return true; },
  addEventListener() {}, removeEventListener() {}
};
frameEditable.ownerDocument = frameDoc;
const iframeElement = { tagName: "IFRAME", contentDocument: frameDoc };
const frameContext = loadOffice({
  location: {
    href: "https://docs.google.com/document/d/frame-doc/edit",
    pathname: "/document/d/frame-doc/edit", searchParams: new URLSearchParams("")
  },
  navigator: { language: "en" },
  document: {
    activeElement: iframeElement, getElementById: () => null,
    querySelectorAll: () => [iframeElement]
  },
  window: { getSelection: () => ({ rangeCount: 0, isCollapsed: true }) },
  InputEvent: class InputEvent {
    constructor(type, init) { this.type = type; Object.assign(this, init || {}); }
  }
}, true);
const frameCaptured = frameContext.GBOfficePage.capture();
assert.strictEqual(frameCaptured.context.text, "helo");
assert.strictEqual(frameCaptured.context.editable, true);
assert.strictEqual(frameCaptured.context.docId, "frame-doc");
assert.strictEqual(frameCaptured.target.kind, "range");
assert.strictEqual(frameContext.GBOfficePage.apply(frameCaptured.target, "hello"), true);
assert.deepStrictEqual(frameCalls[0], ["insertText", false, "hello"]);
assert.strictEqual(frameEvents.length, 1);

// User activation: transient userActivation API or a recent trusted gesture.
const activeController = loadOffice({
  navigator: { userActivation: { isActive: true } },
  document: { addEventListener() {}, removeEventListener() {} }
}).GBOfficeShortcuts.create({});
assert.strictEqual(activeController.hasUserActivation(), true);
let gestureListener = null;
const gestureContext = loadOffice({
  navigator: {},
  document: { addEventListener() {}, removeEventListener() {} }
});
const gestureController = gestureContext.GBOfficeShortcuts.create({});
assert.strictEqual(gestureController.hasUserActivation(), false);
const fakeWindow = {
  addEventListener(type, fn) { if (type === "keydown") gestureListener = fn; },
  removeEventListener() {}
};
assert.strictEqual(gestureController.attach(gestureContext.document, fakeWindow), true);
assert.ok(gestureListener, "gesture listener installed");
gestureListener({ isTrusted: true });
assert.strictEqual(gestureController.hasUserActivation(), true);
gestureListener({ isTrusted: false });
gestureController.destroy();
assert.strictEqual(gestureController.hasUserActivation(), false);

// Source-level privacy/security contracts across all office scripts.
const officeFiles = fs.readdirSync(path.join(ROOT, "botplugin/office"))
  .filter((name) => name.endsWith(".js"))
  .map((name) => "botplugin/office/" + name);
const officeSources = officeFiles.map(read).join("\n");
assert.ok(!/navigator\.clipboard\.readText|clipboard\.read\s*\(/.test(officeSources),
  "office scripts never use the clipboard read API");
assert.ok(!/console\.(log|info|warn|error)\s*\(/.test(officeSources),
  "office scripts do not log content or credentials");
assert.ok(!/postMessage\([^)]*,\s*["']\*["']/.test(officeSources),
  "bridge never posts to a wildcard origin");
assert.match(read("botplugin/office/03_boot.js"), /event\.origin !== location\.origin/);
assert.match(read("botplugin/office/03_boot.js"), /navigator\.clipboard\.writeText/);

// README/options tell the truth about the shortcut layer and remaining fallback.
const readme = read("botplugin/README.md");
assert.match(readme, /Clipboard\/keyboard shortcut layer/);
assert.match(readme, /native paste completes normally/i);
assert.match(readme, /No clipboard read API/);
assert.match(readme, /Deferred —/);
const optionsHtml = read("botplugin/options.html").replace(/\s+/g, " ");
assert.match(optionsHtml, /Google Docs, Sheets and Slides and General Bots suite docs, sheets and slides/);
assert.match(optionsHtml, /Native Ctrl\/Cmd\+C, V, X, A, Z\/Shift\+Z\/Y, S and F shortcuts stay untouched/);
assert.match(optionsHtml, /Right-click Grammar and Translate context-menu actions work on selections/);
assert.match(optionsHtml, /clipboard content is never read automatically/i);
assert.match(optionsHtml, /allowlisted General Bots hosts/);
assert.match(optionsHtml, /Custom General Bots origins outside this allowlist are not injected automatically/);
const sheetHtml = read("botui/ui/suite/sheet/sheet.html");
assert.ok(sheetHtml.indexOf("05a_clipboard_helpers.js") >= 0);
assert.ok(sheetHtml.indexOf("05a_clipboard_helpers.js") < sheetHtml.indexOf("05_clipboard.js"));
const officeReadme = read("botplugin/README.md");
assert.match(officeReadme, /Suite host allowlist and custom origins/);
assert.match(officeReadme, /first-class suite helper/);

console.log("issue 4800 BotPlugin office clipboard shortcuts: PASS");
