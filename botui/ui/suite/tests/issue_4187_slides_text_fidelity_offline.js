#!/usr/bin/env node
"use strict";

/* #4187 — offline checks for mixed runs, paragraph/line breaks, fill/radius,
 * multiline serialization, bullet/RTL retention and text-edit undo snapshots.
 * Run: node botui/ui/suite/tests/issue_4187_slides_text_fidelity_offline.js */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "slides", "modules");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(name) { return fs.readFileSync(path.join(MODULES, name), "utf8"); }

function textNode(value) {
  return { nodeType: 3, nodeValue: value };
}
function el(tag, options, children) {
  const node = Object.assign({
    nodeType: 1,
    tagName: String(tag).toUpperCase(),
    style: {},
    dataset: {},
    attributes: {},
    childNodes: children || [],
    className: "",
    textContent: "",
    innerHTML: "",
    getAttribute(name) { return this.attributes[name] !== undefined ? this.attributes[name] : null; },
    setAttribute(name, value) { this.attributes[name] = String(value); },
    removeAttribute(name) { delete this.attributes[name]; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    insertBefore(child) { this.childNodes.unshift(child); return child; },
    appendChild(child) { this.childNodes.push(child); return child; },
    removeChild(child) { this.childNodes = this.childNodes.filter((item) => item !== child); }
  }, options || {});
  return node;
}
function flatten(nodes) {
  const out = [];
  (nodes || []).forEach(function visit(node) {
    if (!node) return;
    out.push(node);
    if (node.childNodes) node.childNodes.forEach(visit);
  });
  return out;
}
function withQuery(root, paragraphs) {
  root.querySelector = function (selector) {
    if (selector === ".sl-text") return root;
    if (selector === "[data-bullet]") {
      return paragraphs.find((p) => p.getAttribute("data-bullet")) || null;
    }
    return null;
  };
  root.querySelectorAll = function (selector) {
    if (selector.indexOf("p") >= 0 || selector.indexOf(".sl-paragraph") >= 0) return paragraphs;
    return [];
  };
  return root;
}

const sandbox = {
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Promise: Promise,
  Date: Date,
  document: {
    cookie: "csrf_token=csrf-4187-token",
    readyState: "complete",
    addEventListener: function () {},
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function (tag) { return el(tag); },
    createTextNode: function (text) { return textNode(text); }
  },
  localStorage: { getItem: function () { return null; }, setItem: function () {} }
};
sandbox.window = sandbox;
sandbox.SlideCanvas = {};
vm.createContext(sandbox);
vm.runInContext(read("03_canvas.js"), sandbox, { filename: "03_canvas.js" });
vm.runInContext(read("09b_undo_payload.js"), sandbox, { filename: "09b_undo_payload.js" });

const Payload = sandbox.SlidesUndoPayload;
const Editing = sandbox.SlidesTextEditing;
check(!!Payload && typeof Payload.elementSnapshot === "function", "undo payload exposes elementSnapshot");
check(!!Editing && typeof Editing.serialize === "function", "canvas exposes editable text serializer");

// Fixture B: Sales bold / grew regular on a blue rounded callout.
const sales = el("SPAN", {
  className: "sl-run",
  style: { fontWeight: "700", color: "rgb(255, 255, 255)", fontSize: "32px" },
  attributes: { "data-bold": "true" }
}, [textNode("Sales ")]);
const grew = el("SPAN", {
  className: "sl-run",
  style: { fontWeight: "400", color: "rgb(255, 255, 255)", fontSize: "32px" },
  attributes: { "data-bold": "false" }
}, [textNode("grew")]);
const mixedP = el("P", { style: { textAlign: "center" } }, [sales, grew]);
const callout = el("DIV", {
  className: "sl-element",
  dataset: { type: "text", id: "el_b", rotation: "15" },
  style: {
    left: "100px", top: "80px", width: "320px", height: "120px",
    background: "#1240af", borderRadius: "20px", color: "rgb(255, 255, 255)",
    fontWeight: "bold", fontSize: "32px", textAlign: "center", transform: "rotate(15deg)"
  }
}, [mixedP]);
withQuery(callout, [mixedP]);
const snapshot = Payload.elementSnapshot(callout);
const mixed = snapshot.content.paragraphs[0];
check(snapshot.content.text === "Sales grew", "mixed-run element text stays Sales grew");
check(mixed.runs.length === 2, "mixed-run paragraph keeps two runs");
check(mixed.runs[0].text === "Sales " && mixed.runs[0].bold === true, "Sales run is bold");
check(mixed.runs[1].text === "grew" && mixed.runs[1].bold === false, "grew run stays regular");
check(snapshot.style.fill === "#1240af", "callout blue fill is captured");
check(snapshot.style.border_radius === 20, "callout roundRect radius is captured");
check(snapshot.style.text_align === "center" && snapshot.style.color === "rgb(255, 255, 255)" || snapshot.style.color === "#ffffff",
  "center alignment and white ink survive snapshot");
check(mixed.align === "center", "paragraph alignment is captured");

// Serializing an editable paragraph tree keeps paragraphs, empty lines and <br>.
const editHost = el("DIV", { className: "sl-text" }, [
  el("P", {}, [textNode("Ligne 1")]),
  el("P", {}, []),
  el("P", {}, [el("SPAN", {}, [textNode("Ligne 2")]), el("BR"), textNode("שלום")]),
  el("P", { dataset: { bullet: "•" } }, [
    el("SPAN", { className: "sl-bullet", attributes: { "aria-hidden": "true" } }, [textNode("•")]),
    textNode("Puce café")
  ])
]);
const serialized = Editing.serialize(editHost);
check(serialized === "Ligne 1\n\nLigne 2\nשלום\nPuce café",
  "editable serializer preserves paragraphs, empty line, break and strips bullet chrome: " + JSON.stringify(serialized));

// Bullet + RTL paragraph retention.
const rtlP = el("P", {
  dataset: { bullet: "•" },
  attributes: { dir: "rtl", "data-bullet": "•" },
  style: { direction: "rtl" }
}, [el("SPAN", {}, [textNode("שלום עולם")])]);
const rtlEl = el("DIV", {
  className: "sl-element",
  dataset: { type: "text", id: "el_rtl" },
  style: {}
}, [rtlP]);
withQuery(rtlEl, [rtlP]);
const rtlSnapshot = Payload.elementSnapshot(rtlEl);
check(rtlSnapshot.content.paragraphs[0].bullet === "•", "bullet glyph is captured in model snapshot");
check(rtlSnapshot.content.paragraphs[0].rtl === true, "RTL direction is captured in model snapshot");

// Restoring a snapshot paints mixed runs and shape paint back into the DOM.
const restoreHost = el("DIV", { className: "sl-text" });
const restoreEl = el("DIV", {
  className: "sl-element",
  dataset: { type: "text", id: "el_b" },
  style: {}
}, [restoreHost]);
restoreEl.querySelector = function (selector) { return selector === ".sl-text" ? restoreHost : null; };
Payload.applyToElement(restoreEl, snapshot);
check(/font-weight:700/.test(restoreHost.innerHTML) && /font-weight:400/.test(restoreHost.innerHTML),
  "undo/redo paint keeps both bold and regular runs");
check(/Sales /.test(restoreHost.innerHTML) && /grew/.test(restoreHost.innerHTML),
  "undo/redo paint restores mixed text");

// #4187 — collab catch-up/resync applies the authoritative deck after the
// initial fragment render; it must keep the structured paragraphs/runs/bullet/RTL
// instead of replacing `.sl-text` with flat textContent.
vm.runInContext(read("04f_collab_resync.js"), sandbox, { filename: "04f_collab_resync.js" });
const Resync = sandbox.SlidesCollabResync;
check(!!Resync && typeof Resync.applyDeck === "function", "collab resync module exposes applyDeck");

const syncHost = el("DIV", { className: "sl-text" });
const syncEl = el("DIV", {
  className: "sl-element",
  dataset: { type: "text", id: "el_b" },
  style: { left: "72px", top: "115.2px", width: "576px", height: "72px" }
}, [syncHost]);
syncEl.querySelector = function (selector) {
  if (selector === ".sl-text, p, span" || selector === ".sl-text") return syncHost;
  return null;
};
const syncCanvas = el("DIV", { className: "sl-canvas", id: "slide-canvas" }, [syncEl]);
syncCanvas.dataset.slideId = "0";
syncCanvas.querySelectorAll = function (selector) {
  if (selector === ".sl-element") return [syncEl];
  return [];
};
syncCanvas.querySelector = function (selector) {
  if (selector.indexOf("el_b") >= 0) return syncEl;
  return null;
};
sandbox.SlideCanvas.activeCanvas = function () { return syncCanvas; };
sandbox.SlideCanvas.elementById = function (id) { return id === "el_b" ? syncEl : null; };
sandbox.SlideCanvas.syncHandles = function () {};
sandbox.SlideCanvas.updateRotationInput = function () {};
const resyncResult = Resync.applyDeck({
  id: "deck-4187",
  slides: [{
    id: "0",
    elements: [{
      id: "el_b",
      element_type: "text",
      x: 72, y: 115.2, width: 576, height: 72, rotation: 0,
      content: {
        text: "Ligne 1\n• Puce café",
        paragraphs: [
          { align: "center", runs: [{ text: "Ligne 1", bold: true, font_size: 32, color: "ffffff" }] },
          {
            align: "center",
            bullet: "•",
            rtl: true,
            runs: [{ text: "Puce café", bold: false, font_size: 32, color: "ffffff" }]
          }
        ]
      },
      style: { rtl: true, bullet: "•", color: "ffffff" }
    }]
  }]
}, { id: "deck-4187", refresh: false });
check(resyncResult && resyncResult.ok && resyncResult.applied === 1, "resync applied the element update");
const resyncHtml = syncHost.innerHTML;
check((resyncHtml.match(/class="sl-paragraph"/g) || []).length === 2,
  "resync keeps both paragraphs instead of flattening to textContent: " + resyncHtml);
check(/<span class="sl-run"/.test(resyncHtml) && /data-bold="true"/.test(resyncHtml) &&
  /data-bold="false"/.test(resyncHtml), "resync keeps mixed run formatting: " + resyncHtml);
check(/dir="rtl"/.test(resyncHtml) && /data-bullet="•"/.test(resyncHtml) &&
  /class="sl-bullet"/.test(resyncHtml), "resync keeps RTL and bullet markup: " + resyncHtml);
check(/color:#ffffff/.test(resyncHtml), "resync emits valid CSS colors for bare hex model colors: " + resyncHtml);
check(syncHost.textContent === "", "resync did not overwrite the structured host with plain textContent");
sandbox.SlideCanvas.activeCanvas = function () { return null; };

// Wiring checks: text edits record undo, controls exist, toolbar persists bullet/RTL.
const canvasJs = read("03_canvas.js");
const toolbarJs = read("08_toolbar.js");
const undoJs = read("09_undo.js");
const slidesHtml = fs.readFileSync(path.join(SUITE, "slides", "slides.html"), "utf8");
check(/recordElementChange/.test(canvasJs) && /SlidesUndoPayload\.elementSnapshot/.test(canvasJs),
  "text edit records an undo element snapshot");
check(/applyToElement\(live,\s*element\)/.test(undoJs),
  "element undo applies the snapshot locally before refresh");
check(/data-slides-bullet/.test(toolbarJs) && /data-slides-rtl/.test(toolbarJs),
  "toolbar binds bullet and RTL controls");
check(/id="slBulletBtn"/.test(slidesHtml) && /id="slRtlBtn"/.test(slidesHtml),
  "Slides toolbar exposes bullet and RTL controls");
check(/paste/.test(canvasJs) && /insertPlainText/.test(canvasJs),
  "editable text handles multiline paste");

if (failures.length) {
  console.error(`\n${failures.length} failure(s), ${passed} passed`);
  process.exit(1);
}
console.log(`ok — ${passed} checks passed`);
