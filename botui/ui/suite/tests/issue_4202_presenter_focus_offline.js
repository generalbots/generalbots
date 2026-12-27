#!/usr/bin/env node
"use strict";

/*
 * #4202 — offline regression for Presenter View focus restoration.
 *
 * Covers the verify6 production failure (issuecomment-8060879396) where a
 * click-launched Presenter View left focus on document BODY after Escape or
 * the Exit button because fullscreen exit/popup close is asynchronous and the
 * invoking control was not captured explicitly.
 *
 * Run: node botui/ui/suite/tests/issue_4202_presenter_focus_offline.js
 */

const fs = require("fs");
const path = require("path");
const H = require("./shared_ui_harness.js");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "slides", "modules");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function delay(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms); });
}

function allButtons(node, out) {
  const list = out || [];
  if (!node) return list;
  if (String(node.tagName || "").toUpperCase() === "BUTTON") list.push(node);
  const children = node.children || [];
  for (let i = 0; i < children.length; i += 1) allButtons(children[i], list);
  return list;
}

function findMenuButton(doc, text) {
  return allButtons(doc.body).filter(function (button) {
    return button.textContent === text &&
      (" " + button.className + " ").indexOf(" sd-btn-menu ") >= 0;
  })[0] || null;
}

function makeFocusSandbox(options) {
  const opts = options || {};
  const doc = H.makeDocument();
  doc.readyState = "loading";
  const sandbox = H.makeSandbox(doc);
  const window = sandbox.raw;

  const canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  canvas.setAttribute("data-slide-key", "s1");
  canvas.setAttribute("data-page-width", "960");
  canvas.setAttribute("data-page-height", "540");
  doc.body.appendChild(canvas);

  const presenterBtn = doc.createElement("button");
  presenterBtn.id = "presenterBtn";
  presenterBtn.textContent = "Presenter View";
  doc.body.appendChild(presenterBtn);

  const toolsBtn = doc.createElement("button");
  toolsBtn.id = "slDeliveryToolsBtn";
  toolsBtn.textContent = "Delivery tools";
  doc.body.appendChild(toolsBtn);

  const presentBtn = doc.createElement("button");
  presentBtn.id = "slidesPresentBtn";
  presentBtn.textContent = "Present";
  doc.body.appendChild(presentBtn);

  const host = doc.createElement("div");
  host.id = "sidebar-thumbs";
  host.setAttribute("data-window-total", "3");
  doc.body.appendChild(host);

  const nodes = [];
  for (let index = 0; index < 3; index += 1) {
    const node = doc.createElement("div");
    node.className = "sl-thumb";
    node.setAttribute("data-index", String(index));
    node.setAttribute("data-slide", String(index));
    node.setAttribute("data-thumb-key", "s" + (index + 1));
    node.setAttribute("data-page-width", "960");
    node.setAttribute("data-page-height", "540");
    node.isConnected = true;
    doc.body.appendChild(node);
    nodes.push(node);
  }
  window.GBSlidesThumbWindow = {
    stateOf: function () { return null; },
    railNodes: function () { return nodes.slice(); },
    isActive: function () { return false; },
    scrollToIndex: function () { return null; }
  };

  ["51_delivery_state.js", "54_delivery_sections.js", "56_delivery_rehearsal.js", "59_delivery_init.js"]
    .forEach(function (name) {
      H.load(path.join("slides", "modules", name), sandbox);
    });
  H.load(path.join("slides", "modules", "04_events.js"), sandbox);

  const D = window.GBSlidesDelivery;
  window.getSlidesPresentationId = function () { return "deck-4202-focus"; };
  nodes.forEach(function (node, index) {
    node.click = function () {
      canvas.setAttribute("data-slide-id", String(index));
      canvas.setAttribute("data-slide-key", "s" + (index + 1));
      D.notifySlideChanged();
    };
  });
  D.renderScene = function (targetHost, target, renderOptions) {
    const info = renderOptions && renderOptions.info ? renderOptions.info : D.resolveSlide(target);
    if (!targetHost || !info) return false;
    targetHost.textContent = "SCENE " + info.key;
    targetHost.setAttribute("data-slide-key", info.key);
    targetHost.setAttribute("data-slide-index", String(info.index));
    return true;
  };
  D.preloadScene = function (target, callback) {
    if (typeof callback === "function") callback(true);
    return true;
  };
  window.fetch = function () { return Promise.resolve({ ok: true }); };
  D.captions = { apply: function () {} };
  D.recording = { resume: function () {} };

  let popup = null;
  let popupDoc = null;
  if (opts.popup) {
    popupDoc = H.makeDocument();
    popup = {
      document: popupDoc,
      closed: false,
      focusedCount: 0,
      close: function () { this.closed = true; },
      focus: function () { this.focusedCount += 1; }
    };
    window.open = function () { return popup; };
  } else {
    window.open = function () { return null; };
  }

  D.init();

  function dispatchKey(key) {
    const event = {
      key: key,
      target: doc.body,
      preventDefault: function () {},
      stopPropagation: function () {}
    };
    (doc._listeners.keydown || []).slice().forEach(function (handler) { handler(event); });
  }
  function dispatchFullscreenChange() {
    (doc._listeners.fullscreenchange || []).slice().forEach(function (handler) {
      handler({ type: "fullscreenchange" });
    });
  }

  return {
    doc: doc, sandbox: sandbox, window: window, D: D, canvas: canvas,
    nodes: nodes, presenterBtn: presenterBtn, toolsBtn: toolsBtn,
    presentBtn: presentBtn, popup: popup, popupDoc: popupDoc,
    dispatchKey: dispatchKey, dispatchFullscreenChange: dispatchFullscreenChange
  };
}

