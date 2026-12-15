#!/usr/bin/env node
"use strict";

// Exercise the shipped resolver and its UI adapter with deterministic link callbacks.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const KEY = "gb-appearance";

function noLayout() {
  throw new Error("Theme boot and swaps must not read layout or use a timer");
}

function boot(accent = "mica") {
  const links = [];
  const attrs = new Map();
  const storage = new Map([[KEY, JSON.stringify({ version: 1, scheme: "dark", accent })]]);
  const changes = [];
  const events = [];
  const toasts = [];
  const translations = [];
  const focus = { id: "composer" };
  const scroll = { scrollTop: 48, scrollLeft: 7 };
  let writes = 0;
  let documentWrites = 0;

  function createLink() {
    let id = "";
    return {
      dataset: {},
      get id() { return id; },
      set id(value) {
        if (value === "theme-css") {
          const other = links.find((item) => item !== this && item.id === "theme-css");
          assert.equal(other, undefined, "only one active theme link at a time");
        }
        id = value;
      },
      remove() {
        const index = links.indexOf(this);
        if (index !== -1) links.splice(index, 1);
      },
    };
  }

  const root = {
    style: {},
    setAttribute(name, value) { attrs.set(name, value); },
    getBoundingClientRect: noLayout,
    get offsetHeight() { return noLayout(); },
    get offsetWidth() { return noLayout(); },
  };
  const document = {
    currentScript: { hasAttribute: (name) => name === "data-suite-appearance" },
    documentElement: root,
    activeElement: focus,
    scrollingElement: scroll,
    head: { appendChild: (link) => links.push(link) },
    createElement(tag) {
      assert.equal(tag, "link");
      return createLink();
    },
    getElementById(id) { return links.find((link) => link.id === id); },
    querySelectorAll(selector) {
      assert.equal(selector, "iframe");
      return [];
    },
    addEventListener() {},
    write(html) {
      documentWrites++;
      const tag = html.match(/^<link rel="stylesheet" id="theme-css" data-gb-theme-id="([^"]+)" href="([^"]+)">$/);
      assert.ok(tag, "boot inserts a parser-blocking stylesheet for the saved accent");
      const link = createLink();
      link.id = "theme-css";
      link.dataset.gbThemeId = tag[1];
      link.href = tag[2];
      links.push(link);
    },
  };
  const sandbox = {
    document,
    location: { pathname: "/default" },
    localStorage: {
      getItem: (key) => storage.get(key) ?? null,
      setItem(key, value) {
        writes++;
        storage.set(key, value);
      },
    },
    matchMedia: () => ({ matches: false, addEventListener() {} }),
    addEventListener() {},
    scrollTo: noLayout,
    dispatchEvent(event) {
      events.push(event.type);
      if (event.type !== "gb:themechange") return;
      changes.push(event.detail.themeId);
      assert.equal(attrs.get("data-theme"), event.detail.themeId);
      assert.equal(attrs.get("data-color-scheme"), event.detail.resolvedScheme);
      assert.equal(root.style.colorScheme, event.detail.resolvedScheme);
      const active = document.getElementById("theme-css");
      if (active) {
        assert.equal(active.dataset.gbThemeId, event.detail.themeId);
        assert.equal(active.media, "all");
      }
      assert.ok(links.length <= 1, "the old link is detached before announcement");
    },
    CustomEvent: class {
      constructor(type, { detail } = {}) { Object.assign(this, { type, detail }); }
    },
    gbT(key, fallback, params) {
      translations.push(key);
      return params ? fallback.replace("{theme}", params.theme) : fallback;
    },
    GBToasts: { show: (...args) => toasts.push(args) },
    getComputedStyle: noLayout,
    setTimeout: noLayout,
    requestAnimationFrame: noLayout,
  };
  sandbox.window = sandbox.parent = sandbox;
  vm.createContext(sandbox);
  for (const file of ["identity/theme.js", "js/theme-manager.js"]) {
    vm.runInContext(fs.readFileSync(path.join(SUITE, file), "utf8"), sandbox, { filename: file });
  }
  sandbox.GBThemeState.boot();
  const bootDocumentWrites = documentWrites;

  return {
    api: sandbox.ThemeManager,
    state: () => sandbox.GBThemeState,
    links, changes, toasts, translations, events,
    writes: () => writes,
    documentWrites: () => documentWrites,
    saved: () => JSON.parse(storage.get(KEY)),
    active: () => document.getElementById("theme-css"),
    still() {
      assert.equal(document.activeElement, focus, "theme work never moves focus");
      assert.equal(document.scrollingElement.scrollTop, 48, "theme work never scrolls the document");
      assert.equal(document.scrollingElement.scrollLeft, 7, "theme work never pans the document");
      assert.equal(documentWrites, bootDocumentWrites, "switches never write the document again");
      assert.ok(!events.includes("gb-theme-changed"),
        "no legacy duplicate announcement: " + events.join(","));
      assert.ok(events.every((type) => type === "gb:themechange" || type === "gb:appearance-saved"),
        "only canonical events leave the resolver: " + events.join(","));
      assert.equal(events.filter((type) => type === "gb:themechange").length, changes.length,
        "every change is announced once");
    },
    staged(id) {
      const link = links.find((item) => item.dataset.gbThemeId === id && item.id !== "theme-css");
      assert.ok(link, id + " has a staged sheet");
      assert.equal(link.media, "not all", "the staged sheet is inert");
      return link;
    },
    visible(id, scheme) {
      assert.equal(attrs.get("data-theme"), id);
      assert.equal(attrs.get("data-color-scheme"), scheme);
      assert.equal(root.style.colorScheme, scheme);
      assert.equal(this.api.current(), id);
      assert.equal(this.api.currentScheme(), scheme);
    },
  };
}

