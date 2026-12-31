#!/usr/bin/env node
"use strict";

/*
 * #4798/#4800 — BotPlugin extension packaging, static manifest/locale smoke
 * and hygiene verification. No browser required.
 *
 * Run: node scripts/tests/issue_4798_4800_botplugin_packaging_offline.js
 */

const assert = require("assert");
const childProcess = require("child_process");
const crypto = require("crypto");
const fs = require("fs");
const os = require("os");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../..");
const EXT = path.join(ROOT, "botplugin");
const BUILD_SCRIPT = path.join(ROOT, "scripts", "build-botplugin.sh");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));
const readExt = (rel) => fs.readFileSync(path.join(EXT, rel), "utf8");
const manifest = JSON.parse(read("botplugin/manifest.json"));

function fail(message) {
  throw new Error(message);
}

function walkFiles(dir, base) {
  const root = base || dir;
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkFiles(full, root));
    else if (entry.isFile()) out.push(path.relative(root, full).split(path.sep).join("/"));
  }
  return out.sort();
}

function copyTree(src, dst) {
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const from = path.join(src, entry.name);
    const to = path.join(dst, entry.name);
    if (entry.isDirectory()) copyTree(from, to);
    else if (entry.isFile()) {
      fs.copyFileSync(from, to);
      fs.chmodSync(to, fs.statSync(from).mode);
    }
  }
}

