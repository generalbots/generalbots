#!/usr/bin/env node
"use strict";

/*
 * #3675 — shared toolbar actions keep one name, tooltip and shortcut.
 *
 * The catalogue in js/command-registry.js is the only place that says what a
 * common action is called. This test proves that Docs, Slides, Sheet and Mail
 * consume the same `command-*` entries, that a locale switch renames the
 * control without changing the action or its shortcut, that late-mounted
 * toolbars are decorated, and that an app-specific command stays app-specific.
 * Every label, tooltip and legacy key must exist in all ten catalogues.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3675_shared_command_names_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const REGISTRY = path.join(SUITE, "js", "command-registry.js");
const COMMAND = path.join(SUITE, "js", "toolbar-command.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const APPS = {
  docs: [path.join(SUITE, "docs", "docs.html")],
  slides: [path.join(SUITE, "slides", "slides.html")],
  sheet: [path.join(SUITE, "sheet", "sheet.html")],
  mail: [
    path.join(SUITE, "mail", "partials", "05_compose_toolbar.html"),
    path.join(SUITE, "mail", "mail-templates.js"),
  ],
};
const LEGACY = ["mail-command-bold", "mail-command-italic", "mail-command-underline"];

let passed = 0;
let failed = 0;
function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + name);
  } catch (error) {
    failed += 1;
    console.error("FAIL " + name + " — " + (error && error.message ? error.message : error));
  }
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function localeKeys(locale) {
  const dir = path.join(ROOT, "botlib", "locales", locale);
  const keys = new Set();
  for (const file of fs.readdirSync(dir)) {
    if (!file.endsWith(".ftl")) continue;
    const text = fs.readFileSync(path.join(dir, file), "utf8");
    for (const match of text.matchAll(/^([a-z0-9-]+)\s*=/gm)) keys.add(match[1]);
  }
  return keys;
}

function attrsOf(tag) {
  const attrs = {};
  for (const match of tag.matchAll(/([a-z0-9-]+)="([^"]*)"/g)) attrs[match[1]] = match[2];
  return attrs;
}

function commandTags(text) {
  const tags = [];
  for (const match of text.matchAll(/<button\b[^>]*>/g)) {
    const attrs = attrsOf(match[0]);
    if (attrs["data-gb-command"]) tags.push(attrs);
  }
  return tags;
}

function element(tag, attrs) {
  const values = Object.assign({}, attrs);
  return {
    tagName: String(tag).toUpperCase(),
    nodeType: 1,
    disabled: false,
    checked: false,
    focus() { this.focused = true; },
    getAttribute(name) {
      const key = String(name).toLowerCase();
      return Object.prototype.hasOwnProperty.call(values, key) ? values[key] : null;
    },
    setAttribute(name, value) { values[String(name).toLowerCase()] = String(value); },
    removeAttribute(name) { delete values[String(name).toLowerCase()]; },
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(values, String(name).toLowerCase()); },
    get attributes() { return values; }
  };
}

function bootRegistry(locale) {
  const state = { locale: locale };
  const strings = {
    en: {
      "command-bold": "Bold", "command-italic": "Italic", "docs-overflow-more": "More commands",
      "docs-command-page-break": "Insert page break"
    },
    "pt-BR": {
      "command-bold": "Negrito", "command-italic": "Itálico", "docs-overflow-more": "Mais comandos",
      "docs-command-page-break": "Inserir quebra de página"
    }
  };
  const documentListeners = {};
  const windowListeners = {};
  const bold = element("button", {
    id: "fmtBold", "data-gb-command": "docs.bold",
    "data-i18n-title": "command-bold", "data-i18n-aria-label": "command-bold",
    "aria-keyshortcuts": "Control+B"
  });
  const late = element("button", {
    "data-gb-command": "docs.italic", "aria-label": "Italic",
    "data-i18n-aria-label": "command-italic"
  });
  const menu = {
    hidden: true,
    __tbBtn: element("button", { "aria-label": "More commands", title: "More commands" }),
    __tbOptions: { moreKey: "docs-overflow-more", moreFallback: "More commands" }
  };
  const document = {
    readyState: "loading",
    activeElement: null,
    documentElement: { dataset: {} },
    body: { contains() { return true; } },
    createElement(tag) { return element(tag, {}); },
    addEventListener(type, listener) { (documentListeners[type] || (documentListeners[type] = [])).push(listener); },
    dispatchEvent(event) {
      if (!event.target) event.target = document;
      (documentListeners[event.type] || []).slice().forEach((listener) => listener.call(document, event));
      return true;
    },
    querySelectorAll(selector) {
      if (selector === "[data-gb-command]") return [bold, late];
      if (selector === ".toolbar-overflow-menu") return [menu];
      return [];
    },
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
  };
  menu.setAttribute = function (name, value) { this[name] = String(value); };
  menu.getAttribute = function (name) {
    return Object.prototype.hasOwnProperty.call(this, name) ? String(this[name]) : null;
  };
  const window = {
    document: document,
    innerWidth: 1280,
    console,
    gbT(key, fallback) {
      const table = strings[state.locale] || {};
      return Object.prototype.hasOwnProperty.call(table, key) ? table[key] : (fallback || "");
    },
    gbLogError() {},
    addEventListener(type, listener) { (windowListeners[type] || (windowListeners[type] = [])).push(listener); },
    dispatchEvent(event) {
      (windowListeners[event.type] || []).slice().forEach((listener) => listener.call(window, event));
      return true;
    },
    setTimeout() { return 0; },
    GBToolbarOverflow: { closeAll() { menu.hidden = true; } }
  };
  window.window = window;
  window.globalThis = window;
  vm.createContext(window);
  vm.runInContext(fs.readFileSync(REGISTRY, "utf8"), window, { filename: "js/command-registry.js" });
  // The registry binds boot() on DOMContentLoaded while the page is loading.
  (documentListeners.DOMContentLoaded || []).forEach((listener) => listener());
  return { registry: window.GBCommands, bold, late, menu, state, windowListeners };
}

const env = bootRegistry("en");
const commands = env.registry;
const entries = commands.commands;
const shared = commands.shared;
const sharedNames = Object.keys(shared);

test("one shared definition per common action", function () {
  assert.ok(sharedNames.length >= 15, "shared actions: " + sharedNames.length);
  for (const name of sharedNames) {
    const first = entries["docs." + name];
    assert.ok(first, "docs." + name + " is registered");
    for (const app of shared[name].apps) {
      if (app === "docs") continue;
      const entry = entries[app + "." + name];
      assert.ok(entry, app + "." + name + " is registered");
      assert.strictEqual(entry.labelKey, first.labelKey, name + " label drifts in " + app);
      assert.strictEqual(entry.fallback, first.fallback, name + " fallback drifts in " + app);
      assert.strictEqual(entry.tooltip, first.tooltip, name + " tooltip drifts in " + app);
      assert.strictEqual(entry.shortcut, first.shortcut, name + " shortcut drifts in " + app);
    }
  }
});

test("Mail uses the shared formatting names and keeps legacy keys", function () {
  for (const name of ["bold", "italic", "underline"]) {
    const mail = entries["mail." + name];
    const docs = entries["docs." + name];
    assert.ok(mail && docs, "mail." + name + " and docs." + name + " exist");
    assert.strictEqual(mail.labelKey, "command-" + name, "mail." + name + " uses " + mail.labelKey);
    assert.strictEqual(mail.labelKey, docs.labelKey, "mail." + name + " matches docs");
    assert.strictEqual(mail.tooltip, docs.tooltip, "mail." + name + " tooltip matches docs");
    assert.strictEqual(mail.shortcut, docs.shortcut, "mail." + name + " shortcut matches docs");
    assert.strictEqual(mail.fallback, docs.fallback, "mail." + name + " fallback matches docs");
  }
});

test("an intentionally app-specific command stays out of the shared set", function () {
  // Negative fixture: a page break means something in Docs and nothing in Sheet.
  const pageBreak = entries["docs.page-break"];
  assert.ok(pageBreak, "docs.page-break exists");
  assert.strictEqual(pageBreak.labelKey, "docs-command-page-break");
  assert.strictEqual(pageBreak.shortcut, "Control+Enter");
  assert.ok(!entries["sheet.page-break"], "Sheet has no page break");
  assert.ok(!entries["slides.page-break"], "Slides has no page break");
  assert.ok(!shared["page-break"], "page-break is not a common action");

  // Mail keeps its own wording where the action differs from Docs.
  const template = entries["mail.insert-template"];
  assert.ok(template, "mail.insert-template exists");
  assert.strictEqual(template.labelKey, "mail-command-insert-template");
  assert.notStrictEqual(template.labelKey, "command-insert-template");
});

test("decorate pairs one accessible name with its shortcut", function () {
  assert.strictEqual(env.bold.getAttribute("aria-label"), "Bold");
  assert.strictEqual(env.bold.getAttribute("title"), "Bold (Ctrl+B)");
  assert.strictEqual(env.bold.getAttribute("aria-keyshortcuts"), "Control+B");
  assert.strictEqual(env.bold.getAttribute("data-i18n-aria-label"), "command-bold");
  assert.strictEqual(env.bold.getAttribute("data-i18n-title"), "command-bold");
  assert.strictEqual(env.bold.getAttribute("data-gb-command"), "docs.bold");
});

test("late-mounted toolbars are decorated when they appear", function () {
  assert.strictEqual(env.late.getAttribute("aria-label"), "Italic");
  assert.strictEqual(env.late.getAttribute("title"), "Italic (Ctrl+I)");
  assert.strictEqual(env.late.getAttribute("aria-keyshortcuts"), "Control+I");
});

test("a locale switch renames the control and keeps the action paired", function () {
  env.state.locale = "pt-BR";
  env.windowListeners.localeChanged.forEach((listener) => listener({ type: "localeChanged" }));
  assert.strictEqual(env.bold.getAttribute("aria-label"), "Negrito");
  assert.strictEqual(env.bold.getAttribute("title"), "Negrito (Ctrl+B)");
  assert.strictEqual(env.bold.getAttribute("aria-keyshortcuts"), "Control+B");
  assert.strictEqual(env.bold.getAttribute("data-gb-command"), "docs.bold");
  assert.strictEqual(env.late.getAttribute("aria-label"), "Itálico", "late node follows the locale");
});

test("the overflow chevron and its menu follow the locale", function () {
  env.menu.hidden = false;
  env.state.locale = "pt-BR";
  env.windowListeners["i18n:localeChanged"].forEach((listener) => listener({ type: "i18n:localeChanged" }));
  assert.strictEqual(env.menu.__tbBtn.getAttribute("aria-label"), "Mais comandos");
  assert.strictEqual(env.menu.__tbBtn.getAttribute("title"), "Mais comandos");
  assert.strictEqual(env.menu.getAttribute("aria-label"), "Mais comandos");
  assert.strictEqual(env.menu.hidden, true, "an open menu is closed before it re-renders");
  assert.strictEqual(env.menu.__tbBtn.focused, true, "focus returns to the chevron");
});

test("overflow metadata keeps the translated name and the action together", function () {
  const sandbox = {
    window: { gbT: (key, fallback) => (key === "command-bold" ? "Negrito" : fallback) },
    console
  };
  sandbox.window.window = sandbox.window;
  sandbox.window.console = console;
  vm.createContext(sandbox.window);
  vm.runInContext(fs.readFileSync(COMMAND, "utf8"), sandbox.window, { filename: "js/toolbar-command.js" });
  const meta = sandbox.window.GBToolbarCommands.metaOf(
    element("button", {
      id: "fmtBold", "data-gb-command": "docs.bold",
      "data-i18n-aria-label": "command-bold", "aria-keyshortcuts": "Control+B"
    }),
    0,
    {}
  );
  assert.strictEqual(meta.id, "docs.bold");
  assert.strictEqual(meta.label, "Negrito");
  assert.strictEqual(meta.shortcut, "Control+B");
});

test("every registered label and tooltip exists in all ten catalogues", function () {
  for (const id of Object.keys(entries)) {
    const entry = entries[id];
    for (const locale of LOCALES) {
      const keys = localeKeys(locale);
      assert.ok(keys.has(entry.labelKey), locale + " is missing " + entry.labelKey + " (" + id + ")");
      assert.ok(keys.has(entry.tooltipKey), locale + " is missing " + entry.tooltipKey + " (" + id + ")");
    }
  }
  for (const locale of LOCALES) {
    const keys = localeKeys(locale);
    for (const key of LEGACY) {
      assert.ok(keys.has(key), locale + " dropped the backwards-compatible " + key);
    }
  }
});

test("markup uses the catalogue keys and truthful shortcuts in every app", function () {
  for (const [app, files] of Object.entries(APPS)) {
    for (const file of files) {
      const relative = path.relative(SUITE, file);
      const tags = commandTags(fs.readFileSync(file, "utf8"));
      assert.ok(tags.length > 0, relative + " marks toolbar commands");
      for (const attrs of tags) {
        const id = attrs["data-gb-command"];
        const entry = commands.command(id);
        assert.ok(entry, relative + " references a registered command: " + id);
        assert.strictEqual(id.split(".")[0], app, relative + " uses its own prefix: " + id);
        if (!entry.labelKey.startsWith("command-")) continue;
        assert.strictEqual(attrs["data-i18n-title"], entry.tooltipKey,
          relative + " " + id + " titles from " + entry.tooltipKey);
        assert.strictEqual(attrs["data-i18n-aria-label"], entry.labelKey,
          relative + " " + id + " names from " + entry.labelKey);
        assert.strictEqual(attrs["aria-keyshortcuts"] || "", entry.shortcut,
          relative + " " + id + " advertises " + (entry.shortcut || "no shortcut"));
        assert.ok(!attrs.title, relative + " " + id + " has no hardcoded title");
        assert.ok(!attrs["aria-label"], relative + " " + id + " has no hardcoded aria-label");
      }
      for (const bad of ["paper", "goals", "campaign"]) {
        assert.ok(!new RegExp(bad + "-(bold|italic|underline|toggle-sidebar)").test(
          fs.readFileSync(file, "utf8")), relative + " borrows " + bad + " keys");
      }
    }
  }
});

test("long translations wrap without moving the icon", function () {
  const css = readSuite("css/toolbar-overflow.css");
  assert.ok(/\.tb-overflow-label\s*\{[^}]*overflow-wrap:\s*anywhere;/.test(css),
    "the label wraps instead of clipping");
  assert.ok(/\.tb-overflow-icon\s*\{[^}]*width:\s*16px;[^}]*min-width:\s*16px;/.test(css),
    "the icon keeps a fixed 16px gutter");
  const sheet = readSuite("sheet/css/01_toolbar.css");
  assert.ok(/\.toolbar-overflow-menu\s*\{[^}]*max-width:\s*min\(320px,\s*90vw\)/.test(sheet),
    "the menu caps its width on narrow windows");
  const overflow = readSuite("js/toolbar-overflow.js");
  assert.ok(/tb-overflow-shortcut[\s\S]{0,200}aria-hidden/.test(overflow),
    "the visible shortcut is hidden from the accessible name");
});

test("shared modules stay local and below the file-size cap", function () {
  [REGISTRY, COMMAND].forEach(function (file) {
    const source = fs.readFileSync(file, "utf8");
    assert.ok(!/https?:\/\//.test(source), file + " must not load a CDN");
    assert.ok(source.split(/\r?\n/).length < 450, file + " stays below 450 lines");
  });
});

if (failed) {
  console.error("FAILED " + failed + " of " + (passed + failed));
  process.exit(1);
}
console.log("PASSED " + passed + " / " + passed);
