#!/usr/bin/env node
"use strict";

/*
 * #3869 — Escape in the Docs Insert Table dialog used to reach the desktop
 * window manager, which closed the whole document window. The dialog was a
 * plain div: unnamed, not modal, never focused, with no Escape of its own.
 *
 * This Node/VM regression runs the real production files in the real handler
 * order:
 *   docs/modules/09_authoring.js            the Insert Table dialog;
 *   js/gb-keyboard.js                       window-capture precedence (#3610);
 *   js/window-manager/9x_keyboard_shortcuts.js  window-bubble Escape close.
 * Only the DOM and WindowManager state are faked; the key path is a real
 * window capture -> document -> dialog bubble -> window bubble chain.
 *
 * Proves:
 *   1. the dialog is named and modal, and Rows receives focus on entry;
 *   2. Escape from every control closes only the dialog: no window close,
 *      no save, no table insertion, focus back on the trigger and the
 *      document selection restored;
 *   3. Tab/Shift+Tab stay inside the dialog;
 *   4. with no dialog open, Escape still closes the focused window (the
 *      shell behaviour is unchanged).
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3869_docs_insert_table_escape_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const I18N = path.join(SUITE, "docs", "modules", "00a_i18n.js");
const DOCS = path.join(SUITE, "docs", "modules", "09_authoring.js");
const KEYBOARD = path.join(SUITE, "js", "gb-keyboard.js");
const SHORTCUTS = path.join(SUITE, "js", "window-manager", "9x_keyboard_shortcuts.js");

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL:", label, detail == null ? "" : JSON.stringify(detail));
}

function silent() {
  return { log: function () {}, warn: function () {}, error: function () {} };
}

/* ---- capture/bubble listener bookkeeping on the shared mini DOM ---------- */

const baseAdd = MiniNode.prototype.addEventListener;
const baseRemove = MiniNode.prototype.removeEventListener;

MiniNode.prototype.addEventListener = function (type, fn, capture) {
  baseAdd.call(this, type, fn);
  this._eventEntries = (this._eventEntries || []).concat({ type: type, fn: fn, capture: capture === true });
};

MiniNode.prototype.removeEventListener = function (type, fn) {
  baseRemove.call(this, type, fn);
  this._eventEntries = (this._eventEntries || []).filter(function (entry) {
    return entry.type !== type || entry.fn !== fn;
  });
};

let activeEnv = null;

function fire(target, type, init) {
  const event = Object.assign({ type: type, target: target, defaultPrevented: false }, init || {});
  event.preventDefault = function () { event.defaultPrevented = true; };
  event.stopPropagation = function () { event.__stopped = true; };
  event.stopImmediatePropagation = function () { event.__stopped = true; event.__immediate = true; };
  const chain = [];
  for (let node = target; node; node = node.parentNode) chain.push(node);
  const win = activeEnv.win;
  run([win].concat(chain.slice().reverse()), type, true, event);
  if (!event.__stopped) run(chain, type, false, event);
  if (!event.__stopped) run([win], type, false, event);
  return event;
}

function run(nodes, type, capture, event) {
  nodes.forEach(function (node) {
    if (event.__stopped) return;
    listenersOf(node, type, capture).forEach(function (fn) {
      if (event.__immediate) return;
      fn.call(node, event);
    });
  });
}

function listenersOf(node, type, capture) {
  if (node === activeEnv.win) {
    const bucket = capture ? node._cap : node._bub;
    return (bucket[type] || []).slice();
  }
  return (node._eventEntries || []).filter(function (entry) {
    return entry.type === type && entry.capture === capture;
  }).map(function (entry) { return entry.fn; });
}

function key(name, extra) {
  return Object.assign({ key: name, keyCode: 0, which: 0, isComposing: false }, extra || {});
}

function makeWindow() {
  const win = {
    _cap: {},
    _bub: {},
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    addEventListener: function (type, fn, capture) {
      const bucket = capture ? win._cap : win._bub;
      (bucket[type] = bucket[type] || []).push(fn);
    },
    removeEventListener: function (type, fn, capture) {
      const bucket = capture ? win._cap : win._bub;
      bucket[type] = (bucket[type] || []).filter(function (item) { return item !== fn; });
    },
  };
  return win;
}

function makeRange() {
  return { cloned: true, cloneRange: function () { return makeRange(); } };
}

function makeSelection() {
  return {
    rangeCount: 0,
    ranges: [],
    added: [],
    removed: 0,
    getRangeAt: function (index) { return this.ranges[index]; },
    removeAllRanges: function () {
      this.removed += 1;
      this.ranges = [];
      this.rangeCount = 0;
    },
    addRange: function (range) {
      this.added.push(range);
      this.ranges = [range];
      this.rangeCount = 1;
    },
  };
}