function presenterExitButton(doc) {
  return allButtons(doc.getElementById("sd-presenter-mode")).filter(function (button) {
    return button.textContent === "Exit presentation";
  })[0] || null;
}

async function presenterButtonClickAndBothExitPaths() {
  const env = makeFocusSandbox();
  const D = env.D;

  // The click handler must capture #presenterBtn explicitly even when the
  // browser left activeElement on BODY or another control.
  env.doc.activeElement = env.presentBtn;
  env.presenterBtn.click();
  check(D.presenter.isActive(), "toolbar Presenter View click opens presenter mode");
  env.doc.activeElement = env.doc.body;
  env.dispatchKey("Escape");
  check(!D.presenter.isActive(), "Escape closes click-launched Presenter View");
  check(env.doc.activeElement === env.presenterBtn,
    "Escape restores focus to clicked #presenterBtn instead of BODY/previous focus");

  // Dock Exit presentation button must restore the same invoker.
  env.doc.activeElement = env.doc.body;
  env.presenterBtn.click();
  const exitBtn = presenterExitButton(env.doc);
  check(!!exitBtn, "presenter dock exposes Exit presentation");
  env.doc.activeElement = env.doc.body;
  if (exitBtn) exitBtn.click();
  check(!D.presenter.isActive(), "Exit presentation closes click-launched Presenter View");
  check(env.doc.activeElement === env.presenterBtn,
    "Exit presentation restores focus to clicked #presenterBtn");

  // API/deck start without an invoker keeps the #presenterBtn fallback.
  env.doc.activeElement = env.doc.body;
  D.presenter.start({ from: "current", presenter: false, fullscreen: false });
  env.doc.activeElement = env.doc.body;
  env.dispatchKey("Escape");
  check(env.doc.activeElement === env.presenterBtn,
    "API/deck start from BODY falls back to #presenterBtn");

  // Keyboard/toolbar start through GBSlidesStartPresent forwards the invoker.
  env.doc.activeElement = env.doc.body;
  env.window.GBSlidesStartPresent({
    from: "current", presenter: false, fullscreen: false,
    invoker: env.presentBtn
  });
  env.doc.activeElement = env.doc.body;
  env.dispatchKey("Escape");
  check(env.doc.activeElement === env.presentBtn,
    "GBSlidesStartPresent forwards invoker for toolbar/keyboard start");
}

async function toolsMenuRestoresToolsButton() {
  const env = makeFocusSandbox();
  const D = env.D;

  env.doc.activeElement = env.doc.body;
  env.toolsBtn.click();
  let menuBtn = findMenuButton(env.doc, "Presenter View");
  check(!!menuBtn, "Delivery tools menu exposes Presenter View item");
  env.doc.activeElement = env.doc.body;
  if (menuBtn) menuBtn.click();
  check(D.presenter.isActive(), "tools menu Presenter View opens presenter mode");
  env.doc.activeElement = env.doc.body;
  env.dispatchKey("Escape");
  check(env.doc.activeElement === env.toolsBtn,
    "Escape from tools-launched Presenter View restores #slDeliveryToolsBtn");

  env.doc.activeElement = env.doc.body;
  env.toolsBtn.click();
  menuBtn = findMenuButton(env.doc, "Present from current slide");
  check(!!menuBtn, "Delivery tools menu exposes Present from current slide");
  env.doc.activeElement = env.doc.body;
  if (menuBtn) menuBtn.click();
  check(D.presenter.isActive(), "tools menu Present from current opens presenter mode");
  const exitBtn = presenterExitButton(env.doc);
  env.doc.activeElement = env.doc.body;
  if (exitBtn) exitBtn.click();
  check(!D.presenter.isActive(), "Exit closes tools-launched presenter mode");
  check(env.doc.activeElement === env.toolsBtn,
    "Exit from tools-launched presenter restores #slDeliveryToolsBtn");
}

