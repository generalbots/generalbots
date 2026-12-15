#!/usr/bin/env node
"use strict";

/*
 * #3884 — toolbar dialogs inside a fullscreen Slides window.
 *
 * Four toolbar commands (Table and media, Object model, Charts, Masters) used
 * to append their overlay to document.body. A fullscreen window is
 * position:fixed z-index 3000 (and the Fullscreen API also puts it in the top
 * layer), so the overlay painted behind the canvas: the command looked dead
 * and leaving fullscreen stacked several overlays.
 *
 * This regression runs the shipped modules in a Node vm over the #3862 DOM
 * stub (no server, browser, database or cargo) and asserts:
 *   - the four overlays mount in #slides-modal-container, inside the
 *     fullscreen window and after the canvas, i.e. the AI dialog's layer;
 *   - Escape closes the topmost dialog only and never reaches the shell;
 *   - a dialog above the stack keeps Escape (GBKeyboard precedence);
 *   - leaving fullscreen (API and CSS fallback) dismisses and removes every
 *     stacked overlay, leaving no orphan on body or in the host;
 *   - dismissal restores focus to the opener.
 *
 * Run: node botui/ui/suite/tests/issue_3884_slides_fullscreen_dialogs_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const fixture = require("./lib/slides_ai_fixture");

const El = fixture.El;
const key = fixture.key;

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "slides", "modules");
const KEYBOARD = path.join(SUITE, "js", "gb-keyboard.js");
const LAYER = path.join(MODULES, "04d_dialog_layer.js");
const SLIDES_HTML = path.join(SUITE, "slides", "slides.html");

const DIALOG_MODULES = [
  { name: "table & media", file: "40_stm_state.js" },
  { name: "object model", file: "49_om_dialog.js" },
  { name: "masters", file: "62_masters_dialog.js" },
  { name: "charts", file: "81_charts_dialog.js" }
];

const CSS = [
  { name: "table & media", file: "slides-table-media.css", cls: ".stm-overlay" },
  { name: "object model", file: "slides-object-model.css", cls: ".sl-om-overlay" },
  { name: "masters", file: "slides-masters.css", cls: ".sm-overlay" },
  { name: "charts", file: "slides-charts.css", cls: ".gbch-overlay" }
];

let passed = 0;
let failed = 0;
let env = null;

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

function fire(node, type, init) {
  return fixture.fire(env, node, type, init);
}

/* ---- fullscreen home ----------------------------------------------------- */

function makeEnv() {
  const doc = fixture.makeDocument();
  const win = fixture.makeWindow();

  const windowEl = El("div");
  windowEl.className = "window-element-glass window-fullscreen-active";
  const app = El("div");
  app.id = "slides-app";
  app.className = "slides-app";
  const canvas = El("div");
  canvas.id = "slide-canvas";
  const host = El("div");
  host.id = "slides-modal-container";
  host.className = "modal-host";
  app.appendChild(canvas);
  app.appendChild(host);
  windowEl.appendChild(app);
  doc.body.appendChild(windowEl);

  /* Only the class attribute is observed by the dialog layer. */
  win.__observers = [];
  win.MutationObserver = function (callback) {
    const observer = {
      callback: callback,
      targets: [],
      observe: function (target) { observer.targets.push(target); },
      disconnect: function () { observer.targets = []; }
    };
    win.__observers.push(observer);
    return observer;
  };

  /* window-manager/08_fullscreen.js owns Escape on document capture. */
  const shell = { escaped: 0 };
  doc.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") return;
    shell.escaped += 1;
    event.preventDefault();
  }, true);

  const sandbox = {
    window: win,
    document: doc,
    console: silent(),
    Date: Date,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout
  };
  const context = vm.createContext(sandbox);
  win.GBSlidesMasters = { tr: function (k, f) { return f; } };
  win.GBSlidesCharts = { tr: function (k, f) { return f; } };
  win.GBSlidesOM = { t: function (k, f) { return f; }, on: function () {} };
  win.gbT = function (k, f) { return f; };

  vm.runInContext(fs.readFileSync(KEYBOARD, "utf8"), context, { filename: "gb-keyboard.js" });
  vm.runInContext(fs.readFileSync(LAYER, "utf8"), context, { filename: "04d_dialog_layer.js" });
  DIALOG_MODULES.forEach(function (item) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, item.file), "utf8"), context, { filename: item.file });
  });

  const current = { doc: doc, win: win, windowEl: windowEl, app: app, host: host, canvas: canvas, shell: shell };
  env = current;
  return current;
}