function sha256(file) {
  return crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function runBuild(args, options) {
  return childProcess.spawnSync("bash", [BUILD_SCRIPT, ...args], Object.assign({
    cwd: ROOT,
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024
  }, options || {}));
}

function runZip(args, options) {
  const result = childProcess.spawnSync("unzip", args, Object.assign({
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024
  }, options || {}));
  if (result.status !== 0) {
    fail("unzip " + args.join(" ") + " failed: " + result.stderr);
  }
  return result.stdout;
}

/* 1. Manifest MV3, permissions, host allowlist and referenced files. */
assert.strictEqual(manifest.manifest_version, 3, "MV3 manifest");
assert.match(manifest.name, /General Bots/);
assert.match(manifest.version, /^\d+\.\d+\.\d+$/);
assert.ok(manifest.description && manifest.description.trim());
assert.strictEqual(manifest.background.service_worker, "background.js");
assert.strictEqual(manifest.action.default_popup, "popup.html");
assert.strictEqual(manifest.options_page, "options.html");
assert.ok(Array.isArray(manifest.permissions));
assert.ok(manifest.permissions.includes("contextMenus"), "contextMenus permission for context menu actions");
assert.strictEqual(manifest.default_locale, "en", "manifest declares default_locale for chrome.i18n");
assert.ok(!manifest.permissions.includes("clipboardRead"), "no clipboardRead permission");
assert.ok(!manifest.permissions.includes("clipboardWrite"), "no clipboardWrite permission");
const allowedPermissions = new Set([
  "storage", "tabs", "activeTab", "notifications", "identity", "contextMenus",
  "scripting", "webNavigation"
]);
for (const permission of manifest.permissions) {
  assert.ok(allowedPermissions.has(permission), "manifest permission is allowlisted: " + permission);
}
assert.ok(manifest.permissions.includes("scripting"), "scripting permission for MAIN-world injection");
assert.ok(manifest.permissions.includes("webNavigation"), "webNavigation permission for suite navigation injection");
assert.ok(Array.isArray(manifest.host_permissions) && manifest.host_permissions.length > 0);
const broad = ["<all_urls>", "*://*/*", "http://*/*", "https://*/*"];
for (const pattern of manifest.host_permissions) {
  assert.ok(!broad.includes(pattern), "host permission is not broad: " + pattern);
  assert.match(pattern, /^(https?):\/\/[^/\s]+\/\S*$/);
}
for (const host of [
  "https://docs.google.com/document/*",
  "https://docs.google.com/spreadsheets/*",
  "https://docs.google.com/presentation/*",
  "https://*.generalbots.org/*",
  "http://localhost/suite/*",
  "http://127.0.0.1/api/*"
]) {
  assert.ok(manifest.host_permissions.includes(host), "host_permissions keeps " + host);
}

// Verify content-script matches are covered by a host permission pattern.
function splitPattern(pattern) {
  const match = /^(https?):\/\/([^/]+)(\/.*)$/.exec(pattern);
  if (!match) fail("invalid match pattern: " + pattern);
  return { scheme: match[1], host: match[2], path: match[3] };
}
function hostCovers(permissionHost, matchHost) {
  if (permissionHost === matchHost) return true;
  if (permissionHost.startsWith("*.")) {
    const base = permissionHost.slice(2);
    return matchHost === base || matchHost.endsWith("." + base) ||
      matchHost === permissionHost || matchHost.endsWith("." + permissionHost.slice(2));
  }
  return false;
}
function permissionCovers(matchPattern, permissionPattern) {
  const m = splitPattern(matchPattern);
  const p = splitPattern(permissionPattern);
  if (m.scheme !== p.scheme) return false;
  if (!hostCovers(p.host, m.host)) return false;
  if (p.path === "/*") return true;
  const prefix = p.path.split("*")[0];
  return m.path.startsWith(prefix);
}
function validateManifestReferences(dir, value) {
  const refs = [];
  const add = (item) => {
    if (Array.isArray(item)) item.forEach(add);
    else if (typeof item === "string" && item) refs.push(item);
  };
  add(value.background && value.background.service_worker);
  add(value.background && value.background.scripts);
  add(value.action && value.action.default_popup);
  add(value.action && value.action.default_icon);
  add(value.options_page);
  add(value.icons ? Object.values(value.icons) : []);
  for (const entry of value.content_scripts || []) {
    add(entry.js);
    add(entry.css);
  }
  for (const entry of value.web_accessible_resources || []) add(entry.resources);
  for (const ref of refs) {
    if (ref.includes("*")) {
      const fullDir = path.join(dir, path.dirname(ref));
      const base = path.basename(ref);
      const prefix = base.split("*")[0];
      const suffix = base.split("*").slice(1).join("*");
      const entries = fs.existsSync(fullDir) ? fs.readdirSync(fullDir) : [];
      assert.ok(entries.some((name) => name.startsWith(prefix) && name.endsWith(suffix)),
        "glob matches file: " + ref);
    } else {
      assert.ok(fs.existsSync(path.join(dir, ref)), "referenced file exists: " + ref);
    }
  }
}
validateManifestReferences(EXT, manifest);

// Icons are real PNGs with expected dimensions.
for (const [size, rel] of Object.entries(manifest.icons)) {
  const data = fs.readFileSync(path.join(EXT, rel));
  assert.strictEqual(data.slice(0, 8).toString("hex"), "89504e470d0a1a0a", "PNG signature " + rel);
  assert.strictEqual(data.readUInt32BE(16), Number(size), "PNG width " + rel);
  assert.strictEqual(data.readUInt32BE(20), Number(size), "PNG height " + rel);
}

/* 2. Content script load order and MAIN-world suite provider. */
const contentScripts = manifest.content_scripts;
const whatsapp = contentScripts.find((entry) =>
  Array.isArray(entry.matches) && entry.matches.includes("https://web.whatsapp.com/*"));
assert.ok(whatsapp, "WhatsApp content script present");
for (const file of whatsapp.js) assert.ok(exists("botplugin/" + file), "WhatsApp script exists: " + file);

const officeEntry = contentScripts.find((entry) =>
  Array.isArray(entry.js) && entry.js.includes("office/00_core.js") && entry.world !== "MAIN");
assert.ok(officeEntry, "isolated office content script present");
assert.ok(!officeEntry.world || officeEntry.world === "ISOLATED",
  "office assistant content script runs in the isolated world");
const officeOrder = [
  "office/00_i18n.js",
  "office/00_office_i18n.js",
  "office/00_shortcuts_i18n.js",
  "office/00_core.js",
  "office/00_selection.js",
  "office/00_suite_transport.js",
  "office/01_ui.js",
  "office/02_context.js",
  "office/02_shortcuts.js",
  "office/03_boot.js"
];
let previous = -1;
for (const file of officeOrder) {
  const index = officeEntry.js.indexOf(file);
  assert.ok(index > previous, "office script load order includes " + file);
  assert.ok(exists("botplugin/" + file), "office script exists: " + file);
  previous = index;
}
assert.ok(!officeEntry.js.includes("office/00_suite_provider.js"),
  "MAIN-world provider is not injected into the isolated content script");
for (const target of [
  "https://docs.google.com/document/*",
  "https://docs.google.com/spreadsheets/*",
  "https://docs.google.com/presentation/*",
  "https://sheets.google.com/*",
  "https://slides.google.com/*",
  "https://*.generalbots.com/suite/docs/*",
  "https://*.generalbots.org/suite/sheet/*",
  "http://localhost/suite/slides/*",
  "http://127.0.0.1/suite/sheet/*"
]) {
  assert.ok(officeEntry.matches.includes(target), "office content script matches " + target);
}

const mainEntry = contentScripts.find((entry) => entry.world === "MAIN");
assert.ok(mainEntry, "MAIN-world suite provider content script present");
assert.strictEqual(mainEntry.run_at, "document_start",
  "MAIN-world provider is declared at document_start");
assert.deepStrictEqual(mainEntry.js, [
  "office/00_core.js",
  "office/00_selection.js",
  "office/00_suite_provider.js"
], "MAIN-world provider load order");
const mainProvider = readExt("office/00_suite_provider.js");
for (const pattern of [/GB_OFFICE_CONTEXT_REQUEST/, /GB_OFFICE_CONTEXT_RESPONSE/,
  /event\.origin !== location\.origin/, /event\.source !== global/,
  /core\.isSuiteUrl\(location\.href\)/, /core\.sanitizeSuiteContext/,
  /__gbOfficeSuiteProviderInstalled/, /GB_OFFICE_PROVIDER_READY/]) {
  assert.match(mainProvider, pattern, "MAIN-world provider validates requests/context and is idempotent");
}
const officeBackgroundSource = readExt("office/background.js");
for (const pattern of [
  /chrome\.scripting\.executeScript/,
  /world:\s*"MAIN"/,
  /SUITE_PROVIDER_FILES/,
  /webNavigation\.onCommitted/,
  /installSuiteProviderInjection/,
  /X-CSRF-Token/,
  /gbOfficeGetCsrfToken/,
  /csrf_validation_failed/
]) {
  assert.match(officeBackgroundSource, pattern,
    "background injects MAIN provider and forwards CSRF for suite requests");
}
assert.ok(exists("botplugin/office/00_suite_transport.js"),
  "suite transport helper exists for CSRF and on-demand provider injection");
for (const pattern of [/chrome\.runtime\.sendMessage/, /readCsrfToken/,
  /csrf_token=/, /officeEnsureProvider/]) {
  assert.match(readExt("office/00_suite_transport.js"), pattern,
    "content transport reads CSRF token and requests provider injection");
}
assert.match(readExt("office/03_boot.js"), /gbOfficeGetCsrfToken/,
  "content script answers background CSRF token requests");
for (const pattern of mainEntry.matches) {
  assert.ok(/suite\/(sheet|slides)\//.test(pattern), "MAIN provider is scoped to suite Sheets/Slides: " + pattern);
  assert.ok(manifest.host_permissions.some((permission) => permissionCovers(pattern, permission)),
    "MAIN provider match covered by host permissions: " + pattern);
}
for (const entry of contentScripts) {
  for (const pattern of entry.matches) {
    assert.ok(!broad.includes(pattern), "content script match is not broad: " + pattern);
    assert.ok(manifest.host_permissions.some((permission) => permissionCovers(pattern, permission)),
      "content script match covered by host_permissions: " + pattern);
  }
}

/* 2b. Extension-native _locales catalogs and context-menu i18n keys. */
const LOCALE_FOLDERS = {
  en: "en", it: "it", ru: "ru", "pt-BR": "pt_BR", es: "es",
  fr: "fr", de: "de", ja: "ja", ko: "ko", "zh-CN": "zh_CN"
};
const expectedFolders = LOCALES.map((locale) => LOCALE_FOLDERS[locale]);
const actualFolders = fs.readdirSync(path.join(EXT, "_locales"), { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort();
assert.deepStrictEqual(actualFolders, expectedFolders.slice().sort(),
  "_locales folders cover the 10 extension locales");
const extensionCatalogs = {};
for (const folder of expectedFolders) {
  const messages = JSON.parse(readExt("_locales/" + folder + "/messages.json"));
  assert.ok(messages && typeof messages === "object" && !Array.isArray(messages),
    "extension locale catalog is an object: " + folder);
  extensionCatalogs[folder] = messages;
}
const extensionKeys = Object.keys(extensionCatalogs.en).sort();
assert.ok(extensionKeys.length >= 15, "extension locale catalog has keys");
for (const folder of expectedFolders) {
  const messages = extensionCatalogs[folder];
  assert.deepStrictEqual(Object.keys(messages).sort(), extensionKeys,
    "extension locale key parity for " + folder);
  for (const key of extensionKeys) {
    const entry = messages[key];
    assert.ok(entry && typeof entry === "object" && typeof entry.message === "string",
      folder + ":" + key + " has a message string");
    assert.ok(entry.message.trim(), folder + ":" + key + " message is not blank");
  }
}
for (const key of [
  "contextMenuCorrectGrammar", "contextMenuTranslate",
  "contextMenuTranslateUnsupported", "officeTargetLanguageEnglish",
  "officeTargetLanguageChinese", "officePopupLabel", "officePopupHint"
]) {
  assert.ok(extensionKeys.includes(key), "extension locale catalog includes " + key);
}
for (const folder of expectedFolders) {
  if (folder === "en") continue;
  assert.notStrictEqual(extensionCatalogs[folder].contextMenuTranslate.message,
    extensionCatalogs.en.contextMenuTranslate.message,
    folder + " localizes contextMenuTranslate");
}
const backgroundSource = read("botplugin/background.js");
for (const match of backgroundSource.matchAll(/i18nMessage\("([^"]+)"/g)) {
  assert.ok(extensionKeys.includes(match[1]),
    "background.js i18n key exists in _locales: " + match[1]);
}
assert.match(backgroundSource, /title:\s*i18nMessage\("contextMenuCorrectGrammar"/);
assert.match(backgroundSource, /title:\s*i18nMessage\("contextMenuTranslate"/);
assert.match(backgroundSource, /i18nMessage\(\s*"contextMenuTranslateUnsupported"/);
function runBackgroundContextMenus(getMessage) {
  const menus = [];
  const chromeStub = {
    runtime: {
      onInstalled: { addListener() {} },
      onMessage: { addListener() {} }
    },
    tabs: { onUpdated: { addListener() {} }, query: async () => [], sendMessage: async () => ({}) },
    contextMenus: {
      removeAll(callback) { callback(); },
      create(entry) { menus.push(entry); },
      onClicked: { addListener() {} }
    },
    storage: { sync: { get: async (defaults) => defaults || {}, set: async () => {} } },
    notifications: { create() {} },
    alarms: { create() {}, onAlarm: { addListener() {} } },
    i18n: { getMessage }
  };
  const context = vm.createContext({
    chrome: chromeStub, console: { log() {} }, setTimeout, clearTimeout, globalThis: null
  });
  context.globalThis = context;
  for (const file of ["botplugin/office/00_core.js", "botplugin/office/background.js", "botplugin/background.js"]) {
    vm.runInContext(read(file), context, { filename: file });
  }
  context.registerOfficeContextMenus();
  return menus;
}
const localizedMenus = runBackgroundContextMenus((key) => ({
  contextMenuCorrectGrammar: "Correggi", contextMenuTranslate: "Traduci"
}[key] || ""));
assert.deepStrictEqual(localizedMenus.map((entry) => entry.id),
  ["gb-correct-grammar", "gb-translate"], "context menus register grammar and translate");
assert.deepStrictEqual(localizedMenus.map((entry) => entry.title),
  ["Correggi", "Traduci"], "context-menu titles come from chrome.i18n.getMessage");
const fallbackMenus = runBackgroundContextMenus(() => "");
assert.deepStrictEqual(fallbackMenus.map((entry) => entry.title),
  ["Correct Grammar with AI", "Translate with AI"], "context-menu titles keep English fallback");

/* 3. Options/popup pages, localization and accessibility contracts. */
function scriptSources(relative) {
  const html = read(relative);
  return Array.from(html.matchAll(/<script\s+[^>]*\bsrc="([^"]+)"/gi), (match) => match[1]);
}
for (const page of ["botplugin/options.html", "botplugin/popup.html"]) {
  const html = read(page);
  assert.match(html, /<html[^>]*\blang="en"/i, page + " declares lang");
  assert.match(html, /<meta\s+charset="UTF-8"/i, page + " declares charset");
  assert.match(html, /<meta\s+name="viewport"/i, page + " declares viewport");
  for (const match of html.matchAll(/<(?:script|link)\s+[^>]*\b(?:src|href)="([^"]+)"/gi)) {
    assert.ok(!/^(?:https?:)?\/\//i.test(match[1]), page + " loads no remote script/style: " + match[1]);
    assert.ok(html.includes("data-office-i18n"), page + " has localized office controls");
  }
  const scripts = scriptSources(page);
  const baseAt = scripts.indexOf("office/00_i18n.js");
  const extraAt = scripts.indexOf("office/00_office_i18n.js");
  assert.ok(baseAt >= 0 && extraAt > baseAt, page + " loads office locale base then merged catalogs");
}
const optionsScripts = scriptSources("botplugin/options.html");
assert.ok(optionsScripts.indexOf("office/00_office_i18n.js") <
  optionsScripts.indexOf("options/01_tabs_settings.js"), "options localizer loads after office catalogs");
const popupScripts = scriptSources("botplugin/popup.html");
assert.ok(popupScripts.indexOf("office/00_office_i18n.js") <
  popupScripts.indexOf("popup.js"), "popup localizer loads after office catalogs");
assert.match(readExt("options/01_tabs_settings.js"), /data-office-i18n/);
assert.match(readExt("popup.js"), /data-office-i18n/);

// Catalog parity across all 10 extension locales (base + office + shortcuts).
const i18nContext = vm.createContext({});
i18nContext.globalThis = i18nContext;
for (const file of [
  "office/00_i18n.js",
  "office/00_office_i18n.js",
  "office/00_shortcuts_i18n.js"
]) {
  vm.runInContext(read("botplugin/" + file), i18nContext, { filename: file });
}
const i18n = i18nContext.GBOfficeI18n;
assert.ok(i18n && i18n.CATALOGS);
assert.deepStrictEqual(Array.from(i18n.LOCALES), LOCALES, "10 extension locales");
const keys = Object.keys(i18n.CATALOGS.en).sort();
assert.ok(keys.length > 50, "locale catalog has office keys");
for (const locale of LOCALES) {
  const catalog = i18n.CATALOGS[locale];
  assert.ok(catalog, "catalog exists for " + locale);
  assert.deepStrictEqual(Object.keys(catalog).sort(), keys, "locale key parity for " + locale);
  for (const key of keys) {
    assert.strictEqual(typeof catalog[key], "string", locale + ":" + key + " is a string");
    assert.ok(catalog[key].trim(), locale + ":" + key + " is not blank");
  }
}
for (const key of [
  "office-status-auth-required", "office-status-selection-unreadable",
  "office-status-apply-non-undoable", "office-status-cut",
  "office-status-pasted", "office-status-paste-failed",
  "office-status-shortcut-unavailable", "office-options-title",
  "office-options-auth-note", "office-popup-label", "office-popup-hint"
]) {
  assert.ok(keys.includes(key), "catalog includes " + key);
}
// Every office UI key referenced as a literal exists in every catalog.
for (const file of fs.readdirSync(path.join(EXT, "office"))) {
  if (!file.endsWith(".js") || file.includes("i18n")) continue;
  const source = readExt("office/" + file);
  for (const match of source.matchAll(/"(office-[a-z0-9-]+)"/g)) {
    const key = match[1];
    if (key.endsWith("-")) continue;
    assert.ok(keys.includes(key), file + " references catalog key " + key);
  }
}
for (const page of ["options.html", "popup.html"]) {
  const html = readExt(page);
  const used = Array.from(html.matchAll(/data-office-i18n="([^"]+)"/g), (match) => match[1]);
  assert.ok(used.length > 0, page + " has data-office-i18n keys");
  for (const key of used) assert.ok(keys.includes(key), page + " locale key exists: " + key);
  const extensionUsed = Array.from(html.matchAll(/data-i18n="([^"]+)"/g), (match) => match[1]);
  assert.ok(extensionUsed.length > 0, page + " has _locales data-i18n keys");
  for (const key of extensionUsed) {
    assert.ok(extensionKeys.includes(key), page + " extension locale key exists: " + key);
  }
}

// Accessibility: office controls are labelled and status regions are live.
function hasId(html, id) {
  return new RegExp('\\bid="' + id + '"').test(html);
}
for (const page of ["botplugin/options.html", "botplugin/popup.html"]) {
  const html = read(page);
  const checkboxes = Array.from(html.matchAll(
    /<input\b[^>]*\bid="(office-[a-z-]+-enabled)"[^>]*>/g));
  for (const match of checkboxes) {
    const id = match[1];
    assert.match(match[0], /aria-labelledby="([^"]+)"/, id + " has aria-labelledby");
    const labelId = /aria-labelledby="([^"]+)"/.exec(match[0])[1];
    assert.ok(hasId(html, labelId), id + " references existing label " + labelId);
    const labelMatch = new RegExp(
      '<[^>]*\\bid="' + labelId + '"[^>]*>').exec(html);
    assert.ok(labelMatch && /data-office-i18n=/.test(labelMatch[0]),
      id + " label is localized");
  }
}
const optionsHtml = read("botplugin/options.html");
assert.match(optionsHtml, /<label[^>]*\bfor="office-target-language"[^>]*data-office-i18n=/,
  "target language select has a localized label");
assert.ok(hasId(optionsHtml, "office-target-language"));
const targetLanguageSelect = /<select[^>]*\bid="office-target-language"[^>]*>([\s\S]*?)<\/select>/.exec(optionsHtml);
assert.ok(targetLanguageSelect, "options has the office target language select");
const targetLanguageOptions = Array.from(
  targetLanguageSelect[1].matchAll(/<option\b[^>]*>/g), (match) => match[0]);
assert.strictEqual(targetLanguageOptions.length, 10, "target language select has 10 options");
for (const optionTag of targetLanguageOptions) {
  assert.match(optionTag, /\bdata-i18n="officeTargetLanguage[A-Za-z]+"/,
    "target language option label is localized: " + optionTag);
}
assert.match(optionsHtml, /id="llm-router-status"[^>]*role="status"[^>]*aria-live="polite"/);
const popupHtml = read("botplugin/popup.html");
assert.match(popupHtml, /id="status-bar"[^>]*role="status"[^>]*aria-live="polite"/);
assert.match(popupHtml, /id="office-assistant-label"[^>]*data-i18n="officePopupLabel"/,
  "popup office label uses chrome.i18n locale key");
assert.match(popupHtml, /\bdata-i18n="officePopupHint"/,
  "popup office hint uses chrome.i18n locale key");
assert.match(readExt("options/01_tabs_settings.js"), /chrome\.i18n\.getMessage/,
  "options localizer uses chrome.i18n.getMessage");
assert.match(readExt("popup.js"), /chrome\.i18n\.getMessage/,
  "popup localizer uses chrome.i18n.getMessage");
const officeUi = readExt("office/01_ui.js");
assert.match(officeUi, /role:\s*"status"/);
assert.match(officeUi, /"aria-live":\s*"polite"/);
assert.match(officeUi, /"aria-label":\s*t\("office-result-title"\)/);
assert.match(officeUi, /launcher\.setAttribute\("aria-label",\s*t\("office-launcher"\)\)/);

/* 4. Privacy/hygiene source checks. */
for (const file of walkFiles(EXT)) {
  if (!/\.(js|html|json)$/.test(file)) continue;
  const source = fs.readFileSync(path.join(EXT, file), "utf8");
  assert.ok(!/navigator\.clipboard\.read(?:Text)?\b/.test(source), file + " never reads the clipboard API");
  assert.ok(!/document\.execCommand\(\s*["']paste["']/.test(source), file + " never invokes paste command");
  if (file === "manifest.json") continue;
  assert.ok(!/clipboardRead/.test(source), file + " does not request clipboardRead");
}
for (const file of fs.readdirSync(path.join(EXT, "office"))) {
  if (!file.endsWith(".js")) continue;
  assert.ok(!/\bconsole\./.test(readExt("office/" + file)), "office/" + file + " does not log");
}
for (const file of ["options/01_tabs_settings.js", "options/02_actions_boot.js", "options/03_llm_router.js", "popup.js"]) {
  assert.ok(!/\bconsole\./.test(readExt(file)), file + " does not log");
}
for (const file of walkFiles(EXT).filter((item) => /\.js$/.test(item))) {
  const source = fs.readFileSync(path.join(EXT, file), "utf8");
  for (const line of source.split(/\r?\n/)) {
    if (!/\bconsole\.(?:log|info|warn|error|debug)\s*\(/.test(line)) continue;
    const withoutLiterals = line
      .replace(/(["'`])(?:\\.|(?!\1).)*\1/g, '""');
    assert.ok(!/\b(authToken|token|secret|password|credential|clipboardData|selectionText)\b/i.test(withoutLiterals) &&
      !/\.(text|context|payload)\b/.test(withoutLiterals),
      file + " does not log secrets/clipboard/selection: " + line.trim());
  }
}
assert.match(readExt("office/03_boot.js"), /navigator\.clipboard\.writeText\(lastResult\)/,
  "clipboard write is explicit result-copy only");

/* 5. Deterministic offline packaging script and archive smoke. */
const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "botplugin-packaging-"));
try {
  const outA = path.join(tmpRoot, "out-a");
  const outB = path.join(tmpRoot, "out-b");
  const buildA = runBuild(["--out", outA]);
  assert.strictEqual(buildA.status, 0, "build A failed:\n" + buildA.stdout + "\n" + buildA.stderr);
  const buildB = runBuild(["--out", outB]);
  assert.strictEqual(buildB.status, 0, "build B failed:\n" + buildB.stdout + "\n" + buildB.stderr);
  for (const name of [
    "general-bots-botplugin-firefox.xpi",
    "general-bots-botplugin-brave.zip",
    "SHA256SUMS"
  ]) {
    assert.ok(fs.existsSync(path.join(outA, name)), "build produced " + name);
    assert.ok(fs.statSync(path.join(outA, name)).size > 0, name + " is non-empty");
    assert.strictEqual(sha256(path.join(outA, name)), sha256(path.join(outB, name)),
      name + " is deterministic across builds");
  }
  const sumsCheck = childProcess.spawnSync("sha256sum", ["-c", "SHA256SUMS"], {
    cwd: outA, encoding: "utf8"
  });
  assert.strictEqual(sumsCheck.status, 0, "SHA256SUMS verifies: " + sumsCheck.stderr);

  const expectedFiles = walkFiles(EXT).filter((file) => file !== "README.md");
  const firefoxArchive = path.join(outA, "general-bots-botplugin-firefox.xpi");
  const braveArchive = path.join(outA, "general-bots-botplugin-brave.zip");
  for (const [label, archive] of [["Firefox", firefoxArchive], ["Brave", braveArchive]]) {
    const entries = runZip(["-Z1", archive]).trim().split("\n").filter(Boolean);
    assert.deepStrictEqual(entries, expectedFiles,
      label + " archive file list is sorted and complete");
    assert.ok(!entries.includes("README.md"), label + " archive excludes README.md");
    for (const folder of expectedFolders) {
      assert.ok(entries.includes("_locales/" + folder + "/messages.json"),
        label + " archive includes _locales/" + folder + "/messages.json");
    }
    for (const entry of entries) {
      assert.ok(!entry.startsWith("/") && !entry.split("/").includes(".."),
        label + " entry is relative: " + entry);
    }
    const packagedManifest = JSON.parse(runZip(["-p", archive, "manifest.json"]));
    assert.strictEqual(packagedManifest.manifest_version, 3, label + " package is MV3");
    assert.strictEqual(packagedManifest.default_locale, "en", label + " package has default_locale");
    assert.ok(!(packagedManifest.permissions || []).includes("clipboardRead"));
    assert.ok(!(packagedManifest.permissions || []).includes("clipboardWrite"));
    assert.ok(!(packagedManifest.host_permissions || []).includes("<all_urls>"));
    assert.deepStrictEqual(packagedManifest.permissions, manifest.permissions);
    assert.deepStrictEqual(packagedManifest.content_scripts, manifest.content_scripts,
      label + " preserves content scripts/MAIN-world provider");
    assert.strictEqual(runZip(["-p", archive, "_locales/fr/messages.json"]),
      readExt("_locales/fr/messages.json"), label + " ships the source _locales catalogs");
    assert.ok(runZip(["-p", archive, "background.js"]).includes('typeof importScripts === "function"'));
  }

  const braveManifest = JSON.parse(runZip(["-p", braveArchive, "manifest.json"]));
  assert.deepStrictEqual(braveManifest, manifest, "Brave manifest matches source manifest");
  const firefoxManifest = JSON.parse(runZip(["-p", firefoxArchive, "manifest.json"]));
  assert.strictEqual(firefoxManifest.manifest_version, 3);
  assert.strictEqual(firefoxManifest.default_locale, "en");
  assert.strictEqual(firefoxManifest.background.service_worker, undefined);
  assert.deepStrictEqual(firefoxManifest.background.scripts, [
    "free-providers.js",
    "llm-router.js",
    "office/00_core.js",
    "office/background.js",
    "background.js"
  ], "Firefox background classic script load order");
  assert.deepStrictEqual(firefoxManifest.browser_specific_settings, {
    gecko: {
      id: "general-bots-botplugin@generalbots.org",
      strict_min_version: "115.0"
    }
  });
  assert.deepStrictEqual(firefoxManifest.permissions, manifest.permissions);
  assert.deepStrictEqual(firefoxManifest.host_permissions, manifest.host_permissions);
  assert.deepStrictEqual(firefoxManifest.content_scripts, manifest.content_scripts);
  assert.strictEqual(firefoxManifest.options_page, manifest.options_page);
  assert.deepStrictEqual(firefoxManifest.action, manifest.action);
  assert.deepStrictEqual(firefoxManifest.icons, manifest.icons);

  // Negative controls prove the build/validation script rejects tampering.
  function tamperedBuild(name, mutate, expectedError) {
    const root = path.join(tmpRoot, "tamper-" + name);
    copyTree(EXT, path.join(root, "botplugin"));
    fs.mkdirSync(path.join(root, "scripts"), { recursive: true });
    fs.copyFileSync(BUILD_SCRIPT, path.join(root, "scripts", "build-botplugin.sh"));
    mutate(root);
    const result = childProcess.spawnSync("bash", [
      path.join(root, "scripts", "build-botplugin.sh"),
      "--out", path.join(root, "dist")
    ], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
    assert.notStrictEqual(result.status, 0, "tampered build must fail: " + name);
    assert.ok((result.stderr + result.stdout).includes(expectedError),
      "tampered build " + name + " reports '" + expectedError + "':\n" +
      result.stderr + result.stdout);
  }
  tamperedBuild("missing-file", (root) => {
    fs.rmSync(path.join(root, "botplugin", "office", "00_suite_provider.js"));
  }, "manifest references missing file");
  tamperedBuild("invalid-json", (root) => {
    fs.writeFileSync(path.join(root, "botplugin", "manifest.json"), "{");
  }, "invalid botplugin/manifest.json");
  tamperedBuild("locale-parity", (root) => {
    const localeFile = path.join(root, "botplugin", "office", "00_office_i18n.js");
    const lines = fs.readFileSync(localeFile, "utf8").split("\n");
    const index = lines.findIndex((line) => line.includes('"office-popup-label"'));
    assert.ok(index >= 0);
    lines.splice(index, 1);
    fs.writeFileSync(localeFile, lines.join("\n"));
  }, "locale key parity mismatch");
  tamperedBuild("clipboard-read", (root) => {
    const manifestPath = path.join(root, "botplugin", "manifest.json");
    const value = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    value.permissions.push("clipboardRead");
    fs.writeFileSync(manifestPath, JSON.stringify(value, null, 2) + "\n");
  }, "forbidden permission: clipboardRead");
  tamperedBuild("clipboard-write", (root) => {
    const manifestPath = path.join(root, "botplugin", "manifest.json");
    const value = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    value.permissions.push("clipboardWrite");
    fs.writeFileSync(manifestPath, JSON.stringify(value, null, 2) + "\n");
  }, "forbidden permission: clipboardWrite");
  tamperedBuild("all-urls", (root) => {
    const manifestPath = path.join(root, "botplugin", "manifest.json");
    const value = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    value.host_permissions.push("<all_urls>");
    fs.writeFileSync(manifestPath, JSON.stringify(value, null, 2) + "\n");
  }, "broad host permission: <all_urls>");
  tamperedBuild("missing-default-locale", (root) => {
    const manifestPath = path.join(root, "botplugin", "manifest.json");
    const value = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    delete value.default_locale;
    fs.writeFileSync(manifestPath, JSON.stringify(value, null, 2) + "\n");
  }, "manifest default_locale");
  tamperedBuild("extension-locale-parity", (root) => {
    const messagesPath = path.join(root, "botplugin", "_locales", "fr", "messages.json");
    const value = JSON.parse(fs.readFileSync(messagesPath, "utf8"));
    delete value.contextMenuTranslate;
    fs.writeFileSync(messagesPath, JSON.stringify(value, null, 2) + "\n");
  }, "extension locale key parity mismatch");
  tamperedBuild("extension-locale-blank", (root) => {
    const messagesPath = path.join(root, "botplugin", "_locales", "de", "messages.json");
    const value = JSON.parse(fs.readFileSync(messagesPath, "utf8"));
    value.contextMenuCorrectGrammar.message = "   ";
    fs.writeFileSync(messagesPath, JSON.stringify(value, null, 2) + "\n");
  }, "blank extension locale string");
  tamperedBuild("js-syntax", (root) => {
    const js = path.join(root, "botplugin", "office", "01_ui.js");
    fs.writeFileSync(js, fs.readFileSync(js, "utf8") + "\nfunction (\n");
  }, "JavaScript syntax error");

  console.log("BotPlugin packaging/static smoke PASS: " +
    expectedFiles.length + " files, " + LOCALES.length + " locales, deterministic archives, 10 negative controls");
} finally {
  fs.rmSync(tmpRoot, { recursive: true, force: true });
}
