#!/usr/bin/env node
"use strict";

/*
 * #4190/#4191/#4192 — offline regression for the Slides canvas target
 * resolver, partial element writes and authored-page Fit.
 *
 * Run: node botui/ui/suite/tests/issue_4190_slides_canvas_scene_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../..");
var MOD = function (name) { return path.join(ROOT, "botui/ui/suite/slides/modules", name); };
var passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function node(tag) {
  return {
    tagName: String(tag || "DIV").toUpperCase(),
    nodeType: 1,
    dataset: {},
    style: {},
    children: [],
    parentNode: null,
    attrs: {},
    value: "",
    className: "",
    id: "",
    isConnected: true,
    getAttribute: function (name) {
      if (name === "class") return this.className;
      return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
    },
    setAttribute: function (name, value) { this.attrs[name] = String(value); },
    addEventListener: function () {},
    removeEventListener: function () {},
    appendChild: function (child) {
      if (child.parentNode) child.parentNode.removeChild(child);
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    removeChild: function (child) {
      var at = this.children.indexOf(child);
      if (at >= 0) this.children.splice(at, 1);
      if (child.parentNode === this) child.parentNode = null;
      return child;
    },
    insertBefore: function (child, reference) {
      if (child.parentNode) child.parentNode.removeChild(child);
      var at = reference ? this.children.indexOf(reference) : -1;
      if (at < 0) at = this.children.length;
      this.children.splice(at, 0, child);
      child.parentNode = this;
      return child;
    },
    remove: function () {
      if (this.parentNode) this.parentNode.removeChild(this);
      this.isConnected = false;
    },
    contains: function (other) {
      var current = other;
      while (current) {
        if (current === this) return true;
        current = current.parentNode;
      }
      return false;
    },
    closest: function (selector) {
      var current = this;
      while (current) {
        if (selector.indexOf(".sl-canvas-scroll") >= 0 && current.className.indexOf("sl-canvas-scroll") >= 0) return current;
        if (selector.indexOf(".sl-canvas") >= 0 && current.className.indexOf("sl-canvas") >= 0) return current;
        current = current.parentNode;
      }
      return null;
    },
    querySelector: function (selector) {
      return this.querySelectorAll(selector)[0] || null;
    },
    querySelectorAll: function (selector) {
      var out = [];
      var self = this;
      function visit(container) {
        (container.children || []).forEach(function (child) {
          if (matches(child, selector)) out.push(child);
          visit(child);
        });
      }
      visit(self);
      return out;
    }
  };
}

function matches(el, selector) {
  if (selector.indexOf(".") === 0 && selector.indexOf(" ") < 0 && selector.indexOf("[") < 0) {
    var cls = selector.slice(1);
    return (" " + el.className + " ").indexOf(" " + cls + " ") >= 0;
  }
  if (selector.indexOf("[data-id=") >= 0) {
    var m = /\[data-id="([^"]+)"\]/.exec(selector);
    return el.dataset && el.dataset.id === m[1];
  }
  if (selector.indexOf(".sl-handles-container") >= 0) {
    return (" " + el.className + " ").indexOf(" sl-handles-container ") >= 0;
  }
  return false;
}

/* 1. #4190 target resolver: a thumbnail with the same data-id earlier in the
 * document never wins over the focused window's editable canvas. */
var thumb = node("div");
thumb.id = "thumb-element";
thumb.className = "sl-element";
thumb.dataset.id = "el_1";

var canvas = node("div");
canvas.id = "slide-canvas";
canvas.className = "sl-canvas";
canvas.dataset.slideId = "0";
canvas.dataset.pageWidth = "720";
canvas.dataset.pageHeight = "540";

var editable = node("div");
editable.className = "sl-element";
editable.dataset.id = "el_1";
editable.dataset.type = "text";
editable.dataset.rotation = "15";
editable.style.left = "72px";
editable.style.top = "115px";
editable.style.width = "180px";
editable.style.height = "40px";
editable.offsetWidth = 180;
editable.offsetHeight = 40;
canvas.appendChild(editable);

var focused = node("div");
focused.className = "window-element-glass window-focused";
focused.querySelector = function (selector) {
  return selector === "#slide-canvas" ? canvas : null;
};
focused.querySelectorAll = function () { return []; };
focused.contains = function (target) { return target === canvas || canvas.contains(target); };

var doc = {
  readyState: "complete",
  querySelector: function (selector) {
    if (selector.indexOf("window-focused") >= 0) return focused;
    if (selector === "#slide-canvas") return canvas;
    if (selector.indexOf(".sl-element") >= 0) return thumb;
    return null;
  },
  querySelectorAll: function () { return []; },
  getElementById: function (id) { return id === "slide-canvas" ? canvas : null; },
  contains: function (target) { return target === thumb || target === canvas || focused.contains(target); },
  createElement: function (tag) { return node(tag); },
  addEventListener: function () {},
  body: node("body")
};