async function fullscreenExitRestoresFocusAfterSettles() {
  const env = makeFocusSandbox();
  const D = env.D;

  env.doc.activeElement = env.doc.body;
  env.presenterBtn.click();
  const root = D.presenter.root();
  let exitCalls = 0;
  let resolveExit = null;
  env.doc.fullscreenElement = root;
  env.doc.exitFullscreen = function () {
    exitCalls += 1;
    env.doc.fullscreenElement = null;
    // Chromium drops focus to BODY while leaving fullscreen.
    env.doc.activeElement = env.doc.body;
    return new Promise(function (resolve) { resolveExit = resolve; });
  };

  env.dispatchKey("Escape");
  check(exitCalls === 1, "Escape requests document.exitFullscreen once");
  check(env.doc.activeElement === env.doc.body,
    "focus restoration waits for asynchronous fullscreen exit");
  if (resolveExit) resolveExit();
  await delay(0);
  check(env.doc.activeElement === env.presenterBtn,
    "focus restored to #presenterBtn after fullscreen exit resolves");
  check(!D.presenter.isActive(), "presenter is closed after async fullscreen exit");

  // Event-only fullscreen exit (no promise) also restores after change event.
  env.doc.activeElement = env.doc.body;
  env.presenterBtn.click();
  env.doc.fullscreenElement = D.presenter.root();
  env.doc.exitFullscreen = function () {
    exitCalls += 1;
    return undefined;
  };
  env.dispatchKey("Escape");
  check(env.doc.activeElement === env.doc.body,
    "focus not forced onto a hidden outside control before fullscreenchange");
  env.doc.fullscreenElement = null;
  env.doc.activeElement = env.doc.body;
  env.dispatchFullscreenChange();
  check(env.doc.activeElement === env.presenterBtn,
    "fullscreenchange restores focus to #presenterBtn without a promise");
}

async function popupAudienceDoesNotStealOrLoseFocus() {
  const env = makeFocusSandbox({ popup: true });
  const D = env.D;

  env.doc.activeElement = env.doc.body;
  env.presenterBtn.click();
  check(D.presenter.isActive(), "Presenter View opens with audience popup allowed");
  check(D.presenter.audienceMode() === "window", "audience popup window opens");
  check(env.popup && env.popup.focusedCount === 0,
    "audience popup does not steal focus from presenter controls");
  env.doc.activeElement = env.doc.body;
  env.dispatchKey("Escape");
  check(env.popup && env.popup.closed === true, "Escape closes the audience popup");
  check(env.doc.activeElement === env.presenterBtn,
    "Escape restores #presenterBtn even after closing the audience popup");

  // Simulate the browser focusing BODY just after popup close; deferred retry
  // must still put focus back on the invoking control.
  env.doc.activeElement = env.doc.body;
  env.presenterBtn.click();
  const exitBtn = presenterExitButton(env.doc);
  env.doc.activeElement = env.doc.body;
  if (exitBtn) exitBtn.click();
  check(env.doc.activeElement === env.presenterBtn,
    "Exit restores #presenterBtn with audience popup open");
  env.doc.activeElement = env.doc.body;
  H.flush(env.sandbox, 3);
  check(env.doc.activeElement === env.presenterBtn,
    "deferred retry restores #presenterBtn if popup close clobbers focus to BODY");
}

async function staticEntryPointContracts() {
  const init = fs.readFileSync(path.join(MODULES, "99_init.js"), "utf8");
  check(init.indexOf("returnFocus: button") >= 0 && init.indexOf("invoker: button") >= 0,
    "toolbar Present click passes the clicked button as return focus");
  check(init.indexOf("returnFocus: invoker") >= 0 && init.indexOf("invoker: invoker") >= 0,
    "F5 keyboard Present passes the active/target invoker as return focus");

  const events = fs.readFileSync(path.join(MODULES, "04_events.js"), "utf8");
  check(events.indexOf("startOptions.returnFocus = options.returnFocus") >= 0 &&
    events.indexOf("startOptions.invoker = options.invoker") >= 0,
  "GBSlidesStartPresent forwards returnFocus/invoker to presenter.start");

  const delivery = fs.readFileSync(path.join(MODULES, "59_delivery_init.js"), "utf8");
  check(delivery.indexOf("returnFocus: presenterButton") >= 0,
    "#presenterBtn click explicitly records its invoking button");
  check(delivery.indexOf("tools(toolsButton)") >= 0 &&
    delivery.indexOf("menuInvoker || byId(\"slDeliveryToolsBtn\")") >= 0,
  "tools menu records #slDeliveryToolsBtn as the return focus");
  check(delivery.indexOf("win.focus()") === -1,
    "audience popup no longer focuses itself over the presenter window");
  check(delivery.indexOf("fullscreenchange") >= 0,
    "focus restoration waits for fullscreenchange/exitFullscreen");
}

async function main() {
  await presenterButtonClickAndBothExitPaths();
  await toolsMenuRestoresToolsButton();
  await fullscreenExitRestoresFocusAfterSettles();
  await popupAudienceDoesNotStealOrLoseFocus();
  await staticEntryPointContracts();
  if (failures.length) {
    console.error("#4202 presenter focus checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4202 presenter focus checks passed: " + passed);
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
