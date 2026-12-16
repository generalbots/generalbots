#!/usr/bin/env node
"use strict";

/* #4151 — exercise the shipped browser translator and Appearance footer with
 * the raw Fluent templates returned by /api/i18n/:locale. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const suite = path.resolve(__dirname, "..");
const localesRoot = path.resolve(suite, "../../../botlib/locales");
const locales = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ko", "ja", "zh-CN"];

function readCatalog(locale) {
  const text = fs.readFileSync(path.join(localesRoot, locale, "settings-preview-find.ftl"), "utf8");
  return Object.fromEntries(Array.from(text.matchAll(/^([\w-]+) = (.+)$/gm),
    ([, key, value]) => [key, value]));
}

async function boot(locale) {
  const document = createDocument();
  const storage = new Map([["gb-locale", locale]]);
  const catalogs = { en: readCatalog("en"), [locale]: readCatalog(locale) };
  const listeners = new Map();
  const baseline = { scheme: "light", accent: "default", custom: null };
  const choice = { ...baseline, accent: "mindfulness" };
  let active = baseline;
  let saved = baseline;
  let refuseSave = false;
  let finishInit;
  const translatorReady = new Promise((resolve) => { finishInit = resolve; });

  const sandbox = {
    document,
    navigator: { language: locale },
    console,
    gbLog: { debug() {} },
    localStorage: {
      getItem(key) { return storage.get(key) ?? null; },
      setItem(key, value) { storage.set(key, value); },
      removeItem(key) { storage.delete(key); },
    },
    productConfig: { version: "4151" },
    async fetch(url) {
      if (url === "/api/i18n/locales") return { ok: true, json: async () => ({ locales }) };
      const catalog = catalogs[url.slice("/api/i18n/".length)];
      return { ok: !!catalog, json: async () => ({ translations: catalog }) };
    },
    MutationObserver: class { observe() { finishInit(); } },
    CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options?.detail; } },
    addEventListener(type, listener) {
      if (!listeners.has(type)) listeners.set(type, []);
      listeners.get(type).push(listener);
    },
    dispatchEvent(event) { (listeners.get(event.type) || []).forEach((listener) => listener(event)); },
    setTimeout() { return 1; },
    clearTimeout() {},
    GBThemeState: {
      state() { return active; },
      saved() { return saved; },
      async preview() {
        active = choice;
        sandbox.dispatchEvent(new sandbox.CustomEvent("gb:themechange"));
        return true;
      },
      commit() {
        if (refuseSave) return false;
        saved = active;
        sandbox.dispatchEvent(new sandbox.CustomEvent("gb:appearance-saved"));
        return true;
      },
      async cancel() {
        active = saved;
        sandbox.dispatchEvent(new sandbox.CustomEvent("gb:themechange"));
        return true;
      },
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  function load(file) {
    vm.runInContext(fs.readFileSync(path.join(suite, file), "utf8"), sandbox, { filename: file });
  }

  const footer = document.createElement("div");
  footer.setAttribute("id", "settings-preview-footer");
  document.body.appendChild(footer);
  function part(name, tag) {
    const node = document.createElement(tag);
    node.setAttribute("id", "settings-preview-" + name);
    return footer.appendChild(node);
  }

  const pending = part("pending", "span");
  pending.setAttribute("data-i18n", "settings-preview-clean");
  pending.setAttribute("role", "status");
  pending.setAttribute("aria-live", "polite");
  const status = part("status", "p");
  part("changed", "span");
  const apply = part("apply", "button");
  const revert = part("revert", "button");
  const cancel = part("cancel", "button");

  load("js/i18n.js");
  load("js/i18n-elements.js");
  let timeout;
  try {
    await Promise.race([
      translatorReady,
      new Promise((_, reject) => {
        timeout = setTimeout(() => reject(new Error("Translator initialization did not finish")), 2000);
      }),
    ]);
  } finally {
    clearTimeout(timeout);
  }
  load("settings/settings-preview.js");

  return {
    sandbox, document, pending, status, apply, revert, cancel, choice,
    failSave(value) { refuseSave = value; },
  };
}

async function main() {
  for (const locale of locales) {
    const app = await boot(locale);
    const { sandbox, document, pending, status, apply, revert, cancel, choice } = app;
    const config = readCatalog(locale);
    const clean = config["settings-preview-clean"];
    const one = config["settings-preview-pending-one"].replace("{ $count }", "1");
    const two = config["settings-preview-pending"].replace("{ $count }", "2");
    assert.equal(pending.textContent, clean, locale + " zero");
    assert.equal(apply.disabled, true);

    await sandbox.GBSettingsPreview.previewTheme(choice);
    assert.equal(pending.textContent, one, locale + " one");
    assert.match(one, /1/);
    assert.doesNotMatch(one, /[{}]/);
    if (locale === "en") assert.equal(one, "1 pending change");
    if (locale === "pt-BR") assert.equal(one, "1 alteração pendente");
    assert.equal(apply.disabled, false);

    document.body.classList.add("compact-mode");
    sandbox.dispatchEvent(new sandbox.CustomEvent("gb-compact-mode-changed"));
    assert.equal(pending.textContent, two, locale + " two");
    sandbox.__gbI18nShared.translatePage();
    assert.equal(pending.textContent, two, locale + " later translation pass");
    assert.match(two, /2/);
    assert.doesNotMatch(two, /[{}]/);
    if (locale === "en") assert.equal(two, "2 pending changes");
    if (locale === "pt-BR") assert.equal(two, "2 alterações pendentes");

    app.failSave(true);
    apply.click();
    assert.equal(pending.textContent, two, locale + " draft after refused save");
    assert.equal(status.dataset.state, "error");
    assert.equal(status.textContent, config["settings-preview-theme-not-ready"]);
    app.failSave(false);
    apply.click();
    assert.equal(pending.textContent, clean, locale + " successful save");
    assert.equal(apply.disabled, true);
    assert.equal(pending.hasAttribute("data-i18n-params"), false);

    document.body.classList.remove("compact-mode");
    sandbox.dispatchEvent(new sandbox.CustomEvent("gb-compact-mode-changed"));
    assert.equal(pending.textContent, one, locale + " second edit");
    revert.click();
    await Promise.resolve();
    assert.equal(pending.textContent, clean, locale + " revert");
    assert.equal(document.body.classList.contains("compact-mode"), true);

    document.body.classList.remove("compact-mode");
    sandbox.dispatchEvent(new sandbox.CustomEvent("gb-compact-mode-changed"));
    cancel.click();
    await Promise.resolve();
    assert.equal(pending.textContent, clean, locale + " cancel");
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