var requests = [];
var win = {
  document: doc,
  addEventListener: function () {},
  removeEventListener: function () {},
  setTimeout: function (fn) { fn(); return 1; },
  clearTimeout: function () {},
  console: { log: function () {}, warn: function () {}, error: function () {} },
  fetch: function (url, options) {
    requests.push({ url: url, body: JSON.parse(options.body) });
    return Promise.resolve({ ok: true, status: 200 });
  },
  getSlidesPresentationId: function () { return "deck-1"; },
  gbT: function (key, fallback) { return fallback || key; }
};
win.window = win;
var context = vm.createContext(win);
["01_state.js", "02_handles.js", "03_canvas.js"].forEach(function (file) {
  vm.runInContext(fs.readFileSync(MOD(file), "utf8"), context, { filename: file });
});
var SlideCanvas = context.SlideCanvas;
check(SlideCanvas.elementById("el_1") === editable,
  "elementById resolves the focused canvas copy, never the thumbnail");
check(SlideCanvas.activeCanvas() === canvas, "activeCanvas picks the editable canvas");
check(doc.querySelector('[data-id="el_1"]') === thumb,
  "precondition: a document-wide lookup still finds the thumbnail first");

/* 2. #4191 partial write: moving sends x/y only, never rounded DOM width. */
requests = [];
SlideCanvas.persistElement(editable, null, { x: true });
check(requests.length === 1, "one drag write");
check(requests[0].body.x === 72 && requests[0].body.y === undefined,
  "a horizontal move sends only x");
check(requests[0].body.width === undefined && requests[0].body.height === undefined &&
  requests[0].body.rotation === undefined,
  "unchanged geometry is not serialized");

/* 3. #4190 handles live on an unclipped canvas layer, not inside the element. */
SlideCanvas.addHandles(editable);
var overlay = canvas.querySelectorAll(".sl-handles-container")[0];
check(!!overlay && overlay.parentNode === canvas,
  "selection handles are mounted on the canvas layer");
check(editable.children.indexOf(overlay) < 0,
  "the element's own clipping does not contain the handles");
check(overlay.style.left === "72px" && overlay.style.width === "180px" &&
  overlay.style.transform === "rotate(15deg)",
  "the layer tracks the stored rectangle and rotation");

/* 4. #4192 Fit uses the authored 4:3 page size and both viewport axes. */
var zoomDoc = {
  readyState: "complete",
  addEventListener: function () {},
  getElementById: function () { return null; },
  createElement: function (tag) { return node(tag); },
  querySelector: function () { return zoomCanvas; }
};
var host = node("div");
host.className = "sl-canvas-scroll";
host.clientWidth = 408;
host.clientHeight = 588;
var zoomCanvas = node("div");
zoomCanvas.id = "slide-canvas";
zoomCanvas.className = "sl-canvas";
zoomCanvas.dataset.pageWidth = "720";
zoomCanvas.dataset.pageHeight = "540";
host.appendChild(zoomCanvas);
zoomDoc.body = node("body");
var zoomWin = {
  document: zoomDoc,
  innerWidth: 1024,
  innerHeight: 768,
  addEventListener: function () {},
  setTimeout: function (fn) { fn(); return 1; },
  clearTimeout: function () {},
  SlideCanvas: { activeCanvas: function () { return zoomCanvas; } },
  gbT: function (key, fallback) { return fallback || key; }
};
zoomWin.window = zoomWin;
vm.runInNewContext(fs.readFileSync(MOD("04e_zoom.js"), "utf8"), zoomWin, { filename: "04e_zoom.js" });
var zoom = zoomWin.GBSlidesZoom;
check(!!zoom, "GBSlidesZoom is exposed");
var scale = zoom.fit();
check(Math.abs(scale - 0.5) < 0.001,
  "Fit chooses the smaller of width and height ratios for a 720x540 page, got " + scale);
check(zoomCanvas.style.width === "720px" && zoomCanvas.style.height === "540px",
  "the scene keeps its authored page dimensions");
zoom.setZoom(1);
check(zoomCanvas.style.zoom === "1", "100% sets zoom to exactly 1");
zoom.zoomBy(1.1);
check(Math.abs(Number(zoomCanvas.style.zoom) - 1.1) < 0.0001,
  "+ zooms from the displayed scale");
check(zoomCanvas.style.transform === "none",
  "zoom never overwrites element transforms");

/* 5. #4194 the download path reads fidelity before handing over the file. */
var toolbar = fs.readFileSync(MOD("08_toolbar.js"), "utf8");
check(toolbar.indexOf("x-gb-pptx-fidelity") >= 0 &&
  toolbar.indexOf("before the browser starts the download") >= 0,
  "the export path inspects fidelity before starting the download");
check(toolbar.indexOf("confirmDegradedDownload") >= 0 &&
  toolbar.indexOf("exportFilename") >= 0,
  "degraded downloads are confirmed and default to the deck name");

console.log("issue_4190_slides_canvas_scene_offline: " + passed + " checks passed");
