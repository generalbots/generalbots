"use strict";
/*
 * Assistant shell locale parity (#3293).
 *
 * There are two catalogs, on purpose:
 *
 *   * `botui/ui/suite/assistant/i18n/*.js` — bundled first-paint/offline
 *     dictionaries. Only the four languages with hand-authored translations
 *     ship one; the shell's real chain (modules/01_state.js, A.t) is
 *     bundled(active) -> server(active) -> bundled(en) -> server(en) ->
 *     MINIMAL -> caller fallback.
 *   * `botlib/locales/<locale>/ui-assistant.ftl` — the catalogue every locale
 *     is served from (`GET /api/i18n/<code>`). All ten must exist and carry
 *     the same keys, because a locale without its catalogue would fall back to
 *     English for the shell's own strings.
 *
 * The Language page must offer every locale the API reports, not a hard-coded
 * pair, and persist the choice to `gb-locale`.
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "..", "..");
const assistant = path.join(root, "botui", "ui", "suite", "assistant");
const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
const bundled = ["en", "it", "pt-BR", "ru"];

function fail(message) {
  throw new Error(message);
}

// 1. Every shipped bundle loads and answers at least one key.
const context = { window: {}, console };
context.window.GBAssistantLocales = {};
vm.createContext(context);
for (const locale of bundled) {
  const file = path.join(assistant, "i18n", `${locale}.js`);
  if (!fs.existsSync(file)) fail(`missing bundled assistant catalog: ${locale}`);
  vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
  const dictionary = context.window.GBAssistantLocales[locale];
  if (!dictionary || Object.keys(dictionary).length === 0) fail(`empty bundled catalog: ${locale}`);
}
const english = context.window.GBAssistantLocales.en;
if (Object.keys(english).length < 300) fail("English assistant catalog is incomplete");

// 2. A bundled non-English catalog is a real translation, not an English alias.
for (const locale of bundled) {
  if (locale === "en") continue;
  const same = Object.keys(english).filter(
    (key) => context.window.GBAssistantLocales[locale][key] === english[key]
  );
  if (same.length === Object.keys(english).length) {
    fail(`${locale} is an English alias, not a translation`);
  }
}

// 3. Every locale the shell offers has its own catalogue with the same ids.
function parseFtl(file) {
  const source = fs.readFileSync(file, "utf8");
  const entries = {};
  for (const line of source.split(/\r?\n/)) {
    const match = /^([a-z0-9][a-z0-9-]*)\s*=\s*(.+)$/.exec(line);
    if (match) entries[match[1]] = match[2].trim();
  }
  return entries;
}
const englishFtl = parseFtl(path.join(root, "botlib", "locales", "en", "ui-assistant.ftl"));
const englishIds = Object.keys(englishFtl);
if (englishIds.length < 200) fail(`English ui-assistant catalogue is incomplete (${englishIds.length})`);
for (const locale of locales) {
  const file = path.join(root, "botlib", "locales", locale, "ui-assistant.ftl");
  if (!fs.existsSync(file)) fail(`missing assistant catalogue: ${locale}`);
  const entries = parseFtl(file);
  const missing = englishIds.filter((id) => !(id in entries));
  if (missing.length) fail(`${locale} missing ${missing.slice(0, 6).join(", ")}`);
}

// 4. The Language page reads /api/i18n/locales and persists the choice.
const pages = fs.readFileSync(
  path.join(assistant, "modules", "09e_settings_pages.js"),
  "utf8"
);
if (!pages.includes("/api/i18n/locales")) fail("Language page does not read /api/i18n/locales");
if (!pages.includes('"gb-locale"')) fail("Language page does not persist gb-locale");
if (/\[\s*\[\s*"pt-BR"/.test(pages)) fail("Language page still hard-codes a two-item list");

// 5. Date/number formatting follows the selected locale on the Drive view.
const drive = fs.readFileSync(path.join(assistant, "modules", "06_drive.js"), "utf8");
if (!drive.includes("toLocaleDateString(A.locale")) {
  fail("Drive view does not format dates with the selected locale");
}

console.log(
  `assistant_locale_parity: ${bundled.length} bundles, ${locales.length} catalogues, ${englishIds.length} keys`
);
