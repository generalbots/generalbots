#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline layout/fit regression for Slides in windowed desktop,
 * laptop-short and narrow 640px containers. Loads the real fit module against
 * clipped geometry and asserts the CSS contracts that keep the stage bounded,
 * the drawer reachable and Present visible.
 * Run: node botui/ui/suite/tests/issue_4186_slides_layout_fit_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const SLIDES = path.join(SUITE, "slides");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(name) { return fs.readFileSync(path.join(SLIDES, name), "utf8"); }

const html = read("slides.html");
const baseCss = read("slides.css");
const mobileCss = read("slides-mobile.css");
const sidebarCss = read("slides-sidebar.css");
const zoomSource = read("modules/04e_zoom.js");
const overflowSource = read("modules/08_toolbar_overflow.js");
const mobileSource = read("modules/99_mobile.js");

function rect(left, top, width, height) {
  return {
    left: left,
    top: top,
    right: left + width,
    bottom: top + height,
    width: width,
    height: height
  };
}

function makeNode(tag, options) {
  const opts = options || {};
  const node = {
    tagName: String(tag || "div").toUpperCase(),
    style: {},
    dataset: opts.dataset || {},
    attributes: opts.attributes || {},
    className: opts.className || "",
    parentElement: opts.parentElement || null,
    _rect: opts.rect || rect(0, 0, 0, 0),
    _closest: opts.closest || {},
    _computed: opts.computed || {},
    getBoundingClientRect() { return this._rect; },
    setAttribute(name, value) { this.attributes[name] = String(value); },
    getAttribute(name) { return this.attributes[name] === undefined ? null : this.attributes[name]; },
    addEventListener() {},
    closest(selector) {
      if (this._closest && Object.prototype.hasOwnProperty.call(this._closest, selector)) {
        return this._closest[selector];
      }
      return null;
    },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    classList: {
      toggle() {},
      add() {},
      remove() {},
      contains() { return false; }
    }
  };
  return node;
}

