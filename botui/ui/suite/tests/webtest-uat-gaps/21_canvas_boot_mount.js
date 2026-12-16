"use strict";

var env = require("./00_env");
var h = env.h;

var CANVAS_MODULES = [
  "canvas/modules/01_canvas_state_events.js",
  "canvas/modules/02_canvas_render.js",
  "canvas/modules/03_canvas_tools.js",
  "canvas/modules/04_canvas_export_api.js",
];

function ctxProxy() {
  return new Proxy({}, {
    get: function (target, prop) { return prop in target ? target[prop] : function () {}; },
    set: function (target, prop, value) { target[prop] = value; return true; },
  });
}

function mountSandbox(visible) {
  var doc = h.makeDocument({ readyState: "complete", missingIds: ["canvas-boot-error", "canvas-boot-retry"] });
  var canvas = doc.getElementById("main-canvas");
  canvas.getContext = function () { return ctxProxy(); };
  canvas.toDataURL = function () { return "data:image/png;base64,QUJD"; };
  canvas.getBoundingClientRect = function () { return { top: 0, left: 0, right: 200, bottom: 120, width: 200, height: 120 }; };
  var originalGet = doc.getElementById;
  doc.getElementById = function (id) {
    if (id === "main-canvas" && !visible.value) return null;
    if (id === "mini-map-canvas" || id === "collaborators-list") return null;
    return originalGet(id);
  };
  var originalCreate = doc.createElement;
  doc.createElement = function (tag) {
    var el = originalCreate(tag);
    if (String(tag).toLowerCase() === "canvas") {
      el.getContext = function () { return ctxProxy(); };
      el.toDataURL = function () { return "data:image/png;base64,QUJD"; };
    }
    return el;
  };
  var sandbox = env.baseSandbox(doc, env.makeStore(), {
    addEventListener: function () {},
    removeEventListener: function () {},
  });
  env.loadAll(sandbox, CANVAS_MODULES);
  return { sandbox: sandbox, doc: doc, canvas: canvas, app: sandbox._canvasApp };
}

h.test("[UAT:CANVAS-01] first open mounts, draws and saves without a reload", function () {
  var mount = mountSandbox({ value: true });
  var app = mount.app;
  // #3425 regression: these optional modules load after the canvas partial in
  // the shipped app. Boot must still bind pointer input when they are absent.
  h.assert(typeof app.renderLayers !== "function", "fixture should not load the layers module");
  h.assert(app._booted === true, "boot did not bind the mounted canvas");
  h.assert(app.canvas === mount.canvas, "boot did not use the mounted #main-canvas");
  h.assert((mount.canvas.listenerCount.pointerdown || []).length === 1, "pointerdown was not attached once");

  app.selectTool("rectangle");
  app.handleMouseDown({ button: 0, clientX: 20, clientY: 20 });
  app.handleMouseUp({ clientX: 80, clientY: 60 });
  h.assert(app.elements.length === 1 && app.elements[0].type === "rectangle",
    "a rectangle was not drawn on first open");

  app.saveCanvas();
  h.assert(mount.doc.getElementById("save-status").textContent === "Saved ✓",
    "save did not report the saved state");
});

h.test("[UAT:CANVAS-01] boot is idempotent and survives the async htmx partial", function () {
  var visible = { value: false };
  var mount = mountSandbox(visible);
  var app = mount.app;
  h.assert(app._booted !== true, "boot must wait for the partial");

  visible.value = true;
  (mount.doc.__docListeners["htmx:load"] || []).forEach(function (fn) { fn({ type: "htmx:load" }); });
  h.assert(app._booted === true, "htmx:load did not initialise the canvas");
  h.assert((mount.canvas.listenerCount.pointerdown || []).length === 1, "pointerdown was not attached after the partial");

  app.boot();
  app.boot();
  h.assert((mount.canvas.listenerCount.pointerdown || []).length === 1, "boot duplicated the pointer handlers");
});

h.test("[UAT:CANVAS-01] a failed partial shows one explicit retry state", function () {
  var visible = { value: false };
  var mount = mountSandbox(visible);
  var root = mount.doc.getElementById("canvas-app-root");
  mount.app._bootAttempts = mount.app._maxBootAttempts;
  mount.app.boot();
  h.assert(root.getAttribute("data-gb-state") === "error", "the bounded wait did not expose an error state");
  var box = mount.doc.getElementById("canvas-boot-error");
  h.assert(box, "the error state has no message");
  var retry = mount.doc.getElementById("canvas-boot-retry");
  h.assert(retry, "the error state has no Retry action");

  visible.value = true;
  retry.dispatchEvent({ type: "click", target: retry, preventDefault: function () {} });
  h.assert(mount.app._booted === true, "Retry did not bind the canvas after the partial arrived");
  h.assert(!root.getAttribute("data-gb-state"), "the error state was not cleared after recovery");
});
