#!/usr/bin/env node
"use strict";

/*
 * #3657 — rapid theme changes are atomic and a failed stylesheet keeps the
 * previous theme.
 *
 * Runs the shipped js/theme-manager.js in a tiny fake DOM with a deterministic
 * link loader. The old <link id="theme-css"> and the data-theme attribute must
 * stay untouched while the new sheet is loading (media="not all"), the swap is
 * a single synchronous step, onerror keeps the previous theme and announces the
 * failure through GBToasts/gbT, and stale onload/onerror from A→B→C are ignored.
 *
 * Run: node botui/ui/suite/tests/issue_3657_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const MANAGER = path.join(SUITE, "js/theme-manager.js");
const SOURCE = fs.readFileSync(MANAGER, "utf8");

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
function lacks(text, needle, label) {
  check(text.indexOf(needle) === -1, label + " :: must not contain <" + needle + ">");
}
function between(text, start, end, label) {
  const a = text.indexOf(start);
  if (a === -1) {
    check(false, label + " :: missing start <" + start + ">");
    return "";
  }
  const b = text.indexOf(end, a + start.length);
  if (b === -1) {
    check(false, label + " :: missing end <" + end + ">");
    return "";
  }
  return text.slice(a, b);
}
function section(name, fn) {
  try {
    fn();
  } catch (error) {
    failures.push(name + " threw: " + (error && error.stack ? error.stack : error));
  }
}

function fakeTranslate(key, fallback, params) {
  let text = fallback === null || fallback === undefined ? key : String(fallback);
  if (params && typeof params === "object") {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
    });
  }
  return text;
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
    onload: null,
    onerror: null,
    style: { removeProperty() {} },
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

function collect(node, out) {
  out.push(node);
  (node.children || []).forEach((child) => collect(child, out));
}

function createDom() {
  const document = {
    readyState: "complete",
    documentElement: createElement("html"),
    body: createElement("body"),
    head: createElement("head"),
    createElement: createElement,
    addEventListener() {},
    getElementById(id) {
      const nodes = [];
      collect(document.documentElement, nodes);
      collect(document.head, nodes);
      collect(document.body, nodes);
      for (let i = 0; i < nodes.length; i += 1) {
        if (nodes[i].id === id) return nodes[i];
      }
      return null;
    },
  };
  return document;
}

function boot() {
  const document = createDom();
  const state = {
    events: [],
    toasts: [],
    bridges: [],
    translateCalls: [],
    syncCalls: 0,
    clearCalls: 0,
  };
  const scheme = {
    sync() { state.syncCalls += 1; },
    watch() {},
    clearInline() { state.clearCalls += 1; },
    bridge(themeId, themeName, onDone) {
      state.bridges.push({ id: themeId, name: themeName });
      if (typeof onDone === "function") onDone({ themeId: themeId, themeName: themeName });
    },
  };
  const gbT = function (key, fallback, params) {
    state.translateCalls.push({ key: key, fallback: fallback, params: params });
    return fakeTranslate(key, fallback, params);
  };
  const sandbox = {
    window: null,
    document: document,
    console: console,
    localStorage: {
      store: {},
      getItem(key) { return Object.prototype.hasOwnProperty.call(this.store, key) ? this.store[key] : null; },
      setItem(key, value) { this.store[key] = String(value); },
      removeItem(key) { delete this.store[key]; },
    },
    matchMedia() { return { matches: false, addEventListener() {}, removeEventListener() {} }; },
    gbT: gbT,
    gbLog: { debug() {}, warn() {}, error() {} },
    GBToasts: { show(title, message, kind) { state.toasts.push({ title: title, message: message, kind: kind }); } },
    GBThemeScheme: scheme,
    CustomEvent: function FakeCustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
  };
  sandbox.window = sandbox;
  sandbox.window.location = { pathname: "/default" };
  sandbox.window.addEventListener = function () {};
  sandbox.window.dispatchEvent = function (event) { state.events.push(event); };
  vm.createContext(sandbox);
  vm.runInContext(SOURCE, sandbox, { filename: MANAGER });
  return {
    api: sandbox.ThemeManager,
    document: document,
    root: document.documentElement,
    head: document.head,
    state: state,
    scheme: scheme,
  };
}

function links(bootContext) {
  return bootContext.head.children.slice();
}
function activeLink(bootContext) {
  return bootContext.document.getElementById("theme-css");
}
function pendingLink(bootContext, themeId) {
  const found = links(bootContext).filter(function (link) {
    return link.getAttribute("data-gb-theme-id") === themeId && link.id !== "theme-css";
  });
  return found.length ? found[found.length - 1] : null;
}
function activate(bootContext, themeId) {
  bootContext.api.loadTheme(themeId);
  const link = pendingLink(bootContext, themeId);
  check(!!link, "boot: pending link for " + themeId);
  if (link && typeof link.onload === "function") link.onload();
  return link;
}

section("static: atomic swap in loadTheme", function () {
  equal(SOURCE.split('document.documentElement.setAttribute("data-theme", id);').length - 1, 1,
    "the canonical data-theme write keeps exactly one site");
  const load = between(SOURCE, "function loadTheme(id) {", "function announce(", "loadTheme span");
  has(load, "const old = document.getElementById(\"theme-css\");", "the active link is captured before any write");
  const oldAt = load.indexOf("const old = document.getElementById(\"theme-css\");");
  const fileAt = load.indexOf("link.media = \"not all\";");
  check(fileAt > oldAt, "the new sheet is staged only after the old link is captured");
  has(load, "if (!old) applyThemeId(theme.id);", "only a first load paints the attribute before the sheet arrives");
  has(load, "link.media = \"all\";", "the staged sheet is enabled at swap time");
  has(load, "if (token !== loadSeq)", "a load token rejects stale onload/onerror");
  has(load, "pendingThemeLink = link;", "the pending link is tracked so a new choice can cancel it");
  has(load, "discardLink(pendingThemeLink);", "a new choice discards the previous staged sheet");
  has(load, "old.remove();", "the previous link is removed only in the success path");
  has(load, "themeLoadFailed(theme);", "onerror announces the failure");
  has(SOURCE, "GBToasts", "the failure is announced through GBToasts");
  const onload = between(load, "link.onload = () => {", "link.onerror = () => {", "onload span");
  const guardAt = onload.indexOf("if (token !== loadSeq)");
  const applyAt = onload.indexOf("applyThemeId(theme.id);");
  const removeAt = onload.indexOf("old.remove();");
  check(guardAt !== -1 && applyAt > guardAt, "the swap runs only after the freshness guard");
  check(removeAt > applyAt, "the old link is dropped after the new attribute+sheet are in place");
  has(onload, "link.media = \"all\";", "the staged sheet is enabled in the swap step");
  const onerror = between(load, "link.onerror = () => {", "document.head.appendChild(link);", "onerror span");
  has(onerror, "discardLink(link);", "a failed sheet is discarded");
  has(onerror, "themeLoadFailed(theme);", "the failure is reported");
  lacks(onerror, "applyThemeId(theme.id);", "a failure never applies the rejected theme");
  check(onerror.indexOf("applyThemeId(theme.id);") === -1, "no rejected attribute write on failure");
  has(SOURCE, "theme-load-failed-title", "the toast title key is used");
  has(SOURCE, "theme-load-failed-body", "the toast body key is used");
});

section("static: both failure keys exist in every locale", function () {
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach(function (locale) {
    const file = path.join(ROOT, "botlib", "locales", locale, "ui-settings.ftl");
    const text = fs.readFileSync(file, "utf8");
    has(text, "theme-load-failed-title =", locale + " catalogue has the failure title");
    has(text, "theme-load-failed-body =", locale + " catalogue has the failure body");
  });
});

section("runtime: success keeps old theme until the sheet arrives, then swaps once", function () {
  const bootContext = boot();
  activate(bootContext, "default");
  equal(bootContext.root.getAttribute("data-theme"), "default", "baseline theme applied");
  const old = activeLink(bootContext);
  check(!!old, "baseline link is active");
  const baselineEvents = bootContext.state.events.filter(function (event) {
    return event.type === "gb:themechange";
  }).length;

  bootContext.api.loadTheme("nord");
  const staged = pendingLink(bootContext, "nord");
  check(!!staged, "the nord sheet is staged");
  if (!staged) return;

  equal(bootContext.root.getAttribute("data-theme"), "default", "attribute stays on the old theme while loading");
  equal(old.getAttribute("data-gb-theme-id"), "default", "the old link stays active");
  equal(staged.media, "not all", "the staged sheet is inert until it loads");
  equal(staged.id === "theme-css", false, "the staged sheet does not claim the active id");
  equal(bootContext.state.bridges.length, 1, "no bridge runs before the sheet loads");
  equal(links(bootContext).length, 2, "both links coexist while loading");

  staged.onload();

  equal(bootContext.root.getAttribute("data-theme"), "nord", "attribute flips with the swap");
  equal(staged.id, "theme-css", "the new sheet becomes the active link");
  equal(staged.media, "all", "the new sheet is enabled");
  equal(old.parentNode, null, "the old link is removed in the same step");
  equal(links(bootContext).length, 1, "exactly one theme link remains");
  equal(bootContext.state.bridges[bootContext.state.bridges.length - 1].id, "nord", "the new theme is bridged");
  equal(bootContext.api.currentThemeId(), "nord", "the current theme id advances");
  const events = bootContext.state.events.filter(function (event) { return event.type === "gb:themechange"; });
  equal(events.length - baselineEvents, 1, "one change event is announced for the swap");
  equal(events[events.length - 1].detail.themeId, "nord", "the change event names the new theme");
  equal(bootContext.state.toasts.length, 0, "a successful switch raises no failure toast");
});

section("runtime: onerror keeps the previous theme and announces via GBToasts/gbT", function () {
  const bootContext = boot();
  activate(bootContext, "default");
  activate(bootContext, "nord");
  const active = activeLink(bootContext);
  const bridgeCount = bootContext.state.bridges.length;

  bootContext.api.loadTheme("aurora");
  const staged = pendingLink(bootContext, "aurora");
  check(!!staged, "the aurora sheet is staged");
  if (!staged) return;
  staged.onerror();

  equal(bootContext.root.getAttribute("data-theme"), "nord", "the previous attribute is kept on failure");
  equal(activeLink(bootContext), active, "the previous link stays active on failure");
  equal(active.parentNode, bootContext.head, "the previous link is not detached");
  equal(links(bootContext).length, 1, "the failed sheet is discarded");
  equal(bootContext.api.currentThemeId(), "nord", "the current theme id is unchanged");
  equal(bootContext.state.bridges.length, bridgeCount, "the failed theme is never bridged");
  equal(bootContext.state.toasts.length, 1, "one failure toast is raised");
  const toast = bootContext.state.toasts[0];
  equal(toast.kind, "error", "the failure toast is an error");
  equal(toast.title, "Theme not changed", "the toast title comes from gbT");
  has(toast.message, "Aurora", "the toast names the rejected theme");
  const keys = bootContext.state.translateCalls.map(function (call) { return call.key; });
  check(keys.indexOf("theme-load-failed-title") !== -1, "gbT supplied the title key");
  check(keys.indexOf("theme-load-failed-body") !== -1, "gbT supplied the body key");
});

section("runtime: stale A→B→C events cannot apply an abandoned theme", function () {
  const bootContext = boot();
  activate(bootContext, "default");
  const bridgeCount = bootContext.state.bridges.length;

  bootContext.api.loadTheme("nord");
  const a = pendingLink(bootContext, "nord");
  const aLoad = a && a.onload;
  const aError = a && a.onerror;
  bootContext.api.loadTheme("aurora");
  const b = pendingLink(bootContext, "aurora");
  const bLoad = b && b.onload;
  const bError = b && b.onerror;
  bootContext.api.loadTheme("carbon");
  const c = pendingLink(bootContext, "carbon");
  const cLoad = c && c.onload;

  check(!!a && !!b && !!c, "three staged links are seen in order");
  equal(a.parentNode, null, "the A sheet is discarded when B is chosen");
  equal(b.parentNode, null, "the B sheet is discarded when C is chosen");
  equal(bootContext.root.getAttribute("data-theme"), "default", "the visible theme never flickered");
  equal(links(bootContext).length, 2, "only the active link and C coexist");

  if (aLoad) aLoad();
  if (bLoad) bLoad();
  if (bError) bError();
  equal(bootContext.root.getAttribute("data-theme"), "default", "stale onload/onerror apply nothing");
  equal(bootContext.state.bridges.length, bridgeCount, "stale links never bridge");
  equal(bootContext.state.toasts.length, 0, "a stale onerror raises no toast");
  equal(c.parentNode, bootContext.head, "the newest staged sheet survives");

  if (cLoad) cLoad();
  equal(bootContext.root.getAttribute("data-theme"), "carbon", "only the newest theme is applied");
  equal(bootContext.api.currentThemeId(), "carbon", "the current theme id follows C");
  equal(activeLink(bootContext), c, "C becomes the active link");
  equal(bootContext.state.bridges[bootContext.state.bridges.length - 1].id, "carbon", "only C is bridged");
  equal(bootContext.state.toasts.length, 0, "the winning load raises no toast");
});

section("runtime: re-selecting the active theme cancels the staged sheet", function () {
  const bootContext = boot();
  activate(bootContext, "default");

  bootContext.api.loadTheme("nord");
  const staged = pendingLink(bootContext, "nord");
  const stagedLoad = staged && staged.onload;
  check(!!staged, "nord is staged before the user goes back");
  bootContext.api.loadTheme("default");

  equal(staged.parentNode, null, "going back to the active theme discards the staged sheet");
  equal(links(bootContext).length, 1, "only the active link remains");
  if (stagedLoad) stagedLoad();
  equal(bootContext.root.getAttribute("data-theme"), "default", "the abandoned sheet cannot repaint later");
  equal(bootContext.api.currentThemeId(), "default", "the current theme stays on the active one");
  equal(bootContext.state.bridges.length, 1, "the cancelled load is never bridged");
});

console.log("issue #3657 theme atomic switch — PASS: " + passed + " | FAIL: " + failures.length);
if (failures.length) {
  failures.forEach(function (failure) { console.error("FAIL: " + failure); });
  process.exitCode = 1;
}
