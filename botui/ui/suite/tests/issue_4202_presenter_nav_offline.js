#!/usr/bin/env node
"use strict";

/*
 * #4202 — offline regression for Slides Presenter View navigation, focus and
 * pre-show summary.
 *
 * Covers the production retest failures:
 *  1. GBSlidesDelivery.jump() must mount a virtualized-rail target before
 *     clicking it (the delegated thumbnail click handler lives on the host).
 *  2. Presenter dock Next and ArrowRight must advance current/next/audience
 *     from slide 60/120.
 *  3. Escape/Exit must restore focus to #presenterBtn when the opener left
 *     focus on BODY.
 *  4. The open presentation model must be exposed so the presenter summary
 *     lists unsupported morph/sound transitions and video media.
 *
 * Run: node botui/ui/suite/tests/issue_4202_presenter_nav_offline.js
 */

const fs = require("fs");
const path = require("path");
const H = require("./shared_ui_harness.js");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "slides", "modules");
const INIT = path.join(MODULES, "99_init.js");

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

function findByText(node, text) {
  if (!node) return null;
  if (node.textContent === text) return node;
  const children = node.children || [];
  for (let i = 0; i < children.length; i += 1) {
    const found = findByText(children[i], text);
    if (found) return found;
  }
  return null;
}

function makePresenterSandbox() {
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

  const host = doc.createElement("div");
  host.id = "sidebar-thumbs";
  host.setAttribute("data-window-total", "120");
  doc.body.appendChild(host);

  const nodes = [];
  for (let index = 0; index < 120; index += 1) {
    const node = doc.createElement("div");
    node.className = "sl-thumb";
    node.setAttribute("data-index", String(index));
    node.setAttribute("data-slide", String(index));
    node.setAttribute("data-thumb-key", "s" + (index + 1));
    node.setAttribute("data-page-width", "960");
    node.setAttribute("data-page-height", "540");
    node.isConnected = index < 11;
    nodes.push(node);
  }
  const state = {
    active: true,
    host: host,
    records: nodes.map(function (node, index) {
      return { node: node, index: index, key: "s" + (index + 1) };
    })
  };
  const scrollCalls = [];
  window.GBSlidesThumbWindow = {
    stateOf: function (candidate) { return candidate === host ? state : null; },
    railNodes: function () {
      return state.records.map(function (record) { return record.node; });
    },
    isActive: function (candidate) { return candidate === host; },
    scrollToIndex: function (candidate, index) {
      scrollCalls.push(index);
      state.records.forEach(function (record, at) {
        record.node.isConnected = at === index;
      });
      return { index: index, start: index, end: index + 1 };
    }
  };

  ["51_delivery_state.js", "54_delivery_sections.js", "56_delivery_rehearsal.js", "59_delivery_init.js"]
    .forEach(function (name) {
      H.load(path.join("slides", "modules", name), sandbox);
    });

  const D = window.GBSlidesDelivery;
  nodes.forEach(function (node, index) {
    node.click = function () {
      if (!node.isConnected) return;
      canvas.setAttribute("data-slide-id", String(index));
      canvas.setAttribute("data-slide-key", "s" + (index + 1));
      D.notifySlideChanged();
    };
  });
  D.renderScene = function (targetHost, target, options) {
    const info = options && options.info ? options.info : D.resolveSlide(target);
    if (!targetHost || !info) return false;
    targetHost.textContent = info.key;
    targetHost.setAttribute("data-slide-key", info.key);
    targetHost.setAttribute("data-slide-index", String(info.index));
    return true;
  };
  D.preloadScene = function (target, callback) {
    if (typeof callback === "function") callback(true);
    return true;
  };

  function dispatchKey(key) {
    const event = {
      key: key,
      target: doc.body,
      preventDefault: function () {},
      stopPropagation: function () {}
    };
    (doc._listeners.keydown || []).slice().forEach(function (handler) { handler(event); });
  }

  return {
    doc: doc,
    window: window,
    D: D,
    canvas: canvas,
    host: host,
    nodes: nodes,
    state: state,
    presenterBtn: presenterBtn,
    scrollCalls: scrollCalls,
    dispatchKey: dispatchKey
  };
}