function loadFit(geometry) {
  const body = makeNode("body");
  const documentElement = makeNode("html");
  const app = makeNode("div", {
    rect: geometry.app,
    computed: { overflow: "hidden", overflowX: "hidden", overflowY: "hidden" },
    parentElement: body
  });
  const content = makeNode("div", {
    rect: geometry.content,
    computed: { overflow: "hidden", overflowX: "hidden", overflowY: "hidden" },
    parentElement: app,
    closest: { ".slides-app, [data-gb-app='slides']": app }
  });
  const view = makeNode("div", {
    rect: geometry.content,
    computed: { overflow: "visible", overflowX: "visible", overflowY: "visible" },
    parentElement: content,
    dataset: { presentationId: "deck-4186" }
  });
  const host = makeNode("div", {
    rect: geometry.host,
    computed: {
      overflow: "auto",
      overflowX: "auto",
      overflowY: "auto",
      paddingTop: (geometry.padding || 24) + "px",
      paddingRight: (geometry.padding || 24) + "px",
      paddingBottom: (geometry.padding || 24) + "px",
      paddingLeft: (geometry.padding || 24) + "px"
    },
    parentElement: view,
    closest: {
      ".slides-content": content,
      ".slides-app, [data-gb-app='slides']": app
    }
  });
  const canvas = makeNode("div", {
    rect: rect(0, 0, geometry.pageWidth || 720, geometry.pageHeight || 540),
    dataset: {
      pageWidth: String(geometry.pageWidth || 720),
      pageHeight: String(geometry.pageHeight || 540)
    },
    parentElement: host,
    closest: {
      ".sl-canvas-scroll": host,
      ".sl-canvas-container": host,
      ".sl-view[data-presentation-id]": view
    }
  });
  const zoomPct = makeNode("button");
  const fitBtn = makeNode("button");

  const doc = {
    readyState: "complete",
    body: body,
    documentElement: documentElement,
    addEventListener() {},
    getElementById(id) {
      if (id === "slZoomPct") return zoomPct;
      if (id === "slZoomFitBtn") return fitBtn;
      return null;
    },
    querySelector(selector) {
      if (selector === "#slide-canvas" || selector === ".sl-canvas") return canvas;
      if (selector === "#slZoomPct") return zoomPct;
      if (selector === "#slZoomFitBtn") return fitBtn;
      return null;
    },
    querySelectorAll() { return []; }
  };
  const sandbox = {
    document: doc,
    innerWidth: geometry.viewportWidth,
    innerHeight: geometry.viewportHeight,
    getComputedStyle(node) { return node._computed || {}; },
    setTimeout() { return 0; },
    clearTimeout() {},
    requestAnimationFrame(fn) { fn(); return 0; },
    addEventListener() {},
    console: console,
    Math: Math,
    Number: Number,
    parseFloat: parseFloat,
    isFinite: isFinite,
    String: String,
    SlideCanvas: {
      scale: 1,
      pageWidth: 720,
      pageHeight: 540,
      activeCanvas() { return canvas; }
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(zoomSource, sandbox, { filename: "04e_zoom.js" });
  return { sandbox: sandbox, canvas: canvas, host: host, content: content, api: sandbox.GBSlidesZoom };
}

function assertFit(label, geometry, expectations) {
  const fit = loadFit(geometry);
  check(!!fit.api && typeof fit.api.fitScale === "function", label + " exposes fitScale");
  const space = fit.api.availableSpace(fit.canvas);
  const page = fit.api.pageDims(fit.canvas);
  const scale = fit.api.fitScale(fit.canvas);
  const drawnW = page.width * scale;
  const drawnH = page.height * scale;
  check(drawnH <= expectations.visibleHeight + 0.5,
    label + " fitted canvas height " + drawnH.toFixed(2) + " stays inside visible height " + expectations.visibleHeight);
  check(drawnW <= expectations.visibleWidth + 0.5,
    label + " fitted canvas width " + drawnW.toFixed(2) + " stays inside visible width " + expectations.visibleWidth);
  check(drawnW > 0 && drawnH > 0 &&
    Math.abs((drawnW / drawnH) - (page.width / page.height)) < 0.0001,
    label + " preserves authored page aspect ratio");
  check(scale >= 0.25 && scale <= 1.2,
    label + " keeps a readable fit scale (" + scale.toFixed(3) + ")");
  check(Math.abs(space.width - (expectations.visibleWidth)) < 6,
    label + " available width matches visible stage");
  check(Math.abs(space.height - (expectations.visibleHeight)) < 6,
    label + " available height matches visible stage");
  fit.api.fit();
  check(fit.canvas.style.zoom === String(Math.max(0.1, Math.min(scale, 4))),
    label + " fit writes scale through style.zoom");
  check(fit.canvas.style.width === page.width + "px" &&
    fit.canvas.style.height === page.height + "px",
    label + " fit keeps logical page dimensions");
}

// 1) Windowed desktop shell: content 864x315 while the fragment's inline
// min-height:60vh tries to make the scroll host 588px tall.
assertFit("windowed desktop 1064x514", {
  viewportWidth: 1440,
  viewportHeight: 900,
  app: rect(196, 153, 1064, 514),
  content: rect(396, 352, 864, 315),
  host: rect(396, 352, 864, 588),
  padding: 24,
  pageWidth: 720,
  pageHeight: 540
}, { visibleWidth: 864 - 48 - 4, visibleHeight: 315 - 48 - 4 });

// 2) Laptop-short shell: content 745x190.
assertFit("laptop 945x399", {
  viewportWidth: 1280,
  viewportHeight: 720,
  app: rect(196, 153, 945, 399),
  content: rect(396, 362, 745, 190),
  host: rect(396, 362, 745, 588),
  padding: 12,
  pageWidth: 960,
  pageHeight: 540
}, { visibleWidth: 745 - 24 - 4, visibleHeight: 190 - 24 - 4 });

// 3) Narrow 640 full height: canvas fits width and height inside the stage.
assertFit("narrow 640x800", {
  viewportWidth: 640,
  viewportHeight: 800,
  app: rect(0, 34, 640, 740),
  content: rect(0, 130, 640, 644),
  host: rect(0, 130, 640, 644),
  padding: 12,
  pageWidth: 720,
  pageHeight: 540
}, { visibleWidth: 640 - 24 - 4, visibleHeight: 644 - 24 - 4 });

// CSS contracts: bounded stage, compact/short chrome, reachable drawer and
// Present control, scrollable rail/Files panel.
check(/\.slides-app\s*\{[^}]*height:\s*100%[^}]*min-height:\s*0[^}]*overflow:\s*hidden/s.test(baseCss),
  "slides app clamps to the window height");
check(/#slides-app \.slides-content\s*\{[^}]*overflow:\s*hidden\s*!important/s.test(baseCss),
  "slides content does not scroll the canvas below the fold");
