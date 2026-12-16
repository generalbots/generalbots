#!/usr/bin/env node
"use strict";

/*
 * #3659 — XRM (business app) uses the shared toolbar overflow module.
 *
 * Boots the shipped command metadata, shared renderer and XRM adapter in the
 * deterministic DOM. Asserts the compact-record configuration keeps search as
 * a landmark, applies grouping/priority/shortcut/checked/permission/disabled
 * metadata, dispatches once, and gives the two-row pipelines editor its own
 * independent menu with observer release.
 *
 * No browser, server or cargo.
 * Run: node botui/ui/suite/tests/issue_3659_toolbar_overflow_xrm_offline.js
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
  adapter: path.join(SUITE, "xrm/toolbar-overflow.js")
};
const LONG = "Comando muito longo para confirmar que o menu não corta o texto";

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
  return { left, right, top: 0, bottom: 36, width: right - left, height: 36 };
}

function element(document, parent, tag, className, width, scroll) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (width !== undefined) {
    node._rect = rect(0, width);
    node.scrollWidth = scroll;
    node.clientWidth = width;
  }
  if (parent) parent.appendChild(node);
  return node;
}

function command(document, parent, options) {
  const node = element(document, parent, options.tag || "button", "", undefined);
  if (options.id) node.id = options.id;
  node.setAttribute("aria-label", options.label || "");
  node.textContent = options.label || "";
  node._rect = rect(400 + options.left, 460 + options.left);
  node.clicks = 0;
  node.addEventListener("click", function () { node.clicks += 1; });
  Object.keys(options.attrs || {}).forEach(function (name) {
    node.setAttribute(name, options.attrs[name]);
  });
  parent.appendChild(node);
  return node;
}

function boot(document) {
  const observers = [];
  const sandbox = {
    console: console,
    document: document,
    innerWidth: 1280,
    innerHeight: 800,
    gbT: function (key, fallback) {
      if (key === "long-command") return LONG;
      return fallback || key;
    },
    gbLogError: function () {},
    getComputedStyle: function () { return { position: "relative" }; },
    matchMedia: function () { return { matches: false }; },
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

function build(document) {
  const app = element(document, document.body, "div", "xrm-container");
  const record = element(document, app, "div", "cp-toolbar", 200, 900);
  const search = command(document, record, {
    tag: "input", id: "cp-search", label: "Search campaigns", left: 0,
    attrs: { type: "search", class: "grid-search" }
  });
  search.value = "";
  const create = command(document, record, {
    id: "campaign-new-btn", label: "New campaign", left: 60,
    attrs: {
      "data-command-priority": "10", "data-command-group": "actions",
      "data-command-group-label": "Actions", "data-gb-icon": "plus"
    }
  });
  const toggle = command(document, record, {
    id: "pipeline-view-board", label: "Board", left: 120,
    attrs: {
      "aria-pressed": "true", "data-command-priority": "15",
      "data-command-group": "actions", "data-command-group-label": "Actions"
    }
  });
  const refresh = command(document, record, {
    id: "cp-refresh", label: "Refresh", left: 180,
    attrs: {
      "aria-keyshortcuts": "Control+R", "data-command-priority": "20",
      "data-command-group": "actions", "data-command-group-label": "Actions"
    }
  });
  const disabled = command(document, record, {
    id: "cp-export", label: "Export", left: 240,
    attrs: {
      "data-command-priority": "25", "data-command-disabled-reason": "Nothing to export",
      "data-command-group": "actions", "data-command-group-label": "Actions"
    }
  });
  disabled.disabled = true;
  const status = command(document, record, {
    tag: "select", id: "cp-status", label: "All statuses", left: 300,
    attrs: {
      "data-command-priority": "30", "data-command-group": "filters",
      "data-command-group-label": "Filters"
    }
  });
  command(document, record, {
    id: "cp-admin", label: "Admin tools", left: 360,
    attrs: { "data-gb-permission": "admin", "data-command-priority": "5" }
  });
  command(document, record, {
    id: "cp-long", label: "", left: 420,
    attrs: { "data-i18n-aria-label": "long-command", "data-command-priority": "40" }
  });

  const editor = element(document, document.body, "div", "");
  editor.id = "xp-editor";
  const editorToolbar = element(document, editor, "div", "xp-toolbar", 200, 700);
  editorToolbar.id = "xp-toolbar";
  command(document, editorToolbar, { id: "xp-save", label: "Save", left: 20, attrs: { "data-command-priority": "10" } });
  command(document, editorToolbar, { tag: "select", id: "xp-pipeline", label: "Pipeline", left: 80, attrs: { "data-command-priority": "20" } });
  command(document, editorToolbar, { id: "xp-close", label: "Cancel", left: 140, attrs: { "data-command-priority": "30" } });
  return { app, record, search, create, toggle, refresh, disabled, status, editorToolbar };
}

test("XRM compact record applies metadata and pins search", function () {
  const document = createDocument();
  const parts = build(document);
  boot(document);
  const btn = parts.record.querySelector(".toolbar-overflow-btn");
  const menu = document.querySelectorAll(".toolbar-overflow-menu").find(function (item) {
    return item.__tbContainer === parts.record;
  });
  assert.ok(btn && menu, "XRM record toolbar initializes");
  assert.strictEqual(btn.classList.contains("visible"), true);
  btn.click();
  const entries = menu.querySelectorAll(".tb-overflow-item");
  const labels = entries.map(function (entry) { return entry.getAttribute("data-command-label"); });
  assert.deepStrictEqual(labels, ["New campaign", "Board", "Refresh", "Export", "All statuses", LONG],
    "priority order is stable and search is not a command");
  assert.ok(labels.indexOf("Search campaigns") === -1, "search remains a landmark");
  assert.ok(labels.indexOf("Admin tools") === -1, "permission-denied command is absent");
  const groups = menu.querySelectorAll(".tb-overflow-group-label").map(function (label) { return label.textContent; });
  assert.deepStrictEqual(groups, ["Actions", "Filters"]);
  const board = entries.find(function (entry) { return entry.getAttribute("data-command-label") === "Board"; });
  assert.strictEqual(board.getAttribute("role"), "menuitemcheckbox");
  assert.strictEqual(board.getAttribute("aria-checked"), "true");
  const refresh = entries.find(function (entry) { return entry.getAttribute("data-command-label") === "Refresh"; });
  assert.strictEqual(refresh.querySelector(".tb-overflow-shortcut").textContent, "Ctrl+R");
  const exported = entries.find(function (entry) { return entry.getAttribute("data-command-label") === "Export"; });
  assert.strictEqual(exported.getAttribute("aria-disabled"), "true");
  assert.strictEqual(exported.querySelector(".tb-overflow-reason").textContent, "Nothing to export");
  const create = entries.find(function (entry) { return entry.getAttribute("data-command-label") === "New campaign"; });
  assert.strictEqual(create.querySelector(".tb-overflow-icon").getAttribute("data-icon"), "plus");
  create.click();
  assert.strictEqual(parts.create.clicks, 1, "command dispatches exactly once");
  assert.strictEqual(parts.search.value, "", "search state is untouched");
});

test("XRM two-row editor has an independent menu and releases observers", function () {
  const document = createDocument();
  const parts = build(document);
  const env = boot(document);
  const editorBtn = parts.editorToolbar.querySelector(".toolbar-overflow-btn");
  const editorMenu = document.querySelectorAll(".toolbar-overflow-menu").find(function (item) {
    return item.__tbContainer === parts.editorToolbar;
  });
  assert.ok(editorBtn && editorMenu, "the pipelines editor toolbar gets its own menu");
  assert.notStrictEqual(editorMenu.id, "", "the editor menu has a stable id");
  editorBtn.click();
  assert.strictEqual(editorMenu.hidden, false);
  const labels = editorMenu.querySelectorAll(".tb-overflow-item").map(function (entry) {
    return entry.getAttribute("data-command-label");
  });
  assert.deepStrictEqual(labels, ["Save", "Pipeline", "Cancel"]);
  const observer = env.observers.find(function (item) { return item.target === parts.editorToolbar; });
  assert.ok(observer, "the editor toolbar has an observer");
  assert.strictEqual(env.window.GBToolbarOverflow.destroy(parts.editorToolbar), true);
  assert.strictEqual(observer.disconnected, true, "closing the editor releases its observer");
  assert.strictEqual(document.querySelectorAll(".toolbar-overflow-menu").indexOf(editorMenu), -1, "the editor menu is removed");
});

test("XRM presets document compact record and two-row editor", function () {
  const document = createDocument();
  boot(document);
  const sandbox = vm.createContext({
    window: null,
    console: console,
    document: { readyState: "loading", addEventListener: function () {}, querySelectorAll: function () { return []; } },
    gbT: function (_key, fallback) { return fallback || ""; }
  });
  sandbox.window = sandbox;
  vm.runInContext(fs.readFileSync(FILES.command, "utf8"), sandbox, { filename: FILES.command });
  vm.runInContext(fs.readFileSync(FILES.shared, "utf8"), sandbox, { filename: FILES.shared });
  const compact = sandbox.GBToolbarOverflow.preset("compactRecord");
  const editor = sandbox.GBToolbarOverflow.preset("twoRowEditor");
  assert.strictEqual(compact.layout, "compactRecord");
  assert.strictEqual(compact.rows, 1);
  assert.strictEqual(editor.layout, "twoRowEditor");
  assert.strictEqual(editor.rows, 2);
  assert.strictEqual(editor.twoRow, true);
});

test("XRM loads the shared modules and keeps files and catalogs within bounds", function () {
  const html = fs.readFileSync(path.join(SUITE, "xrm/xrm.html"), "utf8");
  assert.ok(html.indexOf("/suite/js/toolbar-command.js") !== -1);
  assert.ok(html.indexOf("/suite/js/toolbar-command.js") < html.indexOf("/suite/js/toolbar-overflow.js"));
  assert.ok(html.indexOf("/suite/js/toolbar-overflow.js") < html.indexOf("/suite/xrm/toolbar-overflow.js"));
  [FILES.command, FILES.shared, FILES.adapter].forEach(function (file) {
    const lines = fs.readFileSync(file, "utf8").split(/\r?\n/).length;
    assert.ok(lines < 450, path.basename(file) + " has " + lines + " lines");
  });
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach(function (locale) {
    const catalog = fs.readdirSync(path.join(ROOT, "botlib", "locales", locale))
      .filter(function (name) { return name.endsWith(".ftl"); })
      .map(function (name) { return fs.readFileSync(path.join(ROOT, "botlib", "locales", locale, name), "utf8"); })
      .join("\n");
    assert.ok(/^xrm-overflow-more\s*=/m.test(catalog), locale + " misses xrm-overflow-more");
    assert.ok(/^xrm-overflow-empty\s*=/m.test(catalog), locale + " misses xrm-overflow-empty");
  });
});

if (failed) {
  console.error("FAILED " + failed + " of " + (passed + failed));
  process.exit(1);
}
console.log("PASSED " + passed + " / " + passed);
