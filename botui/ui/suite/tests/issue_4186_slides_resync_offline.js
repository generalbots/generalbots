#!/usr/bin/env node
"use strict";

/*
 * #4186 — collab open/resync must preserve rich chart/table/media DOM,
 * fallback font stacks and `.sl-nowrap` spans on text/style updates; exported
 * HTML must define the matching `.sl-nowrap` rule.
 * Run: node botui/ui/suite/tests/issue_4186_slides_resync_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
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

function testCollabResyncPreservesRichDom() {
  const chartInner = node("div", { className: "gbch-chart" });
  chartInner.innerHTML = '<div class="gbch-chart" data-chart-type="bar"><div class="gbch-title">Sales</div></div>';
  const chart = node("div", {
    className: "sl-element",
    dataset: { type: "chart", id: "chart1", rotation: "0" },
    style: { left: "10px", top: "20px", width: "300px", height: "180px" }
  });
  chart.innerHTML = chartInner.innerHTML;
  chart.textContent = "Sales";
  chart.querySelector = selector => selector === ".gbch-chart" ? chartInner :
    (selector === ".sl-text, p, span" ? { textContent: "Sales" } : null);

  const tableInner = node("table", { innerHTML: "<tr><th>Metric</th></tr>" });
  const table = node("div", {
    className: "sl-element",
    dataset: { type: "table", id: "table1", rotation: "0" },
    style: { left: "20px", top: "20px", width: "260px", height: "120px" }
  });
  table.innerHTML = tableInner.innerHTML;
  table.textContent = "Metric";
  table.querySelector = selector => selector === "table" ? tableInner :
    (selector === ".sl-text, p, span" ? { textContent: "Metric" } : null);

  const poster = node("img", { attributes: { src: "data:image/png;base64,poster" } });
  const media = node("div", {
    className: "sl-element",
    dataset: { type: "image", id: "media1", rotation: "0" },
    style: { left: "30px", top: "20px", width: "200px", height: "120px" }
  });
  media.innerHTML = '<div class="picture-crop"><img src="data:image/png;base64,poster"></div>';
  media.querySelector = selector => (selector === ".picture-crop" || selector === "img") ? poster :
    (selector === ".sl-text, p, span" ? { textContent: "poster" } : null);

  const textHost = node("div", { className: "sl-text" });
  const text = node("div", {
    className: "sl-element",
    dataset: { type: "text", id: "text1", rotation: "0" },
    style: { left: "40px", top: "20px", width: "400px", height: "80px" }
  });
  text.querySelector = selector => selector === ".sl-text" ? textHost : null;

  const elements = [chart, table, media, text];
  const byId = { chart1: chart, table1: table, media1: media, text1: text };
  const canvas = node("div", { className: "sl-canvas", id: "slide-canvas" });
  canvas.dataset.slideId = "0";
  canvas.querySelectorAll = selector => selector === ".sl-element" ? elements : [];

  const sandbox = {
    console, Promise, JSON, Object, Array, String, Number, Math,
    isFinite, parseInt, parseFloat, encodeURIComponent,
    __SLIDES_PRESENTATION_ID: "deck-4186",
    document: {
      getElementById: () => canvas,
      querySelector: () => null,
      querySelectorAll: () => [],
      addEventListener: () => {}
    },
    SlideCanvas: {
      activeCanvas: () => canvas,
      elementById: id => byId[id] || null,
      syncHandles: () => {},
      updateRotationInput: () => {}
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readModule("04f_collab_resync.js"), sandbox,
    { filename: "04f_collab_resync.js" });

  const result = sandbox.SlidesCollabResync.applyDeck({
    id: "deck-4186",
    slides: [{
      id: "s0",
      elements: [
        {
          id: "chart1", element_type: "chart", x: 12, y: 22, width: 310, height: 190,
          rotation: 0,
          content: {
            text: "Sales",
            chart_data: { chart_type: "bar", labels: ["Jan"], datasets: [{ label: "Sales", data: [4] }] }
          },
          style: { font_family: "Arial" }
        },
        {
          id: "table1", element_type: "table", x: 22, y: 22, width: 270, height: 130,
          rotation: 0,
          content: { text: "Metric", table_data: { rows: 1, cols: 1, cells: [[{ content: "Metric" }]] } },
          style: {}
        },
        {
          id: "media1", element_type: "image", x: 32, y: 22, width: 210, height: 130,
          rotation: 0,
          content: { text: "poster", src: "data:image/png;base64,poster" },
          style: {}
        },
        {
          id: "text1", element_type: "text", x: 42, y: 22, width: 410, height: 90,
          rotation: 0,
          content: {
            text: "Revenue 125",
            paragraphs: [{ runs: [{ text: "Revenue 125", bold: true, font_family: "Calibri" }] }]
          },
          style: { font_family: "Arial", color: "0f172a" }
        }
      ]
    }]
  }, { id: "deck-4186", refresh: false });

  check(result && result.ok, "resync applied the authoritative deck");
  check(chart.innerHTML.indexOf("gbch-chart") >= 0 &&
    chart.innerHTML.indexOf("sl-text") < 0 && chart.textContent === "Sales",
    "resync keeps the chart .gbch-chart DOM instead of replacing it with .sl-text");
  check(table.innerHTML.indexOf("<tr><th>Metric") >= 0 &&
    table.innerHTML.indexOf("sl-text") < 0,
    "resync keeps the table DOM instead of replacing it with .sl-text");
  check(media.innerHTML.indexOf("picture-crop") >= 0 &&
    media.innerHTML.indexOf('src="data:image/png;base64,poster"') >= 0,
    "resync keeps the media/poster DOM");
  check(chart.style.fontFamily === 'Arial, "Liberation Sans", "Helvetica Neue", Helvetica, sans-serif',
    "resync applies the Arial fallback font stack: " + chart.style.fontFamily);
  check(text.style.fontFamily === 'Arial, "Liberation Sans", "Helvetica Neue", Helvetica, sans-serif',
    "resync keeps the text element fallback font stack: " + text.style.fontFamily);
  check(textHost.innerHTML.indexOf('<span class="sl-nowrap">125</span>') >= 0,
    "resync emits numeric tokens as .sl-nowrap spans: " + textHost.innerHTML);
  check(textHost.innerHTML.indexOf("word-break:normal") >= 0 &&
    textHost.innerHTML.indexOf("hyphens:none") >= 0,
    "resync keeps word-break/hyphenation CSS on paragraphs");
  check(textHost.innerHTML.indexOf('data-bold="true"') >= 0 &&
    textHost.innerHTML.indexOf('font-family:Calibri, Carlito, &quot;Segoe UI&quot;') >= 0,
    "resync keeps rich run formatting and run fallback font stacks: " + textHost.innerHTML);
  check(readModule("04_events.js").indexOf("SlidesCollabResync.applyElementUpdate") >= 0,
    "live collab onEdit delegates to the rich resync updater");
}

function testExportedHtmlNowrapRule() {
  const uiExport = fs.readFileSync(
    path.join(ROOT, "botserver", "crates", "botslides", "src", "ui", "export.rs"), "utf8");
  const exportTests = fs.readFileSync(
    path.join(ROOT, "botserver", "crates", "botslides", "src", "ui", "export_tests.rs"), "utf8");
  check(uiExport.indexOf(".sl-nowrap {{ white-space: nowrap; }}") >= 0,
    "exported HTML stylesheet defines .sl-nowrap nowrap");
  check(exportTests.indexOf("html_export_defines_nowrap_css_for_numeric_token_spans") >= 0,
    "export unit test pins the .sl-nowrap rule and span output");
}

testCollabResyncPreservesRichDom();
testExportedHtmlNowrapRule();
if (failures.length) {
  console.error("#4186 slides resync checks failed: " + failures.length +
    " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4186 slides resync/export checks passed: " + passed);