check(/#slides-app \.slides-content > \.sl-view\s*\{[^}]*display:\s*flex[^}]*flex-direction:\s*column[^}]*min-height:\s*0/s.test(baseCss),
  "slide view fills the bounded stage as a flex column");
check(/#slides-app \.slides-content \.sl-canvas-container,\s*#slides-app \.slides-content \.sl-canvas-scroll\s*\{[^}]*min-height:\s*0\s*!important/s.test(baseCss),
  "scroll host overrides fragment inline min-height:60vh");
check(/#slides-app \.slides-content \.sl-canvas-container,\s*#slides-app \.slides-content \.sl-canvas-scroll\s*\{[^}]*overflow:\s*auto\s*!important/s.test(baseCss),
  "manual zoom remains scrollable inside the stage");

check(/@container gb-office \(max-width: 760px\) or \(max-height: 480px\)/.test(mobileCss),
  "compact container contract remains");
check(/@container gb-office \(max-height: 560px\)/.test(mobileCss),
  "short windowed container query exists");
check((mobileCss.match(/#slides-app > \.sl-file-start-actions\s*\{\s*display:\s*none\s*!important;/g) || []).length >= 2,
  "duplicate start-action row is hidden in compact and short containers");
check(/\.slides-doc-identity\s*\{[^}]*flex:\s*1 1 0;[^}]*min-width:\s*0/s.test(mobileCss),
  "document identity shrinks instead of pushing Present offscreen");
check(/\.slides-doc-actions\s*\{[^}]*flex:\s*0 0 auto/s.test(mobileCss),
  "document actions keep Present and Undo/Redo/Share visible");
check(/\.slides-present-btn\s*\{[^}]*flex:\s*0 0 auto/s.test(mobileCss) &&
  /\.slides-present-btn\s*\{[^}]*min-height:\s*44px/s.test(mobileCss),
  "Present keeps a 44px touch target in compact layout");
check(/\.slides-toolbar \.toolbar-left\s*\{\s*flex:\s*0 0 auto;/s.test(mobileCss) &&
  /\.slides-toolbar \.toolbar-center\s*\{\s*flex:\s*1 1 auto;\s*min-width:\s*0;/s.test(mobileCss),
  "compact toolbar lets command strip use the available width");
check(/\.slides-main > \.slides-sidebar\s*\{[^}]*max-height:\s*100%[^}]*visibility:\s*hidden/s.test(mobileCss) &&
  /\.slides-main\.sidebar-open > \.slides-sidebar\s*\{\s*transform:\s*translateY\(0\);\s*\}/.test(mobileCss) &&
  /#slides-app \.slides-main\.sidebar-open > \.slides-sidebar\s*\{[^}]*visibility:\s*visible/s.test(mobileCss),
  "narrow sidebar drawer is capped, hidden when closed and visible when open");
check(/\.slides-main > \.slides-sidebar\s*\{[^}]*max-height:\s*100%[^}]*overflow-y:\s*auto/s.test(baseCss),
  "viewport-phone drawer also caps and scrolls inside the stage");
check(/\.slides-sidebar \.sidebar-content\s*\{[^}]*min-height:\s*0[^}]*overscroll-behavior:\s*contain/s.test(sidebarCss) &&
  /\.slides-sidebar \.sidebar-tabs\s*\{[^}]*position:\s*sticky/s.test(sidebarCss),
  "slide rail and Files panel scroll with sticky tabs");
check(sidebarCss.indexOf(".slides-sidebar .sl-file-actions") >= 0 &&
  /overflow-x:\s*auto/.test(sidebarCss),
  "Files action toolbar stays within the drawer width");

check(/id="slidesPresentBtn"[^>]*hx-post="\/api\/slides\/presenter\/start"/.test(html),
  "Present control stays wired in the document bar");
check(/toggle\.id = "slidesSidebarToggle"/.test(mobileSource) &&
  /aria-expanded/.test(mobileSource) &&
  /Escape/.test(mobileSource),
  "sidebar toggle is keyboard and touch accessible");
check(/function isDrawerWidth\(root, main\)/.test(overflowSource) &&
  /rect\.width <= 760/.test(overflowSource),
  "File button opens the drawer by container width, not only viewport width");
check(/window\.GBSlidesZoom\.fit\(\)/.test(mobileSource),
  "touch fit delegates to the shared stage-aware Fit implementation");

if (failures.length) {
  console.error("FAILED " + failures.length + " of " + (passed + failures.length) + " checks");
  process.exit(1);
}
console.log("PASS " + passed + " checks");
