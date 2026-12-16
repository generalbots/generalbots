#!/usr/bin/env node
"use strict";

/*
 * #3659 — Sheet uses the shared toolbar overflow module.
 *
 * Boots the shipped command metadata, shared renderer and Sheet adapter in the
 * deterministic DOM. Asserts the Sheet-only typography panel stays behind the
 * typePanel flag while the shared path supplies stable ids, grouping, priority,
 * shortcut, checked state, permission, disabled reason, arrow/Escape/focus
 * return, one dispatch per command and independent menus for two editors.
 *
 * No browser, server or cargo.
 * Run: node botui/ui/suite/tests/issue_3659_toolbar_overflow_sheet_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const FILES = {
  registry: path.join(SUITE, "js/command-registry.js"),
  command: path.join(SUITE, "js/toolbar-command.js"),
  shared: path.join(SUITE, "js/toolbar-overflow.js"),
  adapter: path.join(SUITE, "sheet/sheet-inline/04_toolbar_overflow.js")
};
const LONG = "Comando extremamente longo para confirmar que nenhum texto fica cortado";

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

function rect(left, right) {
  return { left, right, top: 0, bottom: 40, width: right - left, height: 40 };
}

function row(document, app, className, width, scroll) {
  const element = document.createElement("div");
  element.className = className;
  element._rect = rect(0, width);
  element.scrollWidth = scroll;
  element.clientWidth = width;
  app.appendChild(element);
  return element;
}

function command(document, container, options) {
  const element = document.createElement(options.tag || "button");
  if (options.id) element.id = options.id;
  element.setAttribute("aria-label", options.label);
  element.textContent = options.label;
  element._rect = rect(options.left, options.left + (options.width || 60));
  if (options.hidden) element._rect = rect(400 + options.left, 460 + options.left);
  element.clicks = 0;
  element.addEventListener("click", function () { element.clicks += 1; });
  Object.keys(options.attrs || {}).forEach(function (name) {
    element.setAttribute(name, options.attrs[name]);
  });
  container.appendChild(element);
  return element;
}

function boot(document, narrow) {
  const observers = [];
  const sandbox = {
    console: console,
    document: document,
    innerWidth: narrow ? 390 : 1280,
    innerHeight: 800,
    gbT: function (key, fallback) {
      if (key === "long-command") return LONG;
      return fallback || key;
    },
    gbLogError: function () {},
    getComputedStyle: function () { return { position: "relative" }; },
    matchMedia: function (query) { return { matches: narrow && /760px/.test(query) }; },
    ResizeObserver: function (callback) {
      this.callback = callback;
      this.target = null;
      this.disconnected = false;
      this.observe = function (el) { this.target = el; };
      this.disconnect = function () { this.disconnected = true; };
      observers.push(this);
    },
    setTimeout: function (fn) { fn(); return 1; },
    addEventListener: function () {},
    removeEventListener: function () {}
  };
  sandbox.window = sandbox;
  sandbox.GBPermissions = { can: function (permission) { return permission !== "admin"; } };
  vm.createContext(sandbox);
  ["registry", "command", "shared", "adapter"].forEach(function (name) {
    vm.runInContext(fs.readFileSync(FILES[name], "utf8"), sandbox, { filename: FILES[name] });
  });
  return { window: sandbox, observers: observers };
}

function buildSheet(document) {
  const app = document.createElement("div");
  app.id = "sheet-app";
  document.body.appendChild(app);
  const main = row(document, app, "sheet-toolbar-row sheet-toolbar-row-main", 200, 900);
  const second = row(document, app, "sheet-toolbar-row sheet-toolbar-row-main", 200, 700);
  second.id = "sheetSecond";
  command(document, second, {
    id: "secondShare", label: "Share", left: 210,
    attrs: { "data-command-priority": "10" }
  });

  const format = row(document, app, "sheet-toolbar-row sheet-toolbar-row-format", 200, 200);
  const family = command(document, format, {
    tag: "select", id: "fontFamilySelect", label: "Font family", left: 0,
    attrs: { "aria-label": "Font family" }
  });
  family.innerHTML = '<option value="Arial">Arial</option><option value="Georgia">Georgia</option>';
  family.value = "Georgia";
  const size = command(document, format, {
    tag: "input", id: "fontSizeInput", label: "Font size", left: 60
  });
  size.value = "11";

  const search = command(document, main, {
    tag: "input", id: "sheetSearch", label: "Search", left: 0,
    attrs: { type: "search" }
  });
  search.value = "";
  const bold = command(document, main, {
    id: "boldBtn", label: "Bold", left: 70, hidden: true,
    attrs: {
      "data-gb-command": "sheet.bold", "aria-pressed": "true",
      "data-gb-shortcut": "Control+B", "data-command-group": "format",
      "data-command-group-label": "Format", "data-command-priority": "10",
      "data-gb-icon": "bold"
    }
  });
  const align = command(document, main, {
    id: "alignLeftBtn", label: "Align left", left: 140,
    attrs: {
      "data-gb-command": "sheet.align-left", "data-command-group": "format",
      "data-command-group-label": "Format", "data-command-priority": "20",
      "data-command-disabled-reason": "Align left is unavailable"
    }
  });
  align.disabled = true;
  const share = command(document, main, {
    id: "shareBtn", label: "Share", left: 210,
    attrs: {
      "data-command-group": "actions", "data-command-group-label": "Actions",
      "data-command-priority": "30"
    }
  });
  const split = command(document, main, {
    id: "splitPrimary", label: "Split command", left: 280,
    attrs: { "data-gb-split": "true", "data-command-priority": "40" }
  });
  command(document, main, {
    id: "adminBtn", label: "Admin only", left: 350,
    attrs: { "data-gb-permission": "admin", "data-command-priority": "5" }
  });
  command(document, main, {
    id: "longBtn", label: "", left: 420,
    attrs: { "data-i18n-aria-label": "long-command", "data-command-priority": "50" }
  });
  const color = command(document, main, {
    id: "fillColorTrigger", label: "Fill color", left: 490,
    attrs: { "data-gb-color-for": "fillColorBtn", "data-command-priority": "60" }
  });
  const storage = document.createElement("input");
  storage.id = "fillColorBtn";
  storage.setAttribute("type", "hidden");
  main.appendChild(storage);

  return {
    app, main, second, format, family, size, bold, align, share, split, color, storage
  };
}

test("Sheet adapter keeps the typography panel behind typePanel", function () {
  const document = createDocument();
  buildSheet(document);
  boot(document, true);
  const main = document.querySelector(".sheet-toolbar-row-main");
  const btn = main.querySelector(".toolbar-overflow-btn");
  const menu = document.querySelector(".toolbar-overflow-menu");
  assert.ok(btn && menu, "Sheet initializes one chevron and menu");
  assert.strictEqual(btn.classList.contains("visible"), true, "chevron visible when the row overflows");
  btn.click();
  const labels = menu.querySelectorAll(".tb-overflow-item").map(function (entry) {
    return entry.getAttribute("data-command-label");
  });
  assert.ok(labels.indexOf("Font family") !== -1, "format row is still reachable on a phone");
  assert.ok(labels.indexOf("Font size") !== -1, "font size is still reachable on a phone");
  assert.ok(labels.indexOf("Search") === -1, "search stays a landmark, not a command");
  const navEntries = menu.querySelectorAll('.tb-overflow-item[role="menuitem"], .tb-overflow-item[role="menuitemcheckbox"]');
  assert.strictEqual(document.activeElement, navEntries[0], "opening focuses the first command");
  menu.dispatchEvent({ type: "keydown", key: "ArrowDown", preventDefault: function () {}, stopPropagation: function () {} });
  assert.strictEqual(document.activeElement, navEntries[1], "ArrowDown moves to the next command");
  menu.dispatchEvent({ type: "keydown", key: "End", preventDefault: function () {}, stopPropagation: function () {} });
  assert.strictEqual(document.activeElement, navEntries[navEntries.length - 1], "End reaches the last command");
  menu.dispatchEvent({ type: "keydown", key: "Home", preventDefault: function () {}, stopPropagation: function () {} });
  assert.strictEqual(document.activeElement, navEntries[0], "Home returns to the first command");
  const sizeEntry = navEntries.find(function (entry) {
    return entry.getAttribute("data-command-label") === "Font size";
  });
  sizeEntry.click();
  assert.ok(menu.querySelector(".sheet-type-panel"), "type panel opens behind the flag");
  assert.strictEqual(menu.hidden, false, "panel keeps the menu open");
  const escape = {
    type: "keydown", key: "Escape",
    preventDefault: function () {}, stopPropagation: function () {}
  };
  menu.dispatchEvent(escape);
  assert.ok(!menu.querySelector(".sheet-type-panel"), "Escape dismisses the panel first");
  assert.strictEqual(menu.hidden, false, "menu survives the first Escape");
  menu.dispatchEvent({
    type: "keydown", key: "Escape",
    preventDefault: function () {}, stopPropagation: function () {}
  });
  assert.strictEqual(menu.hidden, true, "second Escape closes the menu");
  assert.strictEqual(document.activeElement, btn, "Escape returns focus to the chevron");
});

test("shared metadata, grouping, priority and permissions reach Sheet", function () {
  const document = createDocument();
  const parts = buildSheet(document);
  boot(document, false);
  const main = parts.main;
  main.querySelector(".toolbar-overflow-btn").click();
  const menu = document.querySelector(".toolbar-overflow-menu");
  const entries = menu.querySelectorAll(".tb-overflow-item");
  const labels = entries.map(function (entry) { return entry.getAttribute("data-command-label"); });
  assert.deepStrictEqual(labels.slice(0, 5), ["Bold", "Align left", "Share", "Split command", LONG],
    "priority order and the long translation survive");
  assert.ok(labels.indexOf("Admin only") === -1, "a denied permission command is absent");
  assert.ok(labels.indexOf("Fill color") !== -1, "a colour trigger remains reachable");
  assert.ok(!/Command$/.test(labels.join("|")), "no placeholder command label is invented");
  const groups = menu.querySelectorAll(".tb-overflow-group-label").map(function (label) {
    return label.textContent;
  });
  assert.deepStrictEqual(groups, ["Format", "Actions"], "group headings follow priority order");
  const bold = entries.find(function (entry) { return entry.getAttribute("data-command-label") === "Bold"; });
  assert.strictEqual(bold.getAttribute("role"), "menuitemcheckbox");
  assert.strictEqual(bold.getAttribute("aria-checked"), "true");
  assert.ok(bold.querySelector(".tb-overflow-check"), "checked state is rendered");
  assert.strictEqual(bold.getAttribute("aria-keyshortcuts"), "Control+B");
  assert.strictEqual(bold.querySelector(".tb-overflow-shortcut").textContent, "Ctrl+B");
  assert.strictEqual(bold.getAttribute("data-command-group"), "format");
  assert.strictEqual(bold.getAttribute("data-command-priority"), "10");
  assert.strictEqual(bold.querySelector(".tb-overflow-icon").getAttribute("data-icon"), "bold");
  const align = entries.find(function (entry) { return entry.getAttribute("data-command-label") === "Align left"; });
  assert.strictEqual(align.getAttribute("aria-disabled"), "true");
  assert.strictEqual(align.querySelector(".tb-overflow-reason").textContent, "Align left is unavailable");
  const long = entries.find(function (entry) { return entry.getAttribute("data-command-label") === LONG; });
  assert.ok(long && long.textContent.indexOf(LONG) !== -1, "long localized label is not truncated");
});

test("Sheet dispatches each command once and preserves ids", function () {
  const document = createDocument();
  const parts = buildSheet(document);
  boot(document, false);
  const main = parts.main;
  main.querySelector(".toolbar-overflow-btn").click();
  const menu = document.querySelector(".toolbar-overflow-menu");
  const byLabel = function (label) {
    return menu.querySelectorAll(".tb-overflow-item").find(function (entry) {
      return entry.getAttribute("data-command-label") === label;
    });
  };
  byLabel("Share").click();
  byLabel("Split command").click();
  byLabel("Fill color").click();
  assert.strictEqual(parts.share.clicks, 1, "button command dispatches once");
  assert.strictEqual(parts.split.clicks, 1, "split primary dispatches once");
  assert.strictEqual(parts.color.clicks, 1, "colour trigger dispatches once");
  assert.strictEqual(document.querySelectorAll("#splitPrimary").length, 1, "no cloned id is introduced");
  assert.strictEqual(document.querySelectorAll("#fillColorBtn").length, 1, "storage field stays unique");
  assert.strictEqual(parts.storage.hidden, false, "storage field is untouched");
});

test("Sheet has independent menus for two editors and releases observers", function () {
  const document = createDocument();
  const parts = buildSheet(document);
  const env = boot(document, false);
  const allButtons = document.querySelectorAll(".toolbar-overflow-btn");
  const menus = document.querySelectorAll(".toolbar-overflow-menu");
  const mainButtons = allButtons.filter(function (btn) {
    return btn.parentNode && btn.parentNode.classList.contains("sheet-toolbar-row-main");
  });
  assert.strictEqual(mainButtons.length, 2, "two editors get two chevrons");
  assert.ok(menus.length >= 2, "each toolbar row gets its own menu");
  const firstMenu = menus.find(function (menu) { return menu.__tbContainer === parts.main; });
  const secondMenu = menus.find(function (menu) { return menu.__tbContainer === parts.second; });
  assert.ok(firstMenu && secondMenu, "both editors own a menu");
  assert.notStrictEqual(mainButtons[0].id, mainButtons[1].id, "stable ids are unique per instance");
  assert.notStrictEqual(firstMenu.id, secondMenu.id, "menu ids are unique per instance");
  parts.main.querySelector(".toolbar-overflow-btn").click();
  parts.second.querySelector(".toolbar-overflow-btn").click();
  assert.strictEqual(firstMenu.hidden, true, "opening one menu closes the other");
  assert.strictEqual(secondMenu.hidden, false, "the second editor owns its own open menu");
  const metrics = env.window.GBToolbarOverflow.metrics(parts.second);
  assert.strictEqual(metrics.expanded, true);
  assert.ok(metrics.items > 0);
  const observer = env.observers.find(function (item) { return item.target === parts.second; });
  assert.ok(observer, "the second editor has a resize observer");
  const beforeMenus = document.querySelectorAll(".toolbar-overflow-menu").length;
  const beforeButtons = document.querySelectorAll(".toolbar-overflow-btn").length;
  assert.strictEqual(env.window.GBToolbarOverflow.destroy(parts.second), true);
  assert.strictEqual(observer.disconnected, true, "destroy releases the observer");
  assert.strictEqual(document.querySelectorAll(".toolbar-overflow-menu").length, beforeMenus - 1, "destroy removes the menu");
  assert.strictEqual(document.querySelectorAll(".toolbar-overflow-btn").length, beforeButtons - 1, "destroy removes the chevron");
});

test("Sheet loads the shared modules before its adapter and stays below 450 lines", function () {
  const html = fs.readFileSync(path.join(SUITE, "sheet/sheet.html"), "utf8");
  assert.ok(html.indexOf("/suite/js/toolbar-command.js") !== -1);
  assert.ok(html.indexOf("/suite/js/toolbar-command.js") < html.indexOf("/suite/js/toolbar-overflow.js"));
  assert.ok(html.indexOf("/suite/js/toolbar-overflow.js") < html.indexOf("/suite/sheet/sheet-inline/04_toolbar_overflow.js"));
  [FILES.command, FILES.shared, FILES.adapter].forEach(function (file) {
    const lines = fs.readFileSync(file, "utf8").split(/\r?\n/).length;
    assert.ok(lines < 450, path.basename(file) + " has " + lines + " lines");
  });
  assert.ok(/typePanel:\s*true/.test(fs.readFileSync(FILES.adapter, "utf8")), "the type panel stays behind the flag");
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach(function (locale) {
    const catalog = fs.readdirSync(path.join(ROOT, "botlib", "locales", locale))
      .filter(function (name) { return name.endsWith(".ftl"); })
      .map(function (name) { return fs.readFileSync(path.join(ROOT, "botlib", "locales", locale, name), "utf8"); })
      .join("\n");
    assert.ok(/^sheet-overflow-more\s*=/m.test(catalog), locale + " misses sheet-overflow-more");
    assert.ok(/^sheet-overflow-empty\s*=/m.test(catalog), locale + " misses sheet-overflow-empty");
  });
});

if (failed) {
  console.error("FAILED " + failed + " of " + (passed + failed));
  process.exit(1);
}
console.log("PASSED " + passed + " / " + passed);
