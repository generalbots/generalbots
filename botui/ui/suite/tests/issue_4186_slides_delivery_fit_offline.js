#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline delivery-scene fitting checks for presenter previews and
 * audience surfaces. The scene must subtract host padding, preserve the
 * authored page aspect ratio inside the fitted box and centre via its host,
 * not scale to the padded border box or rely on a 16:9-only frame.
 *
 * Run: node botui/ui/suite/tests/issue_4186_slides_delivery_fit_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const SHOWS = path.join(ROOT, "botui/ui/suite/slides/modules/53_delivery_shows.js");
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

function FakeNode(tag) {
  this.nodeType = 1;
  this.tagName = String(tag || "div").toUpperCase();
  this.className = "";
  this.style = {};
  this.attributes = {};
  this.children = [];
  this.childNodes = this.children;
  this.parentNode = null;
  this.textContent = "";
}
FakeNode.prototype.setAttribute = function (name, value) {
  this.attributes[name] = String(value);
  if (name === "class") this.className = String(value);
};
FakeNode.prototype.getAttribute = function (name) {
  if (name === "class") return this.className;
  return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
};
FakeNode.prototype.removeAttribute = function (name) { delete this.attributes[name]; };
FakeNode.prototype.hasAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name);
};
FakeNode.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};
FakeNode.prototype.removeChild = function (child) {
  const index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  child.parentNode = null;
  return child;
};
FakeNode.prototype.cloneNode = function (deep) {
  const copy = new FakeNode(this.tagName);
  copy.className = this.className;
  copy.style = Object.assign({}, this.style);
  copy.attributes = Object.assign({}, this.attributes);
  copy.textContent = this.textContent;
  if (deep) this.children.forEach(function (child) {
    copy.appendChild(child.cloneNode(true));
  });
  return copy;
};
FakeNode.prototype.querySelectorAll = function () { return []; };
FakeNode.prototype.querySelector = function () { return null; };

function makeHost(rect, padding) {
  const host = new FakeNode("div");
  host.className = "host";
  host._rect = { left: 0, top: 0, width: rect.width, height: rect.height };
  host.clientWidth = rect.width;
  host.clientHeight = rect.height;
  host._computed = {
    paddingLeft: (padding || 0) + "px",
    paddingRight: (padding || 0) + "px",
    paddingTop: (padding || 0) + "px",
    paddingBottom: (padding || 0) + "px"
  };
  host.getBoundingClientRect = function () { return this._rect; };
  return host;
}

function boot(pageWidth, pageHeight) {
  const scene = new FakeNode("div");
  scene.className = "sl-scene";
  scene.setAttribute("data-slide-key", "slide-1");
  const sceneChild = new FakeNode("div");
  scene.appendChild(sceneChild);
  const doc = {
    createElement: function (tag) { return new FakeNode(tag); },
    getElementById: function (id) {
      return id === "slide-canvas" ? scene : null;
    },
    querySelector: function () { return null; }
  };
  const info = {
    key: "slide-1", index: 0, deck: "deck", revision: "rev",
    pageWidth: pageWidth, pageHeight: pageHeight
  };
  const window = {
    document: doc,
    getComputedStyle: function (node) { return node && node._computed ? node._computed : {}; },
    GBSlidesDelivery: {
      deck: function () { return "deck"; },
      revision: function () { return "rev"; },
      deckVersion: function () { return "deck:rev"; },
      currentSlide: function () { return 0; },
      resolveSlide: function () { return info; },
      reducedMotion: function () { return false; },
      sceneFor: function () {
        return { node: scene, width: pageWidth, height: pageHeight, info: info };
      }
    }
  };
  window.window = window;
  const sandbox = vm.createContext(window);
  vm.runInContext(fs.readFileSync(SHOWS, "utf8"), sandbox, { filename: "53_delivery_shows.js" });
  return { window: window, D: window.GBSlidesDelivery, info: info };
}

function assertFit(label, pageWidth, pageHeight, rect, padding, expectedW, expectedH) {
  const env = boot(pageWidth, pageHeight);
  const host = makeHost(rect, padding);
  const ok = env.D.renderScene(host, env.info, { info: env.info });
  check(ok === true, label + " renders the scene");
  const viewport = host.children[0];
  const stage = viewport && viewport.children[0];
  check(!!viewport && !!stage, label + " builds viewport and stage");
  const width = parseFloat(viewport.style.width);
  const height = parseFloat(viewport.style.height);
  check(Math.abs(width - expectedW) < 0.05 && Math.abs(height - expectedH) < 0.05,
    label + " fits " + width.toFixed(2) + "x" + height.toFixed(2) +
    " inside expected " + expectedW.toFixed(2) + "x" + expectedH.toFixed(2));
  check(width <= rect.width - padding * 2 + 0.05 &&
    height <= rect.height - padding * 2 + 0.05,
    label + " never exceeds the host content box");
  check(viewport.style.maxWidth === "100%" && viewport.style.maxHeight === "100%",
    label + " keeps the fitted viewport bounded to its host");
  check(viewport.style.aspectRatio === pageWidth + " / " + pageHeight,
    label + " preserves the authored page aspect ratio");
  const scaleMatch = /scale\(([0-9.]+)\)/.exec(stage.style.transform || "");
  const scale = scaleMatch ? parseFloat(scaleMatch[1]) : NaN;
  check(isFinite(scale) && scale > 0 &&
    Math.abs(pageWidth * scale - width) < 0.05 &&
    Math.abs(pageHeight * scale - height) < 0.05,
    label + " scales the authored page into the fitted viewport");
}

function main() {
  // 16:9 page in a 1440x900 presenter audience host with 16px padding.
  assertFit("16:9 audience", 960, 540, { width: 1440, height: 900 }, 16,
    (1440 - 32), (1440 - 32) * 540 / 960);
  // 4:3 page in the same host fits by height and stays 4:3.
  assertFit("4:3 audience", 720, 540, { width: 1440, height: 900 }, 16,
    (900 - 32) * 720 / 540, (900 - 32));
  // Small presenter preview frame (no padding) fits by height.
  assertFit("preview frame", 960, 540, { width: 191, height: 107 }, 0,
    107 * 960 / 540, 107);
  // Audience popup 960x540 with no padding fits exactly.
  assertFit("audience popup", 960, 540, { width: 960, height: 540 }, 0, 960, 540);
  // Square deck in a landscape phone/narrow stage fits by height/width.
  assertFit("square narrow", 400, 400, { width: 320, height: 500 }, 8, 304, 304);

  if (failures.length) {
    console.error("#4186 delivery fit checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4186 delivery fit checks passed: " + passed);
}

main();
