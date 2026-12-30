#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline presenter accessibility/summary residual checks:
 *  - Presenter View is a modal dialog: initial focus moves inside it, Tab is
 *    trapped, background siblings become inert/aria-hidden and are restored on
 *    exit, and Escape returns focus to the invoker.
 *  - The pre-show summary also discloses preserved unsupported `media` and
 *    `unsupported` (embedded object/OLE) placeholders, not only element_type
 *    video/audio.
 *  - The audience popup re-renders its scene on window resize.
 *
 * Run: node botui/ui/suite/tests/issue_4186_slides_presenter_a11y_offline.js
 */

const fs = require("fs");
const path = require("path");
const H = require("./shared_ui_harness.js");

const SUITE = path.resolve(__dirname, "..");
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

function findButtons(node, out) {
  const list = out || [];
  if (!node) return list;
  if (String(node.tagName || "").toUpperCase() === "BUTTON") list.push(node);
  (node.children || []).forEach(function (child) { findButtons(child, list); });
  return list;
}

function makeEnv(options) {
  const opts = options || {};
  const doc = H.makeDocument();
  doc.readyState = "loading";
  const sandbox = H.makeSandbox(doc);
  const window = sandbox.raw;

  const app = doc.createElement("div");
  app.id = "slides-app";
  app.setAttribute("data-gb-app", "slides");
  app.setAttribute("aria-hidden", "false");
  doc.body.appendChild(app);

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

  const D = window.GBSlidesDelivery;
  window.getSlidesPresentationId = function () { return "deck-4186"; };
  nodes.forEach(function (node, index) {
    node.click = function () {
      canvas.setAttribute("data-slide-id", String(index));
      canvas.setAttribute("data-slide-key", "s" + (index + 1));
      D.notifySlideChanged();
    };
  });
  const renderCalls = [];
  D.renderScene = function (targetHost, target, renderOptions) {
    const info = renderOptions && renderOptions.info ? renderOptions.info : D.resolveSlide(target);
    if (!targetHost || !info) return false;
    renderCalls.push({ host: targetHost.id || targetHost.className, key: info.key });
    targetHost.textContent = "SCENE " + info.key;
    targetHost.setAttribute("data-slide-key", info.key);
    targetHost.setAttribute("data-slide-index", String(info.index));
    return true;
  };
  D.preloadScene = function (target, callback) {
    if (typeof callback === "function") callback(true);
    return true;
  };
  window.fetch = function (url) {
    const parsed = new URL(String(url), "https://example.test");
    if (parsed.pathname.indexOf("/presenter/summary") >= 0) {
      return Promise.resolve({
        ok: true,
        json: function () {
          return Promise.resolve({
            presentation_id: "deck-4186", slides: 3, builds: [], animations: [],
            transitions: [], media: [], timing: [], static_fallback: false
          });
        }
      });
    }
    const index = Number(parsed.searchParams.get("slide_index")) || 0;
    return Promise.resolve({
      ok: true,
      json: function () { return Promise.resolve({ slide_index: index, notes: "Note " + (index + 1) }); }
    });
  };

  let popup = null;
  let popupDoc = null;
  const popupResize = [];
  if (opts.popup) {
    popupDoc = H.makeDocument();
    popup = {
      document: popupDoc,
      closed: false,
      resizeHandlers: popupResize,
      addEventListener: function (type, handler) {
        if (type === "resize") popupResize.push(handler);
      },
      close: function () { this.closed = true; },
      focus: function () {}
    };
    window.open = function () { return popup; };
  } else {
    window.open = function () { return null; };
  }

  function dispatchKey(key, extras) {
    const event = Object.assign({
      key: key,
      target: doc.body,
      preventDefault: function () { this.defaultPrevented = true; },
      stopPropagation: function () { this.propagationStopped = true; }
    }, extras || {});
    (doc._listeners.keydown || []).slice().forEach(function (handler) { handler(event); });
    return event;
  }

  return {
    doc: doc, sandbox: sandbox, window: window, D: D, app: app,
    canvas: canvas, presenterBtn: presenterBtn, nodes: nodes,
    renderCalls: renderCalls, popup: popup, popupDoc: popupDoc,
    popupResize: popupResize, dispatchKey: dispatchKey
  };
}