async function main() {
  const env = makePresenterSandbox();
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = {
    id: "deck-4202",
    slides: [
      { id: "s1", elements: [] },
      { id: "s2", transition: { transition_type: "morph", sound: true, duration: 500 }, elements: [] },
      { id: "s3", elements: [{ id: "vid3", element_type: "video", content: { src: "x" } }] }
    ]
  };

  check(D.slideCount() === 120, "virtualized deck reports 120 slides");
  check(D.jump(59) === true, "jump(59) reports navigation");
  check(env.scrollCalls.indexOf(59) >= 0, "jump(59) scrolls the virtualized rail to mount slide 60");
  check(env.canvas.getAttribute("data-slide-id") === "59", "jump(59) moves the canvas to slide 60");
  check(env.canvas.getAttribute("data-slide-key") === "s60", "jump(59) lands on stable key s60");

  env.doc.activeElement = env.doc.body;
  D.presenter.start({ from: "current", presenter: true });
  check(D.presenter.isActive(), "presenter mode opens on the current slide");
  check(D.presenter.current() && D.presenter.current().index === 59, "presenter starts at slide 60/120");
  const counter = env.doc.getElementById("sd-presenter-counter");
  const summary = env.doc.getElementById("sd-presenter-summary");
  check(counter && counter.textContent === "Slide 60 / 120", "counter reads Slide 60 / 120");
  check(summary && summary.textContent.indexOf("Unsupported transitions: 1") >= 0,
    "pre-show summary lists the unsupported morph/sound transition");
  check(summary && summary.textContent.indexOf("Unsupported media: 1") >= 0,
    "pre-show summary lists the video media on slide 3");
  check(summary && summary.textContent !== "Ready to present",
    "pre-show summary is not the plain ready message");

  const root = env.doc.getElementById("sd-presenter-mode");
  const nextButton = findByText(root, "Next");
  check(!!nextButton, "presenter dock exposes the Next button");
  if (nextButton) nextButton.click();
  await delay(5);
  check(D.presenter.current() && D.presenter.current().index === 60,
    "dock Next advances presenter to slide 61/120");
  check(counter && counter.textContent === "Slide 61 / 120", "counter advances after dock Next");
  const audience = env.doc.getElementById("sd-presenter-audience");
  check(audience && audience.getAttribute("data-slide-index") === "60",
    "audience output advances with dock Next");
  check(audience && audience.getAttribute("data-slide-key") === "s61",
    "audience output uses the stable key after dock Next");

  env.dispatchKey("ArrowRight");
  await delay(5);
  check(D.presenter.current() && D.presenter.current().index === 61,
    "ArrowRight advances presenter to slide 62/120");
  check(counter && counter.textContent === "Slide 62 / 120", "counter advances after ArrowRight");
  check(audience && audience.getAttribute("data-slide-index") === "61",
    "audience output advances with ArrowRight");
  check(audience && audience.getAttribute("data-slide-key") === "s62",
    "audience output uses the stable key after ArrowRight");

  env.dispatchKey("Escape");
  check(!D.presenter.isActive(), "Escape closes presenter mode");
  check(env.doc.activeElement === env.presenterBtn,
    "Escape restores focus to #presenterBtn instead of BODY");

  const initSource = fs.readFileSync(INIT, "utf8");
  check(initSource.indexOf("window.__SLIDES_CURRENT_DECK__ = presentation") >= 0 &&
    initSource.indexOf("window.__SLIDES_PRESENTATION__ = presentation") >= 0,
  "opening a deck exposes the presentation model for the presenter summary");

  if (failures.length) {
    console.error("#4202 presenter navigation checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4202 presenter navigation checks passed: " + passed);
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
