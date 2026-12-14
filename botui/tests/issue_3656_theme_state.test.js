#!/usr/bin/env node
"use strict";

/*
 * #3656 — one theme-state resolution across the desktop and assistant shells.
 *
 * The stored value is "system" or a named theme id. Scheme and accent are
 * separate: `dark` is the dark legacy alias for the carbon accent (dark
 * scheme), while the named `carbon` accent paints on paper (light scheme).
 * `ThemeManager.current()` returns the actual named id, never "light"/"dark".
 *
 * Run: node botui/tests/issue_3656_theme_state.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const IDENTITY = path.join(SUITE, "identity/theme.js");
const MANAGER = path.join(SUITE, "js/theme-manager.js");
const DESKTOP = path.join(SUITE, "desktop.html");
const ASSISTANT = path.join(SUITE, "assistant/assistant.html");

let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return true;
  }
  failures.push(label);
  return false;
}
function equal(actual, expected, label) {
  check(actual === expected, label + " :: <" + actual + "> != <" + expected + ">");
}
function has(text, needle, label) {
  check(text.indexOf(needle) !== -1, label + " :: missing <" + needle + ">");
}
function read(file) {
  return fs.readFileSync(file, "utf8");
}
function inlineScripts(html, marker) {
  const out = [];
  const re = /<script(?![^>]*\bsrc=)[^>]*>([\s\S]*?)<\/script>/gi;
  let match = re.exec(html);
  while (match) {
    if (match[1].indexOf(marker) !== -1) out.push(match[1]);
    match = re.exec(html);
  }
  return out;
}
function createElement(tag) {
  return {
    tagName: String(tag).toUpperCase(),
    attributes: {},
    parentNode: null,
    children: [],
    id: undefined,
    rel: undefined,
    href: undefined,
    media: undefined,
    style: { removeProperty() {}, setProperty() {} },
    setAttribute(name, value) { this.attributes[name] = String(value); },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(this.attributes, name)
        ? this.attributes[name]
        : null;
    },
    removeAttribute(name) { delete this.attributes[name]; },
    remove() { if (this.parentNode) this.parentNode.removeChild(this); },
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; },
    removeChild(child) {
      const index = this.children.indexOf(child);
      if (index !== -1) this.children.splice(index, 1);
      child.parentNode = null;
      return child;
    },
  };
}
function createSandbox(options) {
  const opts = options || {};
  const document = {
    documentElement: createElement("html"),
    body: createElement("body"),
    head: createElement("head"),
    createElement: createElement,
    getElementById(id) {
      const all = [document.documentElement, document.head, document.body];
      for (let i = 0; i < all.length; i += 1) {
        if (all[i].id === id) return all[i];
        const child = (all[i].children || []).find((node) => node.id === id);
        if (child) return child;
      }
      return null;
    },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener() {},
  };
  const scheme = {
    snapshots: [],
    sync() {},
    setScheme(value) {
      scheme.snapshots.push(value);
      document.documentElement.setAttribute("data-color-scheme", value);
    },
    watch() {},
    clearInline() {},
    bridge(themeId, themeName, onDone) {
      if (typeof onDone === "function") onDone({ themeId: themeId, themeName: themeName });
    },
  };
  const sandbox = {
    window: null,
    document: document,
    console: { log() {}, warn() {}, error() {} },
    localStorage: {
      store: {},
      getItem(key) {
        return Object.prototype.hasOwnProperty.call(this.store, key) ? this.store[key] : null;
      },
      setItem(key, value) { this.store[key] = String(value); },
      removeItem(key) { delete this.store[key]; },
    },
    location: { pathname: opts.pathname || "/default", search: "" },
    matchMedia() {
      return {
        matches: !!opts.osDark,
        addEventListener() {},
        removeEventListener() {},
        addListener() {},
        removeListener() {},
      };
    },
    CustomEvent: function FakeCustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    gbLog: { debug() {}, warn() {}, error() {} },
    gbT(key, fallback) { return fallback === undefined ? key : fallback; },
    GBToasts: { show() {} },
    GBThemeScheme: scheme,
    events: [],
  };
  sandbox.window = sandbox;
  sandbox.window.addEventListener = function () {};
  sandbox.window.dispatchEvent = function (event) { sandbox.events.push(event); };
  sandbox.window.matchMedia = sandbox.matchMedia;
  if (Object.prototype.hasOwnProperty.call(opts, "stored") && opts.stored !== null) {
    sandbox.localStorage.setItem("gb-theme", opts.stored);
  }
  vm.createContext(sandbox);
  return { sandbox: sandbox, root: document.documentElement, head: document.head, scheme: scheme };
}
function run(context, source, filename) {
  vm.runInContext(source, context.sandbox, { filename: filename });
}
function pendingLink(context) {
  const links = context.head.children.filter((node) => node.getAttribute("data-gb-theme-id"));
  return links.length ? links[links.length - 1] : null;
}
function surface(surfaceName, stored, osDark) {
  const context = createSandbox({ stored: stored, osDark: osDark });
  run(context, read(IDENTITY), "identity/theme.js");
  const html = read(surfaceName === "desktop" ? DESKTOP : ASSISTANT);
  inlineScripts(html, "GBThemeState").forEach((script) => {
    run(context, script, surfaceName + " inline theme");
  });
  return {
    theme: context.root.getAttribute("data-theme"),
    scheme: context.root.getAttribute("data-color-scheme"),
    link: context.sandbox.document.getElementById("theme-css"),
    context: context,
  };
}
function manager(stored, osDark) {
  const context = createSandbox({ stored: stored, osDark: osDark });
  run(context, read(IDENTITY), "identity/theme.js");
  run(context, read(MANAGER), "js/theme-manager.js");
  context.sandbox.ThemeManager.init();
  const link = pendingLink(context);
  if (link && typeof link.onload === "function") link.onload();
  return {
    api: context.sandbox.ThemeManager,
    root: context.root,
    context: context,
  };
}

const cases = [
  { value: "system", osDark: false, pref: "system", theme: "light", scheme: "light" },
  { value: "system", osDark: true, pref: "system", theme: "carbon", scheme: "dark" },
  { value: "light", osDark: false, pref: "light", theme: "light", scheme: "light" },
  { value: "dark", osDark: false, pref: "dark", theme: "carbon", scheme: "dark" },
  { value: "carbon", osDark: false, pref: "carbon", theme: "carbon", scheme: "light" },
  { value: "aurora", osDark: false, pref: "aurora", theme: "aurora", scheme: "light" },
  { value: "default", osDark: false, pref: "default", theme: "default", scheme: "light" },
  { value: null, osDark: false, pref: "default", theme: "default", scheme: "light" },
];

cases.forEach((item) => {
  const label = "value=" + String(item.value) + " osDark=" + item.osDark;
  const desktop = surface("desktop", item.value, item.osDark);
  const assistant = surface("assistant", item.value, item.osDark);

  equal(desktop.theme, item.theme, label + " desktop theme id");
  equal(desktop.scheme, item.scheme, label + " desktop scheme");
  equal(assistant.theme, item.theme, label + " assistant theme id");
  equal(assistant.scheme, item.scheme, label + " assistant scheme");
  equal(assistant.theme, desktop.theme, label + " surfaces agree on theme id");
  equal(assistant.scheme, desktop.scheme, label + " surfaces agree on scheme");

  const expectedLink = item.theme === "default" ? null : item.theme;
  equal(assistant.link ? assistant.link.getAttribute("data-gb-theme-id") : null,
    expectedLink, label + " assistant accent stylesheet");

  const state = assistant.context.sandbox.GBThemeState;
  equal(state.current(), item.theme, label + " resolver current() theme id");
  equal(state.currentScheme(), item.scheme, label + " resolver currentScheme()");
  equal(state.resolve(item.value, item.osDark).accent, item.theme,
    label + " accent is the named theme id");

  const tm = manager(item.value, item.osDark);
  equal(tm.api.current(), item.theme, label + " ThemeManager.current() named id");
  equal(tm.api.currentScheme(), item.scheme, label + " ThemeManager.currentScheme()");
  equal(tm.api.get(), item.pref, label + " stored preference vocabulary");
  equal(tm.root.getAttribute("data-theme"), item.theme, label + " manager data-theme");
  equal(tm.root.getAttribute("data-color-scheme"), item.scheme, label + " manager scheme");
});

/* Scheme and accent are separate: the same carbon accent has two schemes. */
const darkAlias = manager("dark", false);
const carbonAccent = manager("carbon", false);
equal(darkAlias.api.current(), carbonAccent.api.current(),
  "dark alias and carbon share the carbon accent");