async function modalityAndFocus() {
  const env = makeEnv();
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = { id: "deck-4186", slides: [{ id: "s1", elements: [] }] };
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;

  env.doc.activeElement = env.presenterBtn;
  D.presenter.start({ from: "current", presenter: true, fullscreen: false });
  await delay(5);

  const root = env.doc.getElementById("sd-presenter-mode");
  const dock = env.doc.getElementById("sd-presenter-dock");
  check(!!root && root.getAttribute("tabindex") === "-1",
    "presenter dialog root is programmatically focusable");
  check(env.app.getAttribute("aria-hidden") === "true" &&
    env.app.getAttribute("inert") !== null,
    "presenter mode hides the editor background from AT and tab order");
  check(env.doc.activeElement && root.contains(env.doc.activeElement) &&
    env.doc.activeElement !== root,
    "opening Presenter View moves focus inside its dock");

  const order = D.presenterInput.focusables(root);
  check(order.length >= 4, "presenter dock exposes focusable controls: " + order.length);
  const first = order[0];
  const last = order[order.length - 1];

  env.doc.activeElement = last;
  const tab = env.dispatchKey("Tab", { shiftKey: false });
  check(tab.defaultPrevented === true && env.doc.activeElement === first,
    "Tab from the last presenter control wraps to the first");

  env.doc.activeElement = first;
  const shiftTab = env.dispatchKey("Tab", { shiftKey: true });
  check(shiftTab.defaultPrevented === true && env.doc.activeElement === last,
    "Shift+Tab from the first presenter control wraps to the last");

  env.doc.activeElement = env.app;
  env.dispatchKey("Tab", { shiftKey: false });
  check(env.doc.activeElement === first,
    "Tab from the inert background moves into the presenter dialog");

  env.doc.activeElement = env.doc.body;
  env.dispatchKey("Escape");
  check(!D.presenter.isActive(), "Escape exits presenter mode");
  check(env.app.getAttribute("aria-hidden") === "false" &&
    env.app.getAttribute("inert") === null,
    "exiting presenter mode restores the editor background attributes");
  check(env.doc.activeElement === env.presenterBtn,
    "exiting presenter mode restores focus to the invoker");
  check(env.doc.activeElement !== first && env.doc.activeElement !== last,
    "focus leaves the hidden presenter controls on exit");
}

async function audienceModeFocus() {
  const env = makeEnv();
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = { id: "deck-4186", slides: [{ id: "s1", elements: [] }] };
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;

  D.presenter.start({ from: "current", presenter: false, fullscreen: false });
  await delay(5);
  const root = env.doc.getElementById("sd-presenter-mode");
  const dock = env.doc.getElementById("sd-presenter-dock");
  check(dock.style.display === "none", "audience Present keeps the presenter dock hidden");
  check(env.doc.activeElement === root,
    "audience Present focuses the modal root when there are no controls");
  root.setAttribute("tabindex", "-1");
  const tab = env.dispatchKey("Tab");
  check(tab.defaultPrevented === true && env.doc.activeElement === root,
    "Tab stays on the audience modal root instead of reaching the editor");
  env.dispatchKey("Escape");
  check(!D.presenter.isActive(), "audience Present exits on Escape");
}

async function summaryDisclosesPreservedMedia() {
  const env = makeEnv();
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = {
    id: "deck-4186",
    slides: [
      {
        id: "s1",
        elements: [{
          id: "media-video", element_type: "media",
          content: { shape_type: "video", alt: "clip.mp4", text: "Video (preserved, read-only)" }
        }]
      },
      {
        id: "s2",
        elements: [{
          id: "ole", element_type: "unsupported",
          content: { shape_type: "embedded_object", text: "Embedded object (preserved)" }
        }]
      },
      {
        id: "s3",
        elements: [{
          id: "photo", element_type: "image",
          content: { src: "data:image/png;base64,AA==", alt: "photo" }
        }]
      }
    ]
  };
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;

  D.presenter.start({ from: "current", presenter: false, fullscreen: false });
  await delay(5);
  const summary = env.doc.getElementById("sd-presenter-summary");
  check(summary && summary.textContent.indexOf("Unsupported media: 2") >= 0,
    "pre-show summary discloses preserved media and embedded objects: " +
    (summary && summary.textContent));
  check(summary && summary.textContent.indexOf("slide 1: video") >= 0 &&
    summary.textContent.indexOf("slide 2: embedded_object") >= 0,
    "pre-show summary names the preserved media slide and kind");
  const counts = summary && summary.getAttribute("data-unsupported-counts");
  check(counts && JSON.parse(counts).media === 2,
    "preserved media counts are exposed for the presenter");
  check(summary && summary.textContent.indexOf("photo") < 0,
    "ordinary images are not reported as unsupported media");
  D.presenter.exit();
}

async function popupResizeRefitsAudience() {
  const env = makeEnv({ popup: true });
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = { id: "deck-4186", slides: [{ id: "s1", elements: [] }] };
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;

  D.presenter.start({ from: "current", presenter: true, fullscreen: false });
  await delay(5);
  check(D.presenter.audienceMode() === "window", "audience popup opens when allowed");
  check(env.popupResize.length === 1,
    "audience popup registers one resize handler for projector/window resizes");
  const before = env.renderCalls.filter(function (call) {
    return call.host === "sd-audience-window";
  }).length;
  env.popupResize[0]();
  const after = env.renderCalls.filter(function (call) {
    return call.host === "sd-audience-window";
  }).length;
  check(after === before + 1,
    "resizing the audience popup re-renders its fitted scene");
  env.popup.closed = true;
  env.popupResize[0]();
  const closedCalls = env.renderCalls.filter(function (call) {
    return call.host === "sd-audience-window";
  }).length;
  check(closedCalls === after,
    "resize of a closed audience popup does not render into stale DOM");
  D.presenter.exit();
}

async function main() {
  await modalityAndFocus();
  await audienceModeFocus();
  await summaryDisclosesPreservedMedia();
  await popupResizeRefitsAudience();
  if (failures.length) {
    console.error("#4186 presenter a11y checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4186 presenter a11y checks passed: " + passed);
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