/* ---- environment -------------------------------------------------------- */

function load() {
  const document = createDocument();
  const win = makeWindow();
  const selection = makeSelection();
  const range = makeRange();
  selection.ranges = [range];
  selection.rangeCount = 1;
  win.getSelection = function () { return selection; };

  const saves = [];
  const sandbox = {
    window: win,
    document: document,
    console: silent(),
    Date: Date,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    docsT: function (key, fallback) { return fallback == null ? key : fallback; },
    scheduleSave: function (docId, html) { saves.push({ docId: docId, html: html }); },
    updatePageCount: function () {},
  };
  sandbox.window = win;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(I18N, "utf8"), sandbox, { filename: "00a_i18n.js" });
  vm.runInContext(fs.readFileSync(DOCS, "utf8"), sandbox, { filename: "09_authoring.js" });
  vm.runInContext(fs.readFileSync(KEYBOARD, "utf8"), sandbox, { filename: "gb-keyboard.js" });

  const wm = {
    openWindows: [{ id: "docs" }],
    activeWindowId: "docs",
    closed: [],
    close: function (id) { wm.closed.push(id); },
  };
  win.WindowManager = wm;

  const shell = { windowSaw: 0 };
  win.addEventListener("keydown", function (event) {
    if (event.key === "Escape") shell.windowSaw += 1;
  }, false);

  vm.runInContext(fs.readFileSync(SHORTCUTS, "utf8"), sandbox, { filename: "9x_keyboard_shortcuts.js" });

  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3869";
  document.body.appendChild(article);
  const host = document.createElement("div");
  host.id = "docs-modal-container";
  document.body.appendChild(host);
  const trigger = document.createElement("button");
  trigger.setAttribute("type", "button");
  trigger.id = "insertTableBtn";
  document.body.appendChild(trigger);

  function openDialog() {
    trigger.focus();
    win.DocsAuthoringCore.openTableModal();
    return document.getElementById("tbl-dialog");
  }

  activeEnv = {
    win: win,
    document: document,
    sandbox: sandbox,
    selection: selection,
    wm: wm,
    shell: shell,
    saves: saves,
    article: article,
    host: host,
    trigger: trigger,
    openDialog: openDialog,
  };
  return activeEnv;
}

function control(env, id) {
  return env.document.getElementById(id);
}

/* ---- run ---------------------------------------------------------------- */