function fireClassChange(win, element) {
  win.__observers.slice().forEach(function (observer) {
    if (observer.targets.indexOf(element) < 0) return;
    observer.callback([]);
  });
}

function exitFullscreen(current) {
  current.doc.fullscreenElement = null;
  current.windowEl.className = "window-element-glass";
  fireClassChange(current.win, current.windowEl);
}

function orderIndex(root, node) {
  const list = [];
  (function walk(item) {
    list.push(item);
    (item.children || []).forEach(walk);
  })(root);
  return list.indexOf(node);
}

function openDialog(name) {
  const win = env.win;
  if (name === "table & media") return win.SlidesTableMedia.openDialog({ titleFallback: "Table and media" });
  if (name === "object model") return win.GBSlidesOMDialog.makeDialog("slides-om-title", "Object model");
  if (name === "charts") return win.GBSlidesCharts.ui.openDialog({});
  return win.GBSlidesMasters.openDialog({});
}

function overlayOf(name, api) {
  if (name === "charts" || name === "masters") return api.root.parentNode;
  return api.overlay;
}

function closeDialog(name, api) {
  if (name === "object model") return api.dismiss(false);
  if (typeof api.close === "function") return api.close();
}

function inWindow(current, overlay) {
  return !!overlay && overlay.parentNode === current.host && current.windowEl.contains(overlay);
}

/* ---- run ---------------------------------------------------------------- */

