"use strict";

var env = require("./00_env");
var h = env.h;

var CANVAS_MODULES = [
  "canvas/modules/01_canvas_state_events.js",
  "canvas/modules/02_canvas_render.js",
  "canvas/modules/03_canvas_tools.js",
  "canvas/modules/04_canvas_export_api.js",
];

function makeCanvas(extra) {
  var blobs = [];
  var links = [];
  var rasterCalls = [];
  var doc = h.makeDocument({ readyState: "complete" });
  var originalGet = doc.getElementById;
  doc.getElementById = function (id) {
    if (id === "canvas-app-root" || id === "mini-map-canvas") return null;
    return originalGet(id);
  };
  var originalCreate = doc.createElement;
  doc.createElement = function (tag) {
    var el = originalCreate(tag);
    if (String(tag).toLowerCase() === "a") links.push(el);
    return el;
  };

  var ctx = new Proxy({}, {
    get: function (target, prop) {
      if (prop in target) return target[prop];
      return function () {};
    },
    set: function (target, prop, value) {
      target[prop] = value;
      return true;
    },
  });

  function FakeBlob(parts, options) {
    this.parts = parts;
    this.type = options && options.type;
  }

  var stubs = {
    addEventListener: function () {},
    removeEventListener: function () {},
    Blob: FakeBlob,
    Uint8Array: Uint8Array,
    atob: function (value) { return Buffer.from(value, "base64").toString("binary"); },
    URL: {
      createObjectURL: function (blob) { blobs.push(blob); return "blob:captured"; },
      revokeObjectURL: function () {},
    },
    GBArtifactExport: {
      rasterise: function (svg, options) {
        rasterCalls.push({ svg: svg, options: options });
        return Promise.resolve({
          width: 120,
          height: 80,
          toDataURL: function () { return "data:image/jpeg;base64,QUJD"; },
        });
      },
    },
  };
  if (extra) Object.keys(extra).forEach(function (key) { stubs[key] = extra[key]; });

  var sandbox = env.baseSandbox(doc, env.makeStore(), stubs);
  var app = {};
  sandbox._canvasApp = app;
  env.loadAll(sandbox, CANVAS_MODULES);
  h.assert(!!app, "canvas modules did not initialise _canvasApp");

  var canvas = originalGet("main-canvas");
  canvas.width = 120;
  canvas.height = 80;
  app.canvas = canvas;
  app.ctx = ctx;

  return {
    app: app,
    doc: doc,
    sandbox: sandbox,
    blobs: blobs,
    links: links,
    rasterCalls: rasterCalls,
  };
}

function draw(ctx, tool, from, to) {
  ctx.app.selectTool(tool);
  ctx.app.handleMouseDown({ button: 0, clientX: from[0], clientY: from[1] });
  ctx.app.handleMouseUp({ clientX: to[0], clientY: to[1] });
}

module.exports = {
  makeCanvas: makeCanvas,
  draw: draw,
};