async function success() {
  const run = boot();
  const old = run.active();
  assert.equal(old.dataset.gbThemeId, "mica");
  const attempt = run.api.set({ scheme: "light", accent: "nord" });
  const staged = run.staged("nord");
  assert.deepEqual(run.links, [old, staged]);
  run.visible("mica", "dark");
  assert.equal(run.saved().accent, "mica");
  assert.equal(run.writes(), 0);
  assert.deepEqual(run.changes, []);
  run.still();

  staged.onload();
  run.visible("nord", "light");
  assert.equal(run.active(), staged);
  assert.deepEqual(run.links, [staged]);
  assert.deepEqual(run.changes, ["nord"]);
  assert.equal(await attempt, true);
  assert.equal(run.saved().accent, "nord");
  assert.equal(run.saved().scheme, "light");
  assert.equal(run.writes(), 1);
  assert.equal(run.documentWrites(), 1, "a successful switch never rewrites the document");
  assert.deepEqual(run.toasts, []);
  run.still();
}

async function failure(initialAccent) {
  const run = boot(initialAccent);
  const old = run.active();
  const attempt = run.api.set({ scheme: "light", accent: "aurora" });
  const rejected = run.staged("aurora");
  rejected.onerror();

  assert.equal(await attempt, false);
  run.visible(initialAccent, "dark");
  assert.equal(run.active(), old);
  assert.deepEqual(run.links, old ? [old] : []);
  assert.equal(run.saved().accent, initialAccent);
  assert.equal(run.saved().scheme, "dark");
  assert.equal(run.api.get().accent, initialAccent);
  assert.equal(run.writes(), 0);
  assert.deepEqual(run.changes, []);
  assert.equal(run.toasts.length, 1, "a failed sheet is announced exactly once");
  const [title, body, kind, options] = run.toasts[0];
  assert.deepEqual([title, body, kind], [
    "Theme not changed",
    'The theme "Aurora" could not be loaded. The previous theme was kept.',
    "error",
  ]);
  assert.equal(typeof options.retry, "function", "failure offers an accessible retry");
  assert.ok(run.translations.includes("theme-load-failed-title"));
  assert.ok(run.translations.includes("theme-load-failed-body"));
  run.still();

  const retry = options.retry();
  run.staged("aurora").onload();
  assert.equal(await retry, true);
  run.visible("aurora", "light");
  assert.equal(run.writes(), 1);
  assert.equal(run.toasts.length, 1, "the retry never re-announces the old failure");
  assert.deepEqual(run.changes, ["aurora"]);
  run.still();
}

async function superseded() {
  const run = boot();
  const old = run.active();
  const first = run.api.loadTheme("nord");
  const a = run.staged("nord");
  const second = run.api.loadTheme("aurora");
  const b = run.staged("aurora");
  const latest = run.api.loadTheme("carbon");
  const c = run.staged("carbon");
  assert.deepEqual(run.links, [old, c]);
  a.onload();
  a.onerror();
  b.onload();
  b.onerror();
  assert.equal(await first, null);
  assert.equal(await second, null);
  run.visible("mica", "dark");
  assert.equal(run.writes(), 0);
  assert.deepEqual(run.changes, []);
  assert.deepEqual(run.toasts, []);
  run.still();

  c.onload();
  assert.equal(await latest, true);
  b.onerror();
  a.onload();
  run.visible("carbon", "light");
  assert.deepEqual(run.links, [c]);
  assert.deepEqual(run.changes, ["carbon"]);
  assert.equal(run.writes(), 1);
  assert.deepEqual(run.toasts, []);
  run.still();
}