function main() {
  const html = fs.readFileSync(SLIDES_HTML, "utf8");
  check(/04d_dialog_layer\.js/.test(html), "slides.html loads 04d_dialog_layer.js");
  const index = html.indexOf("04d_dialog_layer.js");
  DIALOG_MODULES.forEach(function (item) {
    const at = html.indexOf("slides/modules/" + item.file);
    check(at > index, item.file + " loads after the dialog layer", { at: at, layer: index });
  });

  DIALOG_MODULES.forEach(function (item) {
    const source = fs.readFileSync(path.join(MODULES, item.file), "utf8");
    check(/layer\.open\(/.test(source), item.file + " mounts through the dialog layer");
    check(/window\.GBSlidesDialogLayer/.test(source), item.file + " detects the layer without breaking the partial-only mount");
  });

  CSS.forEach(function (item) {
    const source = fs.readFileSync(path.join(SUITE, "slides", item.file), "utf8");
    const rule = source.slice(source.indexOf(item.cls + " {"));
    const body = rule.slice(0, rule.indexOf("}"));
    check(/position:\s*fixed/.test(body), item.cls + " stays viewport-fixed");
    check(/inset:\s*0/.test(body), item.cls + " still covers the canvas");
  });

  const current = makeEnv();
  const kb = current.win.GBKeyboard;
  check(!!kb, "the real keyboard precedence module is loaded");
  check(!!current.win.GBSlidesDialogLayer, "the dialog layer module is loaded");
  check(current.win.GBSlidesDialogLayer.host() === current.host,
    "the dialog layer mounts where the AI dialog does");

  /* Open in fullscreen: every toolbar dialog lands in the AI dialog's host. */
  ["table & media", "object model", "masters", "charts"].forEach(function (name) {
    const api = openDialog(name);
    const overlay = overlayOf(name, api);
    check(inWindow(current, overlay), name + " mounts inside the fullscreen window", {
      host: overlay && overlay.parentNode && overlay.parentNode.id
    });
    check(current.doc.body.children.indexOf(overlay) < 0,
      name + " is no longer a direct child of body");
    check(orderIndex(current.app, current.host) > orderIndex(current.app, current.canvas),
      name + " paints after the canvas in the same stacking context");
    check(kb.topDialog() === (api.root || api.box),
      name + " is the topmost keyboard scope");
    closeDialog(name, api);
    check(overlay.parentNode === null, name + " leaves the host on close");
    check(current.host.children.length === 0, name + " leaves no overlay behind");
  });

  /* Escape closes the topmost dialog only; the shell never sees the key. */
  const stm = openDialog("table & media");
  const charts = openDialog("charts");
  const stmOverlay = overlayOf("table & media", stm);
  const chartsOverlay = overlayOf("charts", charts);
  check(current.win.GBSlidesDialogLayer.depth() === 2, "two dialogs are stacked");
  fire(current.doc.body, "keydown", key("Escape"));
  check(chartsOverlay.parentNode === null, "Escape closes the topmost dialog");
  check(stmOverlay.parentNode === current.host, "Escape leaves the lower dialog open");
  check(current.shell.escaped === 0, "Escape never reaches the shell fullscreen/window handler");
  fire(current.doc.body, "keydown", key("Escape"));
  check(stmOverlay.parentNode === null, "the next Escape closes the lower dialog");
  check(current.shell.escaped === 0, "the second Escape also stays inside the dialogs");
  fire(current.doc.body, "keydown", key("Escape"));
  check(current.shell.escaped === 1, "once the stack is empty Escape returns to the shell");
  check(current.win.GBSlidesDialogLayer.depth() === 0, "the stack is empty after dismissal");

  /* A dialog above ours (the AI dialog) keeps Escape via GBKeyboard. */
  const lower = openDialog("table & media");
  const lowerOverlay = overlayOf("table & media", lower);
  const above = El("div");
  above.setAttribute("role", "dialog");
  above.setAttribute("aria-modal", "true");
  current.host.appendChild(above);
  kb.registerOverlay(above);
  /* The higher dialog (the AI dialog) closes itself and traps the key. */
  current.win.addEventListener("keydown", function (event) {
    if (event.key !== "Escape" || kb.topDialog() !== above) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    kb.unregisterOverlay(above);
    above.remove();
  }, true);
  fire(current.doc.body, "keydown", key("Escape"));
  check(lowerOverlay.parentNode === current.host, "a higher dialog keeps Escape from the toolbar dialog");
  check(above.parentNode === null, "the higher dialog closed itself");
  check(current.shell.escaped === 1, "the deferred Escape never reached the shell");
  fire(current.doc.body, "keydown", key("Escape"));
  check(lowerOverlay.parentNode === null, "Escape closes the toolbar dialog once it is topmost");
  check(kb.topDialog() === null, "closing unregisters the keyboard scope");

  /* Dismissal restores focus to the opener. */
  const trigger = El("button");
  current.app.appendChild(trigger);
  trigger.focus();
  const focused = openDialog("object model");
  check(current.doc.activeElement !== trigger, "opening moves focus into the dialog");
  closeDialog("object model", focused);
  check(current.doc.activeElement === trigger, "closing restores focus to the opener");

  /* Leaving fullscreen dismisses every stacked overlay (CSS fallback). */
  openDialog("table & media");
  openDialog("object model");
  openDialog("charts");
  check(current.host.children.length === 3, "three overlays are stacked before exit");
  exitFullscreen(current);
  check(current.host.children.length === 0, "leaving fullscreen removes every overlay");
  check(current.doc.body.children.length === 1, "no overlay is orphaned on body");
  check(current.win.GBSlidesDialogLayer.depth() === 0, "leaving fullscreen empties the stack");
  check(kb.topDialog() === null, "leaving fullscreen clears the keyboard scope");

  /* The Fullscreen API path: document.fullscreenElement ends the session. */
  current.doc.fullscreenElement = current.windowEl;
  current.windowEl.className = "window-element-glass window-fullscreen-active";
  const apiDialog = openDialog("masters");
  const apiOverlay = overlayOf("masters", apiDialog);
  check(inWindow(current, apiOverlay), "the API fullscreen window still mounts in the host");
  exitFullscreen(current);
  check(apiOverlay.parentNode === null, "leaving API fullscreen dismisses the dialog");
  check(current.win.GBSlidesDialogLayer.isFullscreen() === false, "the layer sees the window is windowed");

  /* A fullscreenchange without a class mutation (browser-initiated exit). */
  current.doc.fullscreenElement = current.windowEl;
  current.windowEl.className = "window-element-glass window-fullscreen-active";
  const changeDialog = openDialog("charts");
  const changeOverlay = overlayOf("charts", changeDialog);
  current.doc.fullscreenElement = null;
  fire(current.doc, "fullscreenchange", {});
  check(changeOverlay.parentNode === null, "a browser fullscreenchange also dismisses the dialog");
  check(current.host.children.length === 0, "the fullscreenchange path leaves no overlay behind");

  /* Outside fullscreen the layer still mounts in the same host. */
  current.windowEl.className = "window-element-glass";
  const windowed = openDialog("object model");
  check(inWindow(current, overlayOf("object model", windowed)),
    "windowed dialogs use the same host");
  closeDialog("object model", windowed);

  console.log("issue_3884_slides_fullscreen_dialogs_offline: " + passed + " passed, " + failed + " failed");
  process.exit(failed === 0 ? 0 : 1);
}

main();
