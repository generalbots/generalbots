"use strict";

var assert = require("assert");
var fs = require("fs");
var path = require("path");

var SUITE = path.join(__dirname, "..");
var GEOMETRY = path.join(SUITE, "designer-inline-geometry.js");
var HIERARCHY = path.join(SUITE, "designer-inline-hierarchy.js");
var GUIDES = path.join(SUITE, "designer-inline-guides.js");
var PROPERTIES = path.join(SUITE, "designer-inline-properties.js");
var NODES = path.join(SUITE, "designer-inline-nodes.js");
var HTML = path.join(SUITE, "designer.html");
var CSS = path.join(SUITE, "designer-partials", "03_guides.css");
var G = require(GEOMETRY);

var passed = 0;
function check(condition, message) {
  assert.ok(condition, message);
  passed += 1;
}
function read(file) { return fs.readFileSync(file, "utf8"); }
function lines(source) { return source.split("\n").length; }
function count(source, needle) { return source.split(needle).length - 1; }

function test(name, fn) {
  try {
    fn();
    console.log("ok - " + name);
  } catch (error) {
    console.error("not ok - " + name);
    throw error;
  }
}

test("snaps same edges and centres within the threshold", function () {
  var target = [{ x: 100, y: 100, w: 100, h: 50 }];
  var edge = G.snap({ x: 104, y: 132, w: 100, h: 50 }, target, 6);
  check(edge.x && edge.x.delta === -4 && edge.x.at === 100, "left edge snaps to the neighbour left edge");
  check(!edge.y, "rows outside the threshold do not snap");
  var centre = G.snap({ x: 106, y: 250, w: 88, h: 50 }, target, 6);
  check(centre.x && centre.x.kind === "center" && centre.x.delta === 0, "centre snaps to the neighbour centre");
});

test("snaps to canvas centre and reports the canvas line", function () {
  var canvas = [{ x: 0, y: 0, w: 1000, h: 800, canvas: true }];
  var hit = G.snap({ x: 443, y: 100, w: 120, h: 80 }, canvas, 6);
  check(hit.x && hit.x.canvas === true && hit.x.at === 500 && hit.x.delta === -3, "canvas centre line is marked");
  check(!hit.y, "vertical centre does not drag the row into a horizontal guide");
});

test("threshold is honoured", function () {
  var hit = G.snap({ x: 104, y: 132, w: 100, h: 50 }, [{ x: 100, y: 100, w: 100, h: 50 }], 3);
  check(!hit.x && !hit.y, "a 4px offset is outside a 3px threshold");
});

test("align keeps locked entries and rounds the rest", function () {
  var entries = [
    { box: { x: 10, y: 10, w: 100, h: 50 } },
    { box: { x: 200, y: 100, w: 100, h: 50 } },
    { box: { x: 50, y: 200, w: 80, h: 40 }, locked: true }
  ];
  assert.deepStrictEqual(G.align(entries, "left").map(function (p) { return p.x; }), [10, 10, 50]);
  passed += 1;
  assert.deepStrictEqual(G.align(entries, "right").map(function (p) { return p.x; }), [200, 200, 50]);
  passed += 1;
  assert.deepStrictEqual(G.align(entries, "center").map(function (p) { return p.x; }), [105, 105, 50]);
  passed += 1;
  assert.deepStrictEqual(G.align(entries, "top").map(function (p) { return p.y; }), [10, 10, 200]);
  passed += 1;
  assert.deepStrictEqual(G.align(entries, "bottom").map(function (p) { return p.y; }), [190, 190, 200]);
  passed += 1;
  assert.deepStrictEqual(G.align(entries, "middle").map(function (p) { return p.y; }), [100, 100, 200]);
  passed += 1;
});

test("clamp and union keep a dragged group inside the canvas", function () {
  var size = { w: 3000, h: 2000 };
  var top = G.clamp({ x: -20, y: 1950, w: 180, h: 90 }, size);
  check(top.x === 0 && top.y === 1910, "negative x clamps to the canvas edge");
  var corner = G.clamp({ x: 2950, y: 100, w: 180, h: 90 }, size);
  check(corner.x === 2820 && corner.y === 100, "group cannot leave the right edge");
  var area = G.union([{ x: 10, y: 10, w: 100, h: 50 }, { x: 200, y: 100, w: 100, h: 50 }]);
  check(area.x === 10 && area.y === 10 && area.w === 290 && area.h === 140, "union covers every selected box");
});

test("shipped designer wiring uses the geometry module", function () {
  var html = read(HTML);
  var hierarchy = read(HIERARCHY);
  var guides = read(GUIDES);
  var properties = read(PROPERTIES);
  var nodes = read(NODES);
  var css = read(CSS);
  var geometryAt = html.indexOf("/suite/designer-inline-geometry.js");
  var guidesAt = html.indexOf("/suite/designer-inline-guides.js");
  var propertiesAt = html.indexOf("/suite/designer-inline-properties.js");
  check(geometryAt !== -1 && geometryAt < guidesAt && guidesAt < propertiesAt, "designer.html loads geometry -> guides -> properties");
  check(count(html, "/suite/designer-inline-geometry.js") === 1, "geometry is injected exactly once");
  check(hierarchy.indexOf("syncToolbar") !== -1 && hierarchy.indexOf("button.disabled") !== -1, "align toolbar mirrors the selection");
  check(hierarchy.indexOf("data-active") !== -1 && guides.indexOf("ev.altKey") !== -1, "toolbar state and snap bypass are wired");
  check(guides.indexOf("GBDesignerHierarchy") !== -1, "guides delegate hierarchy rendering to its module");
  check(guides.indexOf("window.GBDesignerProperties.refresh") !== -1, "drag refreshes the precise geometry fields");
  check(properties.indexOf('data-geo="x"') !== -1 && properties.indexOf('data-geo="h"') !== -1, "X/Y/W/H fields are rendered");
  check(properties.indexOf("MIN_W") !== -1 && properties.indexOf("GBDesignerProperties") !== -1, "geometry clamps and API are present");
  check(nodes.indexOf("nodeEl.style.width = node.w") !== -1, "custom sizes survive a re-render");
  check(css.indexOf('.designer-align-btn:disabled') !== -1 && css.indexOf('data-active="false"') !== -1, "disabled align buttons have styles");
});

test("all locale catalogs keep the guide and geometry keys", function () {
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  locales.forEach(function (locale) {
    var file = path.join(__dirname, "..", "..", "..", "..", "botlib", "locales", locale, "suite-designer.ftl");
    var catalog = read(file);
    ["designer-align-title", "designer-geometry", "designer-lock", "designer-align-needs-selection"].forEach(function (key) {
      check(catalog.indexOf(key + " =") !== -1, locale + " must define " + key);
    });
  });
});

test("new modules stay inside the 450-line and no-CDN budgets", function () {
  [GEOMETRY, HIERARCHY, GUIDES, PROPERTIES, NODES].forEach(function (file) {
    var source = read(file);
    check(lines(source) <= 450, path.basename(file) + " exceeds 450 lines");
    check(!/^[ \t]*(?:const|let)\s/m.test(source) || path.basename(file) === "designer-inline-nodes.js",
      path.basename(file) + " must not add top-level const/let bindings");
    check(!/<script[^>]+src=["']https?:/i.test(source), path.basename(file) + " must not load a CDN");
  });
});

console.log("designer align/properties self-test: " + passed + " checks passed");
