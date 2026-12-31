#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline accessibility-panel residual checks:
 *  - current-slide elements are deduplicated between the rail and canvas
 *  - descriptions for charts/tables are written to aria-label on their
 *    semantic node (not an inert `alt` attribute on a wrapper div)
 *  - stored descriptions/decorative flags are re-applied to freshly rendered
 *    nodes when the panel reopens
 *  - the summary and status counts update after fixes
 *  - transparent computed backgrounds are not treated as black, and each
 *    slide uses its own background for contrast checks
 *
 * Run: node botui/ui/suite/tests/issue_4186_slides_accessibility_panel_offline.js
 */

const path = require("path");
const H = require("./shared_ui_harness.js");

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

function queryAll(root, selector) {
  const out = [];
  function walk(node) {
    if (!node || !node.children) return;
    node.children.forEach(function (child) {
      const tag = String(child.tagName || "").toUpperCase();
      const cls = " " + String(child.className || "") + " ";
      if (selector === "img" && tag === "IMG") out.push(child);
      if (selector === "img.sl-media" && tag === "IMG" && cls.indexOf(" sl-media ") >= 0) out.push(child);
      walk(child);
    });
  }
  walk(root);
  return out;
}
function findByClass(root, cls) {
  let found = null;
  function walk(node) {
    if (found || !node || !node.children) return;
    node.children.forEach(function (child) {
      if (found) return;
      if ((" " + String(child.className || "") + " ").indexOf(" " + cls + " ") >= 0) {
        found = child;
        return;
      }
      walk(child);
    });
  }
  walk(root);
  return found;
}
function findByText(root, text) {
  let found = null;
  function walk(node) {
    if (found || !node) return;
    if (node.textContent === text && String(node.tagName || "").toUpperCase() === "BUTTON") {
      found = node;
      return;
    }
    (node.children || []).forEach(walk);
  }
  walk(root);
  return found;
}
function rowByTitle(list, title) {
  return (list.children || []).filter(function (row) {
    return row.children && row.children[0] && row.children[0].textContent === title;
  })[0] || null;
}