async function nordWinsAndMicaRollsBack() {
  const run = boot("carbon");
  const carbon = run.active();
  const original = run.saved();
  const paper = run.api.set({ scheme: "light", accent: "paper" });
  const late = run.staged("paper");
  const nord = run.api.set({ scheme: "dark", accent: "nord" });
  const winner = run.staged("nord");
  assert.deepEqual(run.links, [carbon, winner]);
  run.visible("carbon", "dark");
  assert.deepEqual(run.saved(), original);
  assert.equal(run.writes(), 0);
  run.still();

  winner.onload();
  assert.equal(await nord, true);
  late.onload();
  assert.equal(await paper, null);
  const committed = run.saved();
  assert.deepEqual(committed, { version: 1, scheme: "dark", accent: "nord", custom: null });
  assert.deepEqual(run.links, [winner]);
  assert.equal(run.writes(), 1);
  run.visible("nord", "dark");

  const mica = run.api.set({ scheme: "light", accent: "mica" });
  const failed = run.staged("mica");
  assert.deepEqual(run.links, [winner, failed]);
  failed.onerror();
  assert.equal(await mica, false);
  assert.deepEqual(run.saved(), committed);
  assert.equal(run.api.get().accent, "nord");
  assert.equal(run.active(), winner);
  assert.deepEqual(run.links, [winner]);
  assert.equal(winner.media, "all");
  assert.equal(run.writes(), 1);
  assert.deepEqual(run.changes, ["nord"]);
  run.visible("nord", "dark");
  run.still();
}

async function reselectActive() {
  const run = boot();
  const old = run.active();
  const abandoned = run.api.loadTheme("nord");
  const staged = run.staged("nord");
  assert.equal(await run.api.set({ scheme: "dark", accent: "mica" }), true);
  assert.equal(await abandoned, null);
  staged.onload();
  staged.onerror();
  run.visible("mica", "dark");
  assert.deepEqual(run.links, [old]);
  assert.deepEqual(run.changes, []);
  assert.deepEqual(run.toasts, []);
  assert.equal(run.saved().accent, "mica");
  run.still();
}

async function newestFailsThenRetryAndCancel() {
  const run = boot("mica");
  const old = run.active();
  const first = run.api.loadTheme("nord");
  const a = run.staged("nord");
  const second = run.api.loadTheme("aurora");
  const b = run.staged("aurora");
  const latest = run.api.set({ scheme: "light", accent: "carbon" });
  const c = run.staged("carbon");
  assert.deepEqual(run.links, [old, c], "only the newest candidate is staged");
  run.still();

  c.onerror();
  assert.equal(await latest, false);
  a.onload();
  b.onload();
  a.onerror();
  b.onerror();
  assert.equal(await first, null, "a superseded choice never commits");
  assert.equal(await second, null, "a superseded choice never commits");
  run.visible("mica", "dark");
  assert.deepEqual(run.links, [old], "the failed candidate leaves no orphan CSS");
  assert.equal(run.saved().accent, "mica");
  assert.equal(run.writes(), 0);
  assert.deepEqual(run.changes, []);
  assert.equal(run.toasts.length, 1);
  assert.equal(typeof run.toasts[0][3].retry, "function");
  run.still();

  const retry = run.toasts[0][3].retry();
  const retried = run.staged("carbon");
  retried.onload();
  assert.equal(await retry, true);
  run.visible("carbon", "light");
  assert.deepEqual(run.links, [retried]);
  assert.deepEqual(run.changes, ["carbon"]);
  assert.equal(run.writes(), 1);
  assert.equal(run.toasts.length, 1);
  run.still();

  const preview = run.state().preview({ scheme: "dark", accent: "paper" });
  const paper = run.staged("paper");
  assert.deepEqual(run.links, [retried, paper]);
  const cancelled = run.state().cancel();
  assert.equal(await cancelled, true);
  assert.equal(await preview, null, "a cancelled preview never commits");
  assert.deepEqual(run.links, [retried], "cancelling a preview leaves the committed sheet");
  run.visible("carbon", "light");
  assert.equal(run.saved().accent, "carbon");
  assert.equal(run.saved().scheme, "light");
  assert.equal(run.writes(), 1, "cancelling a preview never persists");
  assert.deepEqual(run.changes, ["carbon"]);
  run.still();
}

function localizedErrors() {
  for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, "ui-settings.ftl"), "utf8");
    assert.match(catalog, /^theme-load-failed-title\s*=/m, locale);
    assert.match(catalog, /^theme-load-failed-body\s*=/m, locale);
    assert.match(catalog, /^theme-updated\s*=\s*\S/m, locale);
  }
}

async function main() {
  localizedErrors();
  await success();
  await failure("mica");
  await failure("default");
  await superseded();
  await reselectActive();
  await nordWinsAndMicaRollsBack();
  await newestFailsThenRetryAndCancel();
  console.log("issue #3657 theme atomic switch — PASS");
  process.exitCode = 0;
}

// A resolver that leaves a stylesheet promise pending must fail CI.
process.exitCode = 1;
main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
