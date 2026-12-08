"use strict";
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const dir = path.join(__dirname, "..", "ui", "suite", "assistant");
const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
const context = { window: {}, console };
context.window.GBAssistantLocales = {};
vm.createContext(context);
for (const locale of locales) {
  const file = path.join(dir, "i18n", `${locale}.js`);
  if (!fs.existsSync(file)) throw new Error(`missing assistant catalog: ${locale}`);
  vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: file });
}
const source = context.window.GBAssistantLocales.en;
if (!source || Object.keys(source).length < 300) throw new Error("English assistant catalog is incomplete");
for (const locale of locales) {
  const catalog = context.window.GBAssistantLocales[locale];
  const missing = Object.keys(source).filter((key) => !catalog || !(key in catalog));
  if (missing.length) throw new Error(`${locale} missing ${missing.join(", ")}`);
}
console.log(`assistant_locale_parity: ${locales.length} catalogs, ${Object.keys(source).length} keys`);