function makeEnv() {
  const doc = H.makeDocument();
  doc.readyState = "complete";
  const sandbox = H.makeSandbox(doc);
  const raw = sandbox.raw;
  const store = {};
  let slides = [];
  const state = { status: "", undos: [], panel: null };

  raw.getComputedStyle = function (node) { return node && node.style ? node.style : {}; };

  const O = {
    load: function (key, fallback) {
      if (!Object.prototype.hasOwnProperty.call(store, key)) {
        store[key] = JSON.parse(JSON.stringify(fallback));
      }
      return JSON.parse(JSON.stringify(store[key]));
    },
    save: function (key, value) {
      store[key] = JSON.parse(JSON.stringify(value));
      return true;
    },
    t: function (key, fallback, params) {
      const labels = {
        "slides-outline-a11y-image": "Image",
        "slides-outline-a11y-image-media": "Slide media",
        "slides-outline-a11y-chart": "Chart",
        "slides-outline-a11y-table": "Table"
      };
      let text = Object.prototype.hasOwnProperty.call(labels, key)
        ? labels[key] : (fallback == null ? key : String(fallback));
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
          text = text.split("{ $" + name + " }").join(String(params[name]));
        });
      }
      return text;
    },
    el: function (tag, cls, text, key) {
      const node = doc.createElement(tag);
      if (cls) node.className = cls;
      if (key) node.setAttribute("data-i18n", key);
      if (text !== undefined && text !== null) node.textContent = text;
      return node;
    },
    $: function (selector) {
      if (selector === "#slide-canvas") return doc.getElementById("slide-canvas");
      return null;
    },
    $$: function (selector, root) { return queryAll(root, selector); },
    slides: function () { return slides; },
    localBadge: function () { return O.el("span", "slides-tools-local-badge", "Local only"); },
    openPanel: function (_id, build) {
      const root = build();
      state.panel = root;
      return root;
    },
    closePanels: function () {},
    status: function (message) { state.status = String(message || ""); },
    pushUndo: function (entry) { state.undos.push(entry); },
    jump: function () {}
  };
  raw.GBSlidesOutline = O;

  const canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-bg", "#ffffff");
  canvas.setAttribute("data-slide-id", "0");
  doc.body.appendChild(canvas);

  function previewIdAttr(el, id, preview) {
    el.setAttribute(preview ? "data-preview-id" : "data-id", id);
    if (preview) el.className = "sl-element sl-preview-element";
  }
  function buildImageElement(id, preview) {
    const el = doc.createElement("div");
    el.className = "sl-element";
    el.setAttribute("data-type", "image");
    previewIdAttr(el, id, preview);
    const img = doc.createElement("img");
    img.setAttribute("alt", "");
    img.setAttribute("src", "data:image/png;base64,AA==");
    el.appendChild(img);
    return { el: el, img: img };
  }
  function buildChartElement(id, preview) {
    const el = doc.createElement("div");
    el.className = "sl-element";
    el.setAttribute("data-type", "chart");
    previewIdAttr(el, id, preview);
    const svg = doc.createElement("svg");
    svg.setAttribute("aria-label", "");
    el.appendChild(svg);
    el.querySelector = function (selector) {
      if (String(selector).indexOf("svg") >= 0) return svg;
      return null;
    };
    return { el: el, svg: svg };
  }
  function buildTableElement(id, preview) {
    const el = doc.createElement("div");
    el.className = "sl-element";
    el.setAttribute("data-type", "table");
    previewIdAttr(el, id, preview);
    const table = doc.createElement("table");
    table.setAttribute("aria-label", "");
    el.appendChild(table);
    el.querySelector = function (selector) {
      if (String(selector).indexOf("table") >= 0) return table;
      return null;
    };
    return { el: el, table: table };
  }
  function buildTextElement(id, color, background, text) {
    const el = doc.createElement("div");
    el.className = "sl-element";
    el.setAttribute("data-type", "text");
    el.setAttribute("data-id", id);
    el.style.color = color;
    el.style.backgroundColor = background;
    const p = doc.createElement("p");
    p.textContent = text;
    el.appendChild(p);
    el.querySelector = function (selector) {
      if (String(selector).indexOf("p") >= 0) return p;
      return null;
    };
    return el;
  }

  const mediaImg = doc.createElement("img");
  mediaImg.className = "sl-media";
  mediaImg.setAttribute("alt", "");
  const thumb0 = doc.createElement("div");
  thumb0.className = "sl-thumb";
  thumb0.setAttribute("data-index", "0");
  thumb0.setAttribute("data-bg", "#ffffff");
  const thumb1 = doc.createElement("div");
  thumb1.className = "sl-thumb";
  thumb1.setAttribute("data-index", "1");
  thumb1.setAttribute("data-bg", "#ffffff");
  thumb1.appendChild(mediaImg);

  function installSlides(images, charts, tables) {
    const thumbImg = buildImageElement("img1", true);
    const thumbChart = buildChartElement("chart1", true);
    const thumbTable = buildTableElement("table1", true);
    const t1 = buildTextElement("t1", "#ffffff", "#ffffff", "Low contrast");
    const t2 = buildTextElement("t2", "#111111", "rgba(0, 0, 0, 0)", "Readable dark text");
    slides = [
      {
        index: 0, thumb: thumb0,
        elements: [thumbImg.el, thumbChart.el, thumbTable.el],
        canvasElements: [images.el, charts.el, tables.el, t1, t2]
      },
      { index: 1, thumb: thumb1, elements: [], canvasElements: [] }
    ];
    return { t1: t1, t2: t2 };
  }

  H.load(path.join("slides", "modules", "26_accessibility.js"), sandbox);

  return {
    doc: doc, raw: raw, O: O, state: state, store: store,
    canvas: canvas, mediaImg: mediaImg, thumb0: thumb0,
    buildImageElement: buildImageElement, buildChartElement: buildChartElement,
    buildTableElement: buildTableElement,
    installSlides: installSlides
  };
}

function translateCatalog(root) {
  const catalog = {
    "slides-outline-a11y-summary": "{n} item(s) need a text alternative",
    "slides-outline-untitled": "Slide {n}",
    "slides-outline-a11y-ratio": "{ratio}:1"
  };
  function translate(node) {
    if (!node) return;
    const key = node.getAttribute && node.getAttribute("data-i18n");
    if (key && catalog[key]) {
      let text = catalog[key];
      const raw = node.getAttribute("data-i18n-params");
      const params = raw ? JSON.parse(raw) : null;
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
          text = text.split("{$" + name + "}").join(String(params[name]));
        });
      }
      node.textContent = text;
    }
    (node.children || []).forEach(translate);
  }
  translate(root);
}

