#!/usr/bin/env node
"use strict";

/*
 * #4186 — UI save payload capture preserves native chart_data/table_data,
 * paragraphs/runs, notes and font styles; delete undo waits for POST
 * /element/add before refreshing the slide canvas.
 * Run: node botui/ui/suite/tests/issue_4186_slides_save_undo_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const modelSource = fs.readFileSync(
  path.join(ROOT, "botserver", "crates", "botslides", "src", "pptx", "model.rs"), "utf8");
const formatSource = fs.readFileSync(
  path.join(ROOT, "botserver", "crates", "botslides", "src", "ooxml", "format.rs"), "utf8");
const formatRustTests = fs.readFileSync(
  path.join(ROOT, "botserver", "crates", "botslides", "src", "ooxml", "format_tests.rs"), "utf8");
const pictureRustTests = fs.readFileSync(
  path.join(ROOT, "botserver", "crates", "botslides", "src", "pptx", "issue_4186_tests.rs"),
  "utf8");
const initSource = fs.readFileSync(
  path.join(SUITE, "slides", "modules", "99_init.js"), "utf8");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function readModule(name) {
  return fs.readFileSync(path.join(SUITE, "slides", "modules", name), "utf8");
}
function settle(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 8); i += 1) {
    chain = chain.then(() => new Promise(resolve => setImmediate(resolve)));
  }
  return chain;
}
function node(tag, options) {
  return Object.assign({
    nodeType: 1,
    tagName: String(tag || "div").toUpperCase(),
    className: "",
    textContent: "",
    innerHTML: "",
    style: {},
    dataset: {},
    attributes: {},
    childNodes: [],
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
    },
    setAttribute(name, value) {
      this.attributes[name] = String(value);
      if (name === "class") this.className = String(value);
    },
    removeAttribute(name) { delete this.attributes[name]; },
    querySelector() { return null; },
    querySelectorAll() { return []; }
  }, options || {});
}

function makeCaptureSandbox() {
  const chartModel = {
    id: "chart1", element_type: "chart", x: 10, y: 20, width: 300, height: 180,
    rotation: 0, z_index: 1, locked: false,
    content: {
      text: "Sales",
      chart_data: {
        chart_type: "bar",
        labels: ["Jan", "Feb"],
        datasets: [{ label: "Sales", data: [1, 4], color: "#3b82f6" }]
      }
    },
    style: { font_family: "Calibri", color: "#0f172a" },
    animations: []
  };
  const tableModel = {
    id: "table1", element_type: "table", x: 20, y: 20, width: 260, height: 120,
    rotation: 0, z_index: 2, locked: false,
    content: {
      text: "MetricValueRevenue125",
      table_data: {
        rows: 2,
        cols: 1,
        cells: [[{ content: "Metric", style: { fill: "#4f81bd" } }], [{ content: "Revenue 125" }]],
        col_widths: [260],
        row_heights: [60, 60]
      }
    },
    style: { font_family: "Arial" },
    animations: []
  };
  const textModel = {
    id: "text1", element_type: "text", x: 30, y: 20, width: 400, height: 80,
    rotation: 0, z_index: 3, locked: false,
    content: {
      text: "Revenue 125",
      paragraphs: [{
        align: "center",
        runs: [{ text: "Revenue 125", bold: true, color: "#0f172a", font_family: "Calibri" }]
      }]
    },
    style: {
      font_family: "Calibri", font_size: 32, font_weight: "700", font_style: "italic",
      color: "#0f172a", text_align: "center", line_height: 1.2, border_radius: 12,
      fill: "#f1f5f9", rtl: false
    },
    animations: []
  };
  const imageModel = {
    id: "image1", element_type: "image", x: 40, y: 30, width: 200, height: 120,
    rotation: 0, z_index: 1, locked: false,
    content: {
      src: "data:image/png;base64,AAAA",
      alt: "rgb_blocks.png",
      crop: { left: 0.12, top: 0.05, right: 0.18, bottom: 0.1 }
    },
    style: {},
    animations: []
  };
  const fallbackModel = {
    id: "fallback1", element_type: "text", x: 50, y: 20, width: 400, height: 80,
    rotation: 0, z_index: 4, locked: false,
    content: { text: "No authored style", paragraphs: [{ runs: [{ text: "No authored style" }] }] },
    style: {},
    animations: []
  };
  const deck = {
    id: "deck-4186",
    name: "Original",
    theme: { name: "Theme", fonts: { heading: "Calibri", body: "Arial" } },
    slides: [
      {
        id: "slide-1",
        layout: "title",
        notes: "Speaker note preserved",
        background: { bg_type: "solid", color: "#ffffff" },
        elements: [chartModel, tableModel, textModel, imageModel]
      },
      {
        id: "slide-2",
        layout: "blank",
        notes: "Off-screen slide note",
        background: { bg_type: "solid", color: "#000000" },
        elements: [{
          id: "off1", element_type: "chart", x: 0, y: 0, width: 200, height: 100,
          content: { text: "Off", chart_data: { chart_type: "line", labels: ["Q1"], datasets: [] } },
          style: {}, animations: []
        }]
      }
    ]
  };
  deck.slides[0].elements.push(fallbackModel);

  const chartEl = node("div", {
    className: "sl-element",
    dataset: { type: "chart", id: "chart1" },
    style: {
      left: "11px", top: "21px", width: "301px", height: "181px",
      color: "rgb(15, 23, 42)", fontSize: "16px",
      fontFamily: '"Geist", system-ui, sans-serif', textAlign: "left",
      alignItems: "center", background: "transparent"
    }
  });
  chartEl.innerHTML = '<div class="gbch-chart"></div>';
  chartEl.textContent = "Sales";

  const tableEl = node("div", {
    className: "sl-element",
    dataset: { type: "table", id: "table1" },
    style: {
      left: "21px", top: "21px", width: "261px", height: "121px",
      color: "rgb(15, 23, 42)", fontSize: "16px",
      fontFamily: '"Geist", system-ui, sans-serif', textAlign: "left",
      alignItems: "center", background: "transparent"
    }
  });
  tableEl.innerHTML = "<table><tr><td>Metric</td></tr></table>";
  tableEl.textContent = "MetricValueRevenue125";

  const textRun = node("span", {
    className: "sl-run",
    style: { fontWeight: "700", fontSize: "32px", color: "#0f172a" },
    attributes: { "data-bold": "true" },
    childNodes: [{ nodeType: 3, nodeValue: "Revenue 125" }]
  });
  const textP = node("p", {
    className: "sl-paragraph",
    style: { textAlign: "center" },
    childNodes: [textRun]
  });
  const textHost = node("div", { className: "sl-text", childNodes: [textP] });
  textHost.querySelectorAll = selector => selector.indexOf("p") >= 0 ? [textP] : [];
  const textEl = node("div", {
    className: "sl-element",
    dataset: { type: "text", id: "text1" },
    style: {
      left: "31px", top: "21px", width: "401px", height: "81px",
      color: "rgb(15, 23, 42)", fontSize: "32px",
      fontFamily: '"Calibri, Carlito, "Segoe UI", Arial, "Liberation Sans", sans-serif"',
      fontWeight: "700", fontStyle: "italic", textAlign: "center",
      lineHeight: "1.2", borderRadius: "12px", background: "rgb(241, 245, 249)"
    }
  });
  textEl.querySelector = selector => (selector === ".sl-text" ||
    selector === "p, h1, h2, h3, span") ? textHost : null;
  textEl.querySelectorAll = textHost.querySelectorAll;

  const imageNode = node("img", {
    attributes: { src: imageModel.content.src, alt: imageModel.content.alt }
  });
  const imageEl = node("div", {
    className: "sl-element",
    dataset: { type: "image", id: "image1" },
    style: {
      left: "40px", top: "30px", width: "200px", height: "120px",
      zIndex: "2", fontFamily: '"Geist", system-ui, sans-serif', fontSize: "16px",
      color: "rgb(15, 23, 42)", textAlign: "left", alignItems: "center",
      background: "rgba(0, 0, 0, 0)"
    }
  });
  imageEl.querySelector = selector => selector === "img" ? imageNode : null;

  const fallbackEl = node("div", {
    className: "sl-element",
    dataset: { type: "text", id: "fallback1" },
    style: {
      left: "51px", top: "21px", width: "401px", height: "81px",
      color: "rgb(15, 23, 42)", fontSize: "16px",
      fontFamily: '"Geist", system-ui, "Segoe UI", sans-serif', textAlign: "left",
      alignItems: "center", background: "transparent"
    }
  });
  fallbackEl.textContent = "No authored style";

  const elements = [chartEl, tableEl, textEl, imageEl, fallbackEl];
  const canvas = node("div", {
    className: "sl-canvas", id: "slide-canvas", dataset: { slideId: "0", bg: "#ffffff" }
  });
  canvas.querySelectorAll = selector => selector === ".sl-element" ? elements : [];
  const titleEl = node("input", { value: "Edited Deck" });
  const scope = node("div", { id: "window-body-slides" });
  scope.querySelector = selector => {
    if (selector === "#slide-canvas") return canvas;
    if (selector === "#presTitle") return titleEl;
    return null;
  };
  const doc = {
    readyState: "loading",
    cookie: "",
    addEventListener: () => {},
    querySelector: selector => selector === '[id^="window-body-slides"]' ? scope : null,
    querySelectorAll: () => [],
    getElementById: () => null,
    createElement: tag => node(tag),
    body: node("body"),
    documentElement: node("html")
  };
  const sandbox = {
    console, JSON, Object, Array, String, Number, Math, Date, Error, Promise, RegExp,
    isFinite, parseInt, parseFloat, decodeURIComponent, encodeURIComponent,
    document: doc,
    addEventListener: () => {},
    __SLIDES_PRESENTATION__: deck,
    __SLIDES_CURRENT_DECK__: deck,
    __SLIDES_PRESENTATION_ID: "deck-4186",
    gbT(key, fallback) { return fallback == null ? key : fallback; }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readModule("98_open_guard.js"), sandbox, { filename: "98_open_guard.js" });
  vm.runInContext(readModule("09b_undo_payload.js"), sandbox, { filename: "09b_undo_payload.js" });
  vm.runInContext(readModule("99_init.js"), sandbox, { filename: "99_init.js" });
  return {
    sandbox,
    models: { chartModel, tableModel, textModel, imageModel, fallbackModel },
    imageEl,
    textEl,
    fallbackEl
  };
}

function testSaveCapturePreservesRichModel() {
  const env = makeCaptureSandbox();
  const capture = env.sandbox.gbSlidesCaptureDeckPayload("deck-4186");
  check(capture && capture.name === "Edited Deck", "capture keeps the edited deck title");
  check(Array.isArray(capture.slides) && capture.slides.length === 2,
    "capture includes both on-screen and off-screen slides");
  const slide = capture.slides[0];
  check(slide.notes === "Speaker note preserved", "capture preserves slide speaker notes");
  check(slide.layout === "title" && slide.background && slide.background.color === "#ffffff",
    "capture preserves slide layout and background model");
  const chart = slide.elements.filter(e => e.id === "chart1")[0];
  const table = slide.elements.filter(e => e.id === "table1")[0];
  const text = slide.elements.filter(e => e.id === "text1")[0];
  const image = slide.elements.filter(e => e.id === "image1")[0];
  const fallback = slide.elements.filter(e => e.id === "fallback1")[0];
  check(image && !Object.prototype.hasOwnProperty.call(image.content, "text"),
    "capture does not add empty content.text to an unchanged image");
  check(image && Object.keys(image.style || {}).length === 0,
    "capture keeps the image model style without DOM typography: " +
      JSON.stringify(image && image.style));
  check(image && image.z_index === env.models.imageModel.z_index,
    "capture removes the renderer z-index offset from the image: " +
      (image && image.z_index));
  check(image && image.content.src === env.models.imageModel.content.src &&
    image.content.alt === env.models.imageModel.content.alt &&
    JSON.stringify(image.content.crop) === JSON.stringify(env.models.imageModel.content.crop),
    "capture preserves image src/crop/alt payload");
  env.imageEl.style.left = "70px";
  env.imageEl.style.top = "55px";
  env.imageEl.style.width = "240px";
  env.imageEl.style.height = "150px";
  env.imageEl.dataset.rotation = "15";
  const movedCapture = env.sandbox.gbSlidesCaptureDeckPayload("deck-4186");
  const movedImage = movedCapture.slides[0].elements.filter(e => e.id === "image1")[0];
  check(movedImage && movedImage.x === 70 && movedImage.y === 55 &&
    movedImage.width === 240 && movedImage.height === 150 && movedImage.rotation === 15,
    "real image geometry and rotation edits still round-trip from the DOM");
  check(movedImage && !Object.prototype.hasOwnProperty.call(movedImage.content, "text") &&
    Object.keys(movedImage.style || {}).length === 0 && movedImage.z_index === 1,
    "moving an image does not reintroduce DOM serialization noise");
  check(chart && JSON.stringify(chart.content.chart_data) ===
    JSON.stringify(env.models.chartModel.content.chart_data),
    "capture preserves native chart_data unchanged");
  check(chart && JSON.stringify(chart.style) === JSON.stringify(env.models.chartModel.style),
    "capture keeps the chart model style without renderer defaults: " +
      JSON.stringify(chart && chart.style));
  check(table && JSON.stringify(table.content.table_data) ===
    JSON.stringify(env.models.tableModel.content.table_data),
    "capture preserves native table_data unchanged");
  check(table && JSON.stringify(table.style) === JSON.stringify(env.models.tableModel.style),
    "capture keeps the table model style without renderer defaults: " +
      JSON.stringify(table && table.style));
  check(text && JSON.stringify(text.content.paragraphs) ===
    JSON.stringify(env.models.textModel.content.paragraphs),
    "capture preserves authored paragraphs/runs unchanged");
  check(text && text.content.text === "Revenue 125",
    "capture keeps the text run content after DOM capture");
  check(text && text.style.font_family === "Calibri" &&
    text.style.font_style === "italic" && text.style.font_weight === "700" &&
    text.style.line_height === 1.2 && text.style.border_radius === 12,
    "capture preserves font style model values: " + JSON.stringify(text && text.style));
  check(text && text.style.color === "#0f172a" && text.style.fill === "#f1f5f9",
    "capture keeps model colours instead of CSS rgb strings: " + JSON.stringify(text && text.style));
  check(fallback && Object.keys(fallback.style || {}).length === 0,
    "capture does not synthesize renderer fallback style onto an unstyled text element: " +
      JSON.stringify(fallback && fallback.style));
  check(slide.elements.every(e => Array.isArray(e.animations) && e.element_type),
    "captured elements keep typed model fields");
  check(capture.slides[1] && capture.slides[1].notes === "Off-screen slide note" &&
    capture.slides[1].elements.length === 1 &&
    capture.slides[1].elements[0].content.chart_data.chart_type === "line",
    "capture preserves off-screen slide elements and native data");
  env.textEl.style.color = "rgb(255, 255, 255)";
  env.fallbackEl.style.color = "rgb(255, 0, 0)";
  env.fallbackEl.style.fontSize = "24px";
  env.fallbackEl.style.fontFamily = '"Arial", sans-serif';
  env.fallbackEl.style.textAlign = "center";
  const edited = env.sandbox.gbSlidesCaptureDeckPayload("deck-4186");
  const editedSlide = edited.slides[0];
  const editedText = editedSlide.elements.filter(e => e.id === "text1")[0];
  const editedFallback = editedSlide.elements.filter(e => e.id === "fallback1")[0];
  check(editedText && editedText.style.color === "#ffffff",
    "a real text colour edit still captures as a hex colour: " +
      JSON.stringify(editedText && editedText.style));
  check(editedFallback && editedFallback.style.color === "#ff0000" &&
    editedFallback.style.font_size === 24 &&
    editedFallback.style.font_family === "Arial" &&
    editedFallback.style.text_align === "center",
    "real colour/size/family/alignment edits on unstyled text still capture: " +
      JSON.stringify(editedFallback && editedFallback.style));
}

function testColorNormalizationStaticContract() {
  check(initSource.includes("function slidesCaptureHexColor(") &&
    initSource.includes("function slidesCaptureFallbackColor(") &&
    initSource.includes("type === 'table' || type === 'chart'"),
    "UI capture normalizes CSS colours and preserves table/chart model style");
  check(formatSource.includes("pub fn normalize_color(") &&
    formatSource.includes('strip_prefix("rgb(")') &&
    formatSource.includes("fn color_differs(") &&
    formatSource.includes("fn is_renderer_default_color("),
    "Rust formatting patch normalizes CSS colours and ignores renderer default ink");
  check(formatRustTests.includes(
    "fn normalize_color_accepts_browser_css_rgb_and_short_hex_forms()") &&
    formatRustTests.includes(
    "fn renderer_default_color_is_ignored_only_when_the_source_has_no_color()") &&
    formatRustTests.includes(
    "fn renderer_default_color_does_not_override_an_explicit_source_color()"),
    "Rust unit tests cover CSS colour parsing and renderer default handling");
  check(pictureRustTests.includes(
    "fn ui_capture_css_rgb_colors_round_trip_unchanged_mixed_run_text_export()") &&
    pictureRustTests.includes(
    "fn ui_renderer_default_color_does_not_refuse_inherited_mixed_run_text()") &&
    pictureRustTests.includes(
    "fn real_css_rgb_color_edits_still_patch_or_refuse_mixed_runs()") &&
    pictureRustTests.includes("PptxPatchWarning::FormattingUnsupported"),
    "Rust #4186 tests cover mixed-run text RGB capture and real colour edits");
}

function testPictureSignatureNormalizationContract() {
  check(modelSource.includes("fn picture_style_token("),
    "Rust picture signature normalizes DOM-only typography separately");
  check(modelSource.includes('filter(|text| !text.is_empty())'),
    "Rust picture signature treats empty captured text as absent");
  check(modelSource.includes("style.fill.as_deref()") &&
    modelSource.includes("style.stroke.as_deref()") &&
    modelSource.includes("style\n        .opacity") &&
    modelSource.includes("filter(|value| value.is_finite()"),
    "Rust picture signature still tracks real picture paint/opacity edits");
  check(modelSource.includes("element.content.src.as_deref()") &&
    modelSource.includes("element.content.alt.as_deref()") &&
    modelSource.includes("element.content.crop"),
    "Rust picture signature still tracks source, label and crop edits");
  check(pictureRustTests.includes(
    "fn ui_dom_capture_noise_round_trips_unchanged_picture_export()") &&
    pictureRustTests.includes(
    "fn real_picture_edits_still_refuse_preserve_after_ui_normalisation()"),
    "Rust regression covers UI image round-trip and real picture edit refusals");
}

function makeUndoSandbox() {
  let resolveFetch = null;
  let anchorsBound = false;
  const fetchCalls = [];
  const refreshCalls = [];
  const toasts = [];
  const sandbox = {
    console: { log() {}, warn() {}, error() {} },
    JSON, Object, Array, String, Number, Math, Promise, Date, isFinite, parseInt, setTimeout,
    document: {
      cookie: "csrf_token=csrf-4186",
      readyState: "complete",
      addEventListener() {},
      getElementById() { return null; },
      querySelector() { return null; },
      querySelectorAll() { return []; },
      body: { addEventListener() {} }
    },
    getSlidesPresentationId: () => "deck-4186",
    __SLIDES_PRESENTATION_ID: "deck-4186",
    gbT(key, fallback) { return fallback == null ? key : fallback; },
    GBToasts: { show(title, body, kind) { toasts.push({ title, body, kind }); } },
    SlidesUndoPayload: {
      build() {
        return {
          presentation_id: "deck-4186",
          slide_index: 0,
          element: { id: "el-undo", element_type: "text", content: { text: "Restored" } }
        };
      }
    },
    SlidesAnchors: {
      ensure() { if (anchorsBound) return false; anchorsBound = true; return true; },
      deckId() { return "deck-4186"; },
      slideIndex() { return 0; },
      keyFor() { return "deck-4186:0:el-undo"; },
      targetSlide() { return 0; },
      blockedReason() { return null; }
    },
    SlideCanvas: {
      selectedId: null,
      elementById() { return null; },
      deselectAll() {},
      selectElement() {}
    },
    htmx: { ajax(method, url, opts) { refreshCalls.push({ method, url, opts }); } },
    fetch(url, init) {
      fetchCalls.push({ url, init });
      return new Promise(resolve => { resolveFetch = resolve; });
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readModule("09_undo.js"), sandbox, { filename: "09_undo.js" });
  return {
    sandbox, fetchCalls, refreshCalls, toasts,
    resolve() { return resolveFetch; }
  };
}

async function testDeleteUndoWaitsForRestore(response) {
  const env = makeUndoSandbox();
  env.sandbox.SlidesUndo.recordDelete("el-undo", node("div"), 0);
  const accepted = env.sandbox.SlidesUndo.undo();
  check(accepted === true, "delete undo accepts the restore action");
  check(env.fetchCalls.length === 1 && env.fetchCalls[0].url === "/api/slides/element/add" &&
    env.fetchCalls[0].init.method === "POST", "delete undo posts element/add once");
  await settle(3);
  check(env.refreshCalls.length === 0,
    "delete undo does not refresh before element/add resolves");
  const resolve = env.resolve();
  check(typeof resolve === "function", "restore POST is in flight");
  resolve(response);
  await settle(12);
  return env;
}

async function testDeleteUndoRefreshOrderAndErrorToast() {
  const okEnv = await testDeleteUndoWaitsForRestore({
    ok: true, status: 200,
    json: () => Promise.resolve({ success: true })
  });
  check(okEnv.refreshCalls.length === 1 && okEnv.refreshCalls[0].method === "GET" &&
    okEnv.refreshCalls[0].url ===
      "/suite/slides/fragments/presentation-view?id=deck-4186&slide=0",
    "delete undo refreshes the slide only after element/add succeeds");
  const failEnv = await testDeleteUndoWaitsForRestore({ ok: false, status: 500 });
  check(failEnv.refreshCalls.length === 0,
    "failed restore POST does not refresh the canvas");
  check(failEnv.toasts.length === 1 &&
    failEnv.toasts[0].body.indexOf("{error}") < 0,
    "failed restore toast contains no literal {error} placeholder");
}

(async function main() {
  testSaveCapturePreservesRichModel();
  testPictureSignatureNormalizationContract();
  testColorNormalizationStaticContract();
  await testDeleteUndoRefreshOrderAndErrorToast();
  if (failures.length) {
    console.error("#4186 slides save/undo checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4186 slides save/undo checks passed: " + passed);
})().catch(error => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
