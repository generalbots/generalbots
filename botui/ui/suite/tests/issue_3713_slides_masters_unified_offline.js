#!/usr/bin/env node
"use strict";

/*
 * #3713 — one master/layout entry point and one reviewable master inspector.
 *
 * Runs the shipped masters modules (60-65 plus 64b/64c quality review) in a Node
 * vm over the offline slides DOM stub. The acceptance covered here is the
 * master-editing half of the issue:
 *   - the toolbar exposes one Master & Layout entry that opens the unified
 *     inspector (theme, inherited values, apply, layouts, brand, review)
 *   - a 100-slide deck keeps per-slide overrides and mixed themes through one
 *     brand-token change that undo/redo restores as one history operation
 *   - Review finds overflow, content overflow, collisions, low contrast,
 *     missing fonts/media and alignment drift; Ignore filters findings and a
 *     geometry suggestion applies through undo
 *   - 4:3 and 16:9 decks are checked against their own slide bounds
 *
 * Visual comparisons, PPTX/PDF renders and generation limits are not asserted
 * here (see the report for those gaps).
 *
 * Run: node botui/ui/suite/tests/issue_3713_slides_masters_unified_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var dom = require("./webtest-slides-outline/00_dom");

var DOC = dom.document;
var realCreateElement = DOC.createElement;
var SUITE_DIR = path.resolve(__dirname, "..");
var MODULES = path.resolve(SUITE_DIR, "slides", "modules");
var MODULE_RELS = [
  "60_masters_state.js",
  "61_masters_cascade.js",
  "62_masters_dialog.js",
  "63_masters_panels_a.js",
  "64_masters_panels_b.js",
  "64b_masters_review.js",
  "64c_masters_review_dom.js",
  "65_masters_init.js"
];

var passed = 0;
var failed = 0;
var results = [];

function noop() {}

function test(name, fn) {
  try {
    fn();
    passed += 1;
    results.push({ status: "PASS", name: name });
  } catch (error) {
    failed += 1;
    results.push({ status: "FAIL", name: name, error: error.message });
  }
}

function read(rel) {
  return fs.readFileSync(path.join(SUITE_DIR, rel), "utf8");
}

// Firefox exposes HTMLLabelElement.control as a getter-only accessor: assigning
// to it from strict-mode module code throws TypeError. The offline DOM stub is
// made of plain objects, so the regression has to recreate that constraint;
// otherwise a `wrap.control = input` write silently succeeds here and only the
// live browser shows an empty dialog body.
function installReadonlyLabelControl(tag) {
  var label = realCreateElement(tag);
  Object.defineProperty(label, "control", {
    enumerable: true,
    get: function () {
      var found = null;
      label.childNodes.forEach(function (child) {
        if (!found && child.tagName && /^(INPUT|SELECT|TEXTAREA)$/.test(child.tagName)) found = child;
      });
      return found;
    }
  });
  return label;
}

function makeWorld(options) {
  options = options || {};
  DOC.body.textContent = "";
  DOC.activeElement = null;
  DOC.readyState = "complete";
  DOC.addEventListener = noop;
  DOC.removeEventListener = noop;
  DOC.createElement = function (tag) {
    if (options.readonlyLabelControl && String(tag).toLowerCase() === "label") {
      return installReadonlyLabelControl(tag);
    }
    return realCreateElement(tag);
  };

  var toolbar = DOC.createElement("div");
  toolbar.className = "slides-toolbar";
  var button = DOC.createElement("button");
  button.id = "slMastersBtn";
  button.className = "btn-icon";
  button.type = "button";
  toolbar.appendChild(button);
  DOC.body.appendChild(toolbar);

  var storage = new Map();
  var win = {
    gbT: function (key, fallback) { return fallback == null ? key : fallback; },
    localStorage: {
      getItem: function (key) { return storage.has(String(key)) ? storage.get(String(key)) : null; },
      setItem: function (key, value) { storage.set(String(key), String(value)); },
      removeItem: function (key) { storage.delete(String(key)); },
      clear: function () { storage.clear(); }
    },
    __SLIDES_PRESENTATION_ID: "deck-3713",
    getSlidesPresentationId: function () { return "deck-3713"; }
  };
  var context = vm.createContext({
    window: win,
    document: DOC,
    console: { log: noop, warn: noop, error: noop, debug: noop },
    Date: Date,
    Math: Math,
    JSON: JSON
  });
  MODULE_RELS.forEach(function (rel) {
    vm.runInContext(read("slides/modules/" + rel), context, { filename: rel });
  });
  return { win: win, masters: win.GBSlidesMasters, button: button, storage: storage };
}

function track(state, index, options) {
  var slide = { themeId: null, layoutId: null, overrides: {} };
  Object.keys(options || {}).forEach(function (key) { slide[key] = options[key]; });
  state.slides[String(index)] = slide;
  return slide;
}

function byKind(findings, kind) {
  return findings.filter(function (item) { return item.kind === kind; });
}

function one(findings, kind) {
  var rows = byKind(findings, kind);
  assert.strictEqual(rows.length, 1, "expected one " + kind + " finding, got " + rows.length);
  return rows[0];
}

function addAltTheme(M, state, accent) {
  var flat = M.defaultFlat();
  flat["color.accent1"] = accent;
  state.themes.theme_alt = { id: "theme_alt", name: "Alternative", flat: flat };
  return state.themes.theme_alt;
}

// A rendered deck fragment: the review panel must read these nodes, not only
// the `content` a test passes straight to M.review.
function mountDeckContent() {
  var host = DOC.createElement("div");
  host.id = "sidebar-thumbs";
  var rail = DOC.createElement("div");
  rail.className = "sl-thumb-rail";
  host.appendChild(rail);

  var thumb = DOC.createElement("div");
  thumb.className = "sl-thumb";
  thumb.setAttribute("data-index", "1");
  var body = DOC.createElement("div");
  body.className = "sl-element";
  body.setAttribute("data-type", "text");
  body.style.left = "60px";
  body.style.top = "140px";
  body.style.width = "840px";
  body.style.height = "340px";
  body.style.fontSize = "18px";
  body.textContent = new Array(600).join("texto longo localizado ");
  thumb.appendChild(body);
  rail.appendChild(thumb);

  var broken = DOC.createElement("div");
  broken.className = "sl-thumb";
  broken.setAttribute("data-index", "2");
  var picture = DOC.createElement("div");
  picture.className = "sl-element";
  picture.setAttribute("data-type", "image");
  picture.style.left = "120px";
  picture.style.top = "160px";
  picture.style.width = "320px";
  picture.style.height = "200px";
  var img = DOC.createElement("img");
  img.setAttribute("src", "asset://missing-live-image");
  img.complete = true;
  img.naturalWidth = 0;
  picture.appendChild(img);
  broken.appendChild(picture);
  rail.appendChild(broken);

  DOC.body.appendChild(host);
  return host;
}

test("[#3713] one toolbar entry opens the unified master/layout/brand/review inspector", function () {
  var html = read("slides/slides.html");
  assert.strictEqual((html.match(/id="slMastersBtn"/g) || []).length, 1,
    "expected exactly one Master & Layout entry point");
  assert.strictEqual((html.match(/id="masterBtn"/g) || []).length, 0,
    "the redundant server-route master button is still in the toolbar");
  assert(html.indexOf('hx-post="/suite/slides/forms/master"') < 0,
    "the retried server-side master modal is still bound from the toolbar");

  var world = makeWorld();
  var M = world.masters;
  M.state = M.fresh();
  track(M.state, 0);
  world.button.click();

  var overlays = DOC.querySelectorAll(".sm-overlay");
  assert.strictEqual(overlays.length, 1, "one dialog should open");
  var dialog = overlays[0].querySelector(".sm-dialog");
  assert(dialog, "unified dialog missing");
  var sections = dialog.querySelectorAll(".sm-section-title").map(function (node) {
    return node.textContent;
  });
  ["Theme tokens", "Inheritance inspector", "Apply to slides", "Layouts",
    "Brand kit", "Quality review", "Template library"].forEach(function (title) {
    assert(sections.indexOf(title) >= 0, "missing inspector section: " + title);
  });
  assert(dialog.querySelector(".sm-review-list") === null,
    "a clean deck should not render issue rows");
  assert(dialog.textContent.indexOf("No layout, brand or slide content issues detected") >= 0,
    "the clean review state is not explained");

  dialog.querySelector(".sm-dialog-close").click();
  assert.strictEqual(DOC.querySelectorAll(".sm-overlay").length, 0, "dialog did not close");
});

test("[#3713] Firefox read-only label.control still builds every section incl. Review", function () {
  var world = makeWorld({ readonlyLabelControl: true });
  var M = world.masters;
  M.state = M.fresh();
  track(M.state, 0);
  world.button.click();

  var dialog = DOC.querySelector(".sm-dialog");
  assert(dialog, "unified dialog missing");
  var sections = dialog.querySelectorAll(".sm-section-title").map(function (node) {
    return node.textContent;
  });
  ["Theme tokens", "Inheritance inspector", "Apply to slides", "Layouts",
    "Brand kit", "Quality review", "Template library"].forEach(function (title) {
    assert(sections.indexOf(title) >= 0, "missing inspector section: " + title);
  });
  assert(dialog.textContent.indexOf("No layout, brand or slide content issues detected") >= 0,
    "Review did not mount its clean state");
  assert(dialog.querySelector(".sm-local-note"), "local-only notice missing");
  assert(dialog.querySelector(".sm-theme-select"), "theme select was not built");
  assert(dialog.querySelector(".sm-layout-select"), "layout select was not built");

  dialog.querySelector(".sm-dialog-close").click();
  assert.strictEqual(DOC.querySelectorAll(".sm-overlay").length, 0, "dialog did not close");
});

test("[#3713] a 100-slide deck keeps overrides and mixed themes through one undoable brand change", function () {
  var world = makeWorld();
  var M = world.masters;
  var state = M.fresh();
  M.state = state;
  addAltTheme(M, state, "#111111");
  for (var i = 0; i < 100; i += 1) {
    if (i >= 90) track(state, i, { themeId: "theme_alt" });
    else if (i >= 70) track(state, i, { overrides: { "color.accent1": "#eeeeee" } });
    else track(state, i);
  }
  var before = M.resolve(state, "0", "color.accent1").value;
  var affected = M.setMasterToken("theme_default", "color.accent1", "#222222");
  assert.strictEqual(affected.join(","), Array.from({ length: 70 }, function (_v, n) {
    return String(n);
  }).join(","), "only the 70 inheriting slides should be touched");
  for (var j = 70; j < 90; j += 1) {
    assert.strictEqual(M.resolve(state, String(j), "color.accent1").value, "#eeeeee",
      "explicit local override on slide " + j + " changed");
  }
  for (var k = 90; k < 100; k += 1) {
    assert.strictEqual(M.resolve(state, String(k), "color.accent1").value, "#111111",
      "mixed master on slide " + k + " changed");
  }
  assert.strictEqual(M.canUndo(), true, "brand change was not one history operation");
  assert.strictEqual(M.undo(), true, "undo failed");
  assert.strictEqual(M.resolve(M.init(), "0", "color.accent1").value, before,
    "undo did not restore the brand colour");
  assert.strictEqual(M.canRedo(), true, "redo was not offered");
  assert.strictEqual(M.redo(), true, "redo failed");
  assert.strictEqual(M.resolve(M.init(), "0", "color.accent1").value, "#222222",
    "redo did not reapply the brand colour");

  var content = {};
  for (var n = 0; n < 100; n += 1) {
    content[String(n)] = {
      body: { text: n === 99 ? new Array(600).join("texto longo localizado ") : "Short", fontSize: 18 }
    };
  }
  var longCopy = one(M.review(M.init(), { ignored: {}, content: content }), "content-overflow");
  assert.strictEqual(longCopy.slideKey, "99", "the long localized copy on slide 100 was not found");
  assert.strictEqual(longCopy.details.shrinksFont, false, "the review shrank the long body copy");
  assert.deepStrictEqual(M.review(M.init(), { ignored: {}, content: content }),
    M.review(M.init(), { ignored: {}, content: content }),
    "the review is not deterministic across a 100-slide deck");
});

test("[#3713] review finds overflow, collisions, contrast, fonts, media and alignment drift", function () {
  var world = makeWorld();
  var M = world.masters;
  var state = M.fresh();
  M.state = state;

  M.setLayoutField("layout_title", "background", "#ffffff");
  M.setMasterToken("theme_default", "color.dk1", "#ffffff");
  M.setMasterToken("theme_default", "font.major", "Arial");
  M.saveBrand({ fonts: ["Inter"], palette: ["#000000"], logoUrl: "", locked: true, mode: "warn" });
  M.setPlaceholder("layout_title", "subtitle", { x: 120, y: 310, w: 760, h: 60 });
  M.setPlaceholder("layout_body", "body", { x: 60, y: 40, w: 840, h: 340 });
  M.setPlaceholder("layout_body", "footer", { x: 900, y: 500, w: 100, h: 100 });
  track(state, 0, { layoutId: "layout_body" });
  track(state, 1, { layoutId: "layout_body" });

  var content = {
    "0": { body: { text: new Array(600).join("texto longo localizado "), fontSize: 18 } },
    "1": { picture: { src: "asset://missing-image" } }
  };
  var findings = M.review(state, {
    aspect: "16:9",
    ignored: {},
    content: content,
    media: ["asset://ok-image"],
    availableFonts: ["Inter"]
  });

  var overflow = one(findings, "overflow");
  assert.strictEqual(overflow.layoutId, "layout_body", "overflow finding lost its layout");
  assert(overflow.fix && overflow.fix.kind === "geometry", "overflow has no reversible fix");
  var collision = one(findings, "collision");
  assert(collision.messageKey === "slides-masters-review-collision", "wrong collision message");
  var contrast = one(findings, "contrast");
  assert(contrast.details.ratio < 4.5, "contrast finding is not below 4.5:1");
  var font = one(findings, "font");
  assert.strictEqual(font.details.font, "Arial", "font finding lost the unsupported font");
  var contentOverflow = one(findings, "content-overflow");
  assert.strictEqual(contentOverflow.details.shrinksFont, false,
    "the review must not silently shrink body copy");
  assert.strictEqual(contentOverflow.details.fontSize, 18, "body font size was changed");
  assert.strictEqual(contentOverflow.fix, null, "content overflow needs a manual split");
  var media = one(findings, "media");
  assert.strictEqual(media.details.src, "asset://missing-image", "missing media src changed");
  var alignment = one(findings, "alignment");
  assert.strictEqual(alignment.role, "subtitle", "wrong role reported for alignment drift");

  var ids = findings.map(function (item) { return item.id; });
  assert.strictEqual(new Set(ids).size, ids.length, "duplicate review finding ids");
  assert.deepStrictEqual(findings, M.review(state, {
    aspect: "16:9", ignored: {}, content: content,
    media: ["asset://ok-image"], availableFonts: ["Inter"]
  }), "review output is not stable");
  var summary = M.reviewSummary(findings);
  assert.strictEqual(summary.total, findings.length, "review summary lost a finding");
  assert.strictEqual(summary.errors, 4, "wrong error count in the review summary");
  assert.strictEqual(summary.warnings, 3, "wrong warning count in the review summary");

  var ignored = {};
  ignored[collision.id] = true;
  var filtered = M.review(state, {
    aspect: "16:9", ignored: ignored, content: content,
    media: ["asset://ok-image"], availableFonts: ["Inter"]
  });
  assert(!filtered.some(function (item) { return item.id === collision.id; }),
    "ignored finding was not filtered");

  var before = M.layout("layout_title").placeholders.subtitle.x;
  assert.strictEqual(M.applyReviewSuggestion(alignment), true, "alignment fix was not applied");
  assert.strictEqual(M.layout("layout_title").placeholders.subtitle.x, 80,
    "alignment fix did not snap to the title margin");
  assert.strictEqual(M.undo(), true, "alignment fix was not undoable");
  assert.strictEqual(M.layout("layout_title").placeholders.subtitle.x, before,
    "undo did not restore the previous geometry");
});

test("[#3713] 4:3 and 16:9 fixtures are checked against their own bounds", function () {
  var world = makeWorld();
  var M = world.masters;
  var state = M.fresh();
  M.state = state;

  state.layouts = [{
    id: "layout_wide", name: "Wide", background: "#ffffff", footer: "", number: false,
    themeOverrides: {}, placeholders: {
      title: { x: 40, y: 40, w: 880, h: 80 },
      body: { x: 40, y: 140, w: 880, h: 340 },
      number: { x: 880, y: 500, w: 40, h: 24 }
    }
  }];
  assert.strictEqual(byKind(M.review(state, { aspect: "16:9", ignored: {} }), "overflow").length, 0,
    "a 16:9 fixture overflows the 16:9 slide");
  assert(byKind(M.review(state, { aspect: "4:3", ignored: {} }), "overflow").length > 0,
    "a 16:9 layout is not flagged on a 4:3 slide");

  state.layouts = [{
    id: "layout_standard", name: "Standard", background: "#ffffff", footer: "", number: false,
    themeOverrides: {}, placeholders: {
      title: { x: 24, y: 24, w: 672, h: 80 },
      body: { x: 24, y: 120, w: 672, h: 360 },
      number: { x: 656, y: 500, w: 40, h: 24 }
    }
  }];
  assert.strictEqual(M.review(state, { aspect: "4:3", ignored: {} }).length, 0,
    "a 4:3 fixture should pass the 4:3 bounds check");
  assert.strictEqual(M.review(state, { aspect: "16:9", ignored: {} }).length, 0,
    "a 4:3 fixture should remain inside the wider 16:9 bounds");
});

test("[#3713] Review offers Ignore and Show ignored issues in the unified dialog", function () {
  var world = makeWorld();
  var M = world.masters;
  var state = M.fresh();
  M.state = state;
  M.setPlaceholder("layout_body", "body", { x: 60, y: 40, w: 840, h: 340 });
  mountDeckContent();
  var live = M.reviewContent(state);
  assert(live && live.content, "the review did not read the rendered deck");
  assert(live.content["1"] && live.content["1"].body &&
    live.content["1"].body.text.indexOf("texto longo") >= 0,
    "slide 1 body copy was not extracted from the DOM");
  assert.strictEqual(live.content["1"].layoutId, "layout_body",
    "the review did not infer the slide's layout from its boxes");
  assert(live.content["2"] && live.content["2"].picture &&
    live.content["2"].picture.src === "asset://missing-live-image",
    "slide 2 picture was not extracted from the DOM");
  world.button.click();
  var dialog = DOC.querySelector(".sm-dialog");
  assert(dialog, "dialog did not open");
  var overflowRow = dialog.querySelector(
    '.sm-review-row[data-review-kind="content-overflow"][data-review-id="content-overflow:1:body"]');
  assert(overflowRow, "deck copy overflow was not reported in the review panel");
  assert(overflowRow.textContent.indexOf("Slide 2") >= 0,
    "the deck copy finding lost its slide number");
  var mediaRow = dialog.querySelector(
    '.sm-review-row[data-review-kind="media"][data-review-id="media:2:picture"]');
  assert(mediaRow, "a broken deck image was not reported in the review panel");
  assert(mediaRow.textContent.indexOf("asset://missing-live-image") >= 0,
    "the broken image finding lost its source");
  var row = dialog.querySelector('.sm-review-row[data-review-kind="collision"]');
  assert(row, "collision review row missing");
  row.querySelector('[data-i18n="slides-masters-review-ignore"]').click();
  assert.strictEqual(dialog.querySelector('.sm-review-row[data-review-kind="collision"]'), null,
    "ignore did not remove the finding from the review");
  assert.strictEqual(Object.keys(M.reviewIgnored()).length, 1, "ignore was not stored");
  var show = dialog.querySelector('[data-i18n="slides-masters-review-clear-ignored"]');
  assert(show, "no way to show ignored issues again");
  show.click();
  assert(dialog.querySelector('.sm-review-row[data-review-kind="collision"]'),
    "clearing the ignore list did not restore the finding");
  dialog.querySelector(".sm-dialog-close").click();
});

var rule = "=".repeat(72);
console.log("\n" + rule);
console.log("SLIDES #3713 — UNIFIED MASTER EDITING / BRAND / REVIEW (OFFLINE)");
console.log(rule);
results.forEach(function (result) {
  console.log("[" + result.status + "] " + result.name +
    (result.error ? " — " + result.error : ""));
});
console.log(rule);
console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
console.log("MODE: vm sandbox + offline DOM stub; real modules 60-65 + 64b/64c");
console.log(rule);

process.exitCode = failed > 0 ? 1 : 0;