function main() {
  const env = makeEnv();
  const firstImage = env.buildImageElement("img1");
  const firstChart = env.buildChartElement("chart1");
  const firstTable = env.buildTableElement("table1");
  env.installSlides(firstImage, firstChart, firstTable);

  let panel = env.raw.GBSlidesAccessibility.open();
  let list = findByClass(panel, "slides-a11y-list");
  let summary = findByClass(panel, "slides-a11y-summary");
  let warningHost = findByClass(panel, "slides-a11y-warnings");

  check(!!list && list.children.length === 4,
    "current-slide data-preview-id rail elements dedupe against data-id canvas elements: " +
    (list && list.children.length));
  check((list.children || []).filter(function (row) {
    return row.children && row.children[0] && row.children[0].textContent === "Chart";
  }).length === 1 && (list.children || []).filter(function (row) {
    return row.children && row.children[0] && row.children[0].textContent === "Table";
  }).length === 1,
  "chart and table rows appear once each instead of thumb+canvas duplicates");
  check(summary && summary.textContent.indexOf("4 item(s)") === 0,
    "summary counts unique missing alternatives: " + (summary && summary.textContent));
  check(env.state.status.indexOf("5 item(s) need review") === 0,
    "status counts missing items plus contrast warnings: " + env.state.status);
  check(!!rowByTitle(list, "Image") && !!rowByTitle(list, "Chart") &&
    !!rowByTitle(list, "Table") && !!rowByTitle(list, "Slide media"),
    "missing alternatives list image, chart, table and media rows");

  translateCatalog(panel);
  check(summary && summary.textContent.indexOf("4 item(s)") === 0 &&
    summary.textContent.indexOf("{n}") < 0,
    "translated summary keeps the interpolated count instead of literal {n}: " +
    (summary && summary.textContent));
  const chartSlideLabel = rowByTitle(list, "Chart") && rowByTitle(list, "Chart").children[1];
  check(chartSlideLabel && chartSlideLabel.textContent === "Slide 1",
    "translated slide label keeps its number instead of literal {n}: " +
    (chartSlideLabel && chartSlideLabel.textContent));

  check(!!warningHost && warningHost.children.length === 1,
    "transparent rgba background is not parsed as black: " + (warningHost && warningHost.children.length));
  check(warningHost && warningHost.children[0] && warningHost.children[0].children[0] &&
    warningHost.children[0].children[0].textContent.indexOf("1.00:1") >= 0,
    "only the white-on-white text gets a contrast warning: " +
    (warningHost && warningHost.children[0] && warningHost.children[0].children[0] &&
      warningHost.children[0].children[0].textContent));

  const chartRow = rowByTitle(list, "Chart");
  const chartInput = chartRow && chartRow.children[2];
  const chartSave = findByText(chartRow, "Save");
  check(!!chartInput && !!chartSave, "chart row exposes inline description and save");
  if (chartInput && chartSave) {
    chartInput.value = "Quarterly chart";
    chartSave.click();
  }
  check(firstChart.svg.getAttribute("aria-label") === "Quarterly chart",
    "chart description is written to the inner SVG aria-label");
  check(firstChart.el.getAttribute("alt") === null,
    "chart wrapper never gets an inert alt attribute");
  check(summary && summary.textContent.indexOf("3 item(s)") === 0,
    "saving a chart description updates the summary count");
  check(list && list.children.length === 3,
    "saved chart row leaves the missing-alternatives list");
  translateCatalog(panel);
  check(summary && summary.textContent.indexOf("3 item(s)") === 0 &&
    summary.textContent.indexOf("{n}") < 0,
    "re-rendered summary keeps the updated count after locale translation: " +
    (summary && summary.textContent));

  const imageRow = rowByTitle(list, "Image");
  const decorate = imageRow && findByText(imageRow, "Mark decorative");
  check(!!decorate, "image row exposes Mark decorative");
  if (decorate) decorate.click();
  check(firstImage.img.getAttribute("aria-hidden") === "true",
    "decorative flag hides the image from assistive technology");
  check(summary && summary.textContent.indexOf("2 item(s)") === 0,
    "marking the image decorative updates the summary count");

  // Fresh DOM nodes (as after a slide re-render) must inherit stored flags.
  const secondImage = env.buildImageElement("img1");
  const secondChart = env.buildChartElement("chart1");
  const secondTable = env.buildTableElement("table1");
  env.installSlides(secondImage, secondChart, secondTable);
  panel = env.raw.GBSlidesAccessibility.open();
  list = findByClass(panel, "slides-a11y-list");
  summary = findByClass(panel, "slides-a11y-summary");
  check(secondImage.img.getAttribute("aria-hidden") === "true",
    "stored decorative flag is re-applied to freshly rendered image nodes");
  check(secondChart.svg.getAttribute("aria-label") === "Quarterly chart",
    "stored chart description is re-applied to freshly rendered SVG nodes");
  check(list && list.children.length === 2 && !!rowByTitle(list, "Table") &&
    !!rowByTitle(list, "Slide media"),
    "only the genuinely missing table and slide media rows remain after re-render");
  check(summary && summary.textContent.indexOf("2 item(s)") === 0,
    "reopened panel summary reflects stored alternatives");
  check(env.state.undos.length === 2,
    "description and decorative changes remain undoable");

  if (failures.length) {
    console.error("#4186 accessibility panel checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4186 accessibility panel checks passed: " + passed);
}

main();