function main() {
  const env = load();
  const kb = env.win.GBKeyboard;
  check(!!kb, "the real gb-keyboard precedence module is loaded");
  check(!!env.win.GBWindowKeyboardShortcuts, "the real window-manager shortcuts are loaded");

  /* 1. named, modal, Rows focused. */
  let dialog = env.openDialog();
  check(!!dialog, "Insert Table opens a dialog");
  check(dialog.getAttribute("role") === "dialog", "the dialog declares role=dialog");
  check(dialog.getAttribute("aria-modal") === "true", "the dialog declares aria-modal=true");
  const title = env.document.getElementById("tbl-dialog-title");
  check(dialog.getAttribute("aria-labelledby") === "tbl-dialog-title",
    "the dialog is labelled by its title");
  check(!!title && String(title.textContent || "").length > 0, "the title carries a name");
  check(env.document.activeElement === control(env, "tbl-rows"), "Rows receives focus on entry",
    { active: env.document.activeElement && env.document.activeElement.id });
  check(kb.topDialog() === dialog, "GBKeyboard resolves the dialog as the top keyboard scope");
  check(kb.classify(key("Escape", { target: control(env, "tbl-rows") })) === "dialog",
    "the dialog wins the Escape precedence");
  check(kb.commandAllowed(key("Escape", { target: control(env, "tbl-rows") }), {}) === false,
    "shell shortcuts are denied while the dialog is open");

  /* Cancel this instance so the per-control walk starts from a closed state. */
  fire(control(env, "tbl-rows"), "keydown", key("Escape"));
  check(!control(env, "tbl-dialog"), "the first instance cancels on Escape");

  /* 2. Escape from every control cancels only the dialog. */
  ["tbl-rows", "tbl-cols", "tbl-cancel", "tbl-apply"].forEach(function (id) {
    const baseline = env.selection.added.length;
    dialog = env.openDialog();
    check(!!dialog, "the dialog reopens before the " + id + " Escape");
    const target = control(env, id);
    check(!!target, "the " + id + " control exists in the dialog");
    target.focus();
    const event = fire(target, "keydown", key("Escape"));
    check(event.defaultPrevented, "Escape is consumed in " + id);
    check(!control(env, "tbl-dialog"), "Escape from " + id + " closes the dialog");
    check(!control(env, "tbl-rows"), "the Rows field is unmounted after " + id);
    check(env.host.children.length === 0, "the modal host is empty after " + id);
    check(env.wm.closed.length === 0, "the document window stays open after " + id,
      { closed: env.wm.closed });
    check(env.saves.length === 0, "cancelling never schedules a save (" + id + ")");
    check(env.article.children.length === 0, "cancelling inserts no table (" + id + ")");
    check(env.document.activeElement === env.trigger, "focus returns to the trigger (" + id + ")",
      { active: env.document.activeElement && env.document.activeElement.id });
    check(env.selection.added.length === baseline + 1 && env.selection.rangeCount === 1,
      "the document selection is restored (" + id + ")",
      { added: env.selection.added.length, baseline: baseline });
    check(env.selection.added[env.selection.added.length - 1].cloned === true,
      "the restored range is the captured clone (" + id + ")");
    check(env.shell.windowSaw === 0, "the window manager never saw Escape (" + id + ")",
      { windowSaw: env.shell.windowSaw });
  });

  /* 3. The modal owns Escape even when focus left it (e.g. backdrop click). */
  env.openDialog();
  env.document.body.focus();
  fire(env.document.body, "keydown", key("Escape"));
  check(!control(env, "tbl-dialog"), "Escape from outside the dialog still closes only it");
  check(env.wm.closed.length === 0, "focus outside the dialog still never closes the window");
  check(env.document.activeElement === env.trigger, "the trigger regains focus after an outside Escape");

  /* 4. Reopening while open replaces the instance and never stacks traps. */
  env.openDialog();
  env.openDialog();
  const traps = (env.document._eventEntries || []).filter(function (entry) {
    return entry.type === "keydown" && entry.capture === true;
  }).length;
  check(traps === 1, "a second Insert Table replaces the open instance without stacking traps",
    { handlers: traps });
  fire(control(env, "tbl-rows"), "keydown", key("Escape"));
  check(!control(env, "tbl-dialog") && env.wm.closed.length === 0,
    "the replaced instance cancels with Escape without closing the window");

  /* 5. Tab and Shift+Tab stay inside the dialog. */
  env.openDialog();
  check(env.document.activeElement === control(env, "tbl-rows"), "Tab trap starts on Rows");
  fire(control(env, "tbl-rows"), "keydown", key("Tab"));
  check(env.document.activeElement === control(env, "tbl-cols"), "Tab moves Rows -> Columns");
  fire(control(env, "tbl-cols"), "keydown", key("Tab"));
  check(env.document.activeElement === control(env, "tbl-cancel"), "Tab moves Columns -> Cancel");
  fire(control(env, "tbl-cancel"), "keydown", key("Tab"));
  check(env.document.activeElement === control(env, "tbl-apply"), "Tab moves Cancel -> Insert");
  fire(control(env, "tbl-apply"), "keydown", key("Tab"));
  check(env.document.activeElement === control(env, "tbl-rows"), "Tab wraps Insert -> Rows");
  fire(control(env, "tbl-rows"), "keydown", key("Tab", { shiftKey: true }));
  check(env.document.activeElement === control(env, "tbl-apply"), "Shift+Tab wraps Rows -> Insert");
  check(env.wm.closed.length === 0, "trapped Tab never touches the window");

  /* Close the trap probe dialog the same way a keyboard user would. */
  fire(control(env, "tbl-apply"), "keydown", key("Escape"));
  check(!control(env, "tbl-dialog"), "Escape still cancels after the Tab walk");

  /* 5. With no dialog, the shell keeps its Escape: unchanged. */
  check(env.selection.rangeCount === 1, "the article selection survives the dialog");
  env.document.body.focus();
  const shellEvent = fire(env.document.body, "keydown", key("Escape"));
  check(shellEvent.defaultPrevented, "the shell consumes Escape when no dialog is open");
  check(env.wm.closed.length === 1 && env.wm.closed[0] === "docs",
    "with no dialog Escape closes the focused window", { closed: env.wm.closed });
  check(env.shell.windowSaw === 1, "the window manager owns Escape again after the dialog",
    { windowSaw: env.shell.windowSaw });

  console.log("issue_3869_docs_insert_table_escape_offline: " + passed + " passed, " + failed + " failed");
  process.exit(failed === 0 ? 0 : 1);
}

main();