equal(darkAlias.api.currentScheme(), "dark", "dark alias keeps the dark scheme");
equal(carbonAccent.api.currentScheme(), "light", "named carbon paints on paper");
check(darkAlias.api.currentScheme() !== carbonAccent.api.currentScheme(),
  "scheme is independent from the accent id");

const managerSource = read(MANAGER);
const identitySource = read(IDENTITY);
const desktopSource = read(DESKTOP);
const assistantSource = read(ASSISTANT);
has(identitySource, "window.GBThemeState = {", "shared resolver is exported");
has(identitySource, "DEFAULT_ID = \"default\"", "missing value resolves to Default");
has(managerSource, "current: () => currentThemeId,",
  "current() returns the actual named theme id");
has(managerSource, "currentScheme: () => currentSchemeId,",
  "currentScheme() exposes the resolved scheme");
has(desktopSource, "/suite/identity/theme.js", "desktop loads the shared resolver");
has(assistantSource, "/suite/identity/theme.js", "assistant loads the shared resolver");
check(inlineScripts(desktopSource, "GBThemeState").length > 0,
  "desktop first paint uses the shared resolver");
check(inlineScripts(assistantSource, "GBThemeState").length > 0,
  "assistant first paint uses the shared resolver");

console.log("issue #3656 theme state — PASS: " + passed + " | FAIL: " + failures.length);
if (failures.length) {
  failures.forEach((failure) => console.error("FAIL: " + failure));
  process.exitCode = 1;
}
