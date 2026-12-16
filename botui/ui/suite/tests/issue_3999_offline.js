#!/usr/bin/env node
"use strict";

/*
 * #3999 — Vision reads only the area the user chose.
 *
 * Offline regression: the selection lives in normalised source space, the crop
 * is decoded from the original file on an explicit read, and only those pixels
 * leave the browser. The controller is exercised on a small fake DOM: pointer,
 * keyboard, numeric bounds, reset, cancel and the read gate.
 *
 * Run: node botui/ui/suite/tests/issue_3999_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = path.join(ROOT, "botui/ui/suite/vision/modules/23_vision_selection.js");
const CORE = path.join(ROOT, "botui/ui/suite/vision/modules/23_vision_selection_core.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "vision-selection-choose",
  "vision-selection-reset",
  "vision-selection-read",
  "vision-selection-hint",
  "vision-selection-invalid",
  "vision-selection-summary",
  "vision-selection-area-label",
  "vision-selection-left",
  "vision-selection-top",
  "vision-selection-width",
  "vision-selection-height",
  "vision-selection-stale",
  "vision-selection-empty"
];

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function close(actual, expected, label) {
  assert.ok(Math.abs(actual - expected) < 0.0002, `${label} (${actual} != ${expected})`);
  passed += 1;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

/* ── Fake DOM, only what the controller touches ───────────────────────── */
function fakeElement(id, tag) {
  const node = {
    id, tagName: (tag || "div").toUpperCase(), style: {}, hidden: false,
    disabled: false, value: "", attrs: {}, listeners: {}, children: [], focused: false,
    classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    removeEventListener() {},
    emit(type, event) {
      (this.listeners[type] || []).forEach((fn) => fn(Object.assign({ target: this }, event)));
    },
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    removeAttribute(name) { delete this.attrs[name]; },
    focus() { this.focused = true; },
    querySelectorAll(selector) { return selector === "[data-handle]" ? this.children : []; },
    contains(target) { return target === this || this.children.includes(target); },
    closest(selector) {
      return selector === "[data-handle]" && this.attrs["data-handle"] ? this : null;
    }
  };
  return node;
}

function fakeDocument() {
  const nodes = {};
  const doc = { getElementById(id) { return nodes[id] || null; } };
  ["visionSourceStage", "visionSelectionLayer", "visionSelectionBox", "visionSelectionControls",
    "visionSelectionStatus", "btnChooseArea", "btnResetArea", "btnReadSelection",
    "visionAreaLeft", "visionAreaTop", "visionAreaWidth", "visionAreaHeight"].forEach((id) => {
    nodes[id] = fakeElement(id);
  });
  const box = nodes.visionSelectionBox;
  ["nw", "ne", "sw", "se"].forEach((handle) => {
    const node = fakeElement("", "span");
    node.setAttribute("data-handle", handle);
    box.children.push(node);
  });
  const stage = nodes.visionSourceStage;
  stage.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 100 });
  ["visionAreaLeft", "visionAreaTop", "visionAreaWidth", "visionAreaHeight"].forEach((id) => {
    nodes[id].tagName = "INPUT";
  });
  return { doc, nodes };
}

function loadModule(window) {
  const context = { window, console, Math, Number, Promise, Uint8Array, Object, Array, String, Error };
  context.window.document = window.document;
  vm.runInNewContext(fs.readFileSync(CORE, "utf8"), context, { filename: CORE });
  vm.runInNewContext(fs.readFileSync(MODULE, "utf8"), context, { filename: MODULE });
  return window.GBVisionSelection;
}

function meet() {
  const { doc, nodes } = fakeDocument();
  const events = [];
  const reads = [];
  const window = {
    document: doc, listeners: {},
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    emit(type, event) { (this.listeners[type] || []).forEach((fn) => fn(event)); }
  };
  const api = loadModule(window);
  const controller = api.create({
    root: doc,
    onChange(detail) { events.push(detail); },
    onRead(region) { reads.push(region); }
  });
  return { api, controller, nodes, window, events, reads };
}

function pointer(x, y, target) {
  return { clientX: x, clientY: y, button: 0, target, preventDefault() {} };
}

/* ── Normalised space, clamping and whole-pixel edges ─────────────────── */
{
  const { api } = meet();
  const rect = api.pixelRect({ left: 0.1, top: 0.2, width: 0.3, height: 0.4 }, 1000, 500);
  check(rect && rect.left === 100 && rect.top === 100 && rect.width === 300 && rect.height === 200,
    "normalised bounds map to whole source pixels");

  const right = api.pixelRect({ left: 0.5, top: 0, width: 0.5, height: 1 }, 1001, 10);
  check(right && right.left + right.width === 1001, "the right edge is clamped to the source width");
  check(api.pixelRect({ left: 1, top: 0, width: 0, height: 0.5 }, 100, 100) === null,
    "an empty selection has no pixel rectangle");
  check(api.pixelRect({ left: 0.9995, top: 0, width: 0.0005, height: 1 }, 800, 10) === null,
    "a sub-pixel edge is refused instead of reading outside the image");
  check(api.pixelRect({ left: 0.2, top: 0.2, width: 0.6, height: 0.6 }, 0, 100) === null,
    "a missing source size is refused");

  const normalized = api.normalizeRegion({ left: -0.2, top: 0.9, width: 0.4, height: 0.4 });
  check(normalized.left === -0.2 && normalized.width === 0.4,
    "an out-of-bounds origin stays visible for validation");
  check(!api.validRegion(normalized), "an out-of-bounds origin is invalid");
  check(api.validRegion({ left: 0, top: 0, width: 0.6, height: 0.6 }), "an in-bounds area is valid");
  check(!api.validRegion({ left: 0.9, top: 0, width: 0.2, height: 0.2 }),
    "an area past the right edge is invalid");
  check(!api.validRegion({ left: 0, top: 0, width: 0.005, height: 0.5 }),
    "an area narrower than 1% is invalid");

  check(api.signature({ left: 0.1, top: 0.2, width: 0.3, height: 0.4 }) === "0.1000,0.2000,0.3000,0.4000",
    "the signature is stable for pairing a result with its crop");
  check(api.signature(null) === "", "no area has an empty signature");
}

/* ── The crop contains only the chosen rectangle ──────────────────────── */
{
  const { api } = meet();
  const width = 4;
  const height = 4;
  const pixels = [];
  for (let y = 0; y < height; y += 1) {
    pixels.push([]);
    for (let x = 0; x < width; x += 1) pixels[y].push(x + y * width);
  }
  const source = { drawable: { kind: "matrix" }, width, height };
  const canvas = {
    width: 0, height: 0, _pixels: [],
    getContext() {
      return {
        drawImage(_source, sx, sy, sw, sh, dx, dy) {
          assert.strictEqual(dx, 0);
          assert.strictEqual(dy, 0);
          canvas.width = sw;
          canvas.height = sh;
          for (let y = 0; y < sh; y += 1) {
            canvas._pixels.push([]);
            for (let x = 0; x < sw; x += 1) canvas._pixels[y].push(pixels[sy + y][sx + x]);
          }
        }
      };
    },
    toDataURL() {
      return "data:image/png;base64," + Buffer.from(JSON.stringify(this._pixels)).toString("base64");
    }
  };
  const crop = api.cropToCanvas(source, { left: 0.25, top: 0.25, width: 0.5, height: 0.5 },
    { createCanvas: () => canvas });
  check(crop && crop.rect.left === 1 && crop.rect.top === 1 && crop.rect.width === 2 && crop.rect.height === 2,
    "a quarter-area crop maps to the middle 2x2 pixels");
  const decoded = JSON.parse(Buffer.from(crop.canvas.toDataURL().split(",")[1], "base64").toString());
  check(JSON.stringify(decoded) === JSON.stringify([[5, 6], [9, 10]]),
    "decoded request pixels contain only the selected rectangle");
  const flat = decoded.flat();
  check(flat.every((value) => value === 5 || value === 6 || value === 9 || value === 10),
    "no pixel from outside the rectangle reaches the request");
}

/* ── Controller: choose, drag, resize, keyboard, bounds, reset ─────────── */
{
  const env = meet();
  const { controller, nodes, window, events, reads } = env;
  controller.enable();
  check(nodes.visionSelectionControls.hidden === false, "the controls appear with the preview");
  check(controller.region() === null && nodes.btnReadSelection.disabled, "an empty area blocks the read action");

  nodes.btnChooseArea.emit("click", {});
  check(controller.region() && controller.valid(), "Choose area seeds an editable region");
  check(events[events.length - 1].source === "choose", "choosing announces the new area");
  check(!nodes.btnReadSelection.disabled, "a valid area enables Read selection");

  nodes.visionSelectionBox.emit("keydown", { key: "ArrowRight", preventDefault() {} });
  close(controller.region().left, 0.21, "ArrowRight moves the area by one percent");
  nodes.visionSelectionBox.emit("keydown", { key: "ArrowUp", altKey: true, preventDefault() {} });
  close(controller.region().height, 0.59, "Alt+ArrowUp shrinks the area from its bottom edge");
  nodes.visionSelectionBox.emit("keydown", { key: "Escape", preventDefault() {} });
  check(controller.region() === null && nodes.btnReadSelection.disabled,
    "Escape cancels the area and never reads");

  nodes.btnChooseArea.emit("click", {});
  const stage = nodes.visionSourceStage;
  stage.emit("pointerdown", pointer(50, 25, stage));
  window.emit("pointermove", pointer(150, 75));
  window.emit("pointerup", pointer(150, 75));
  const dragged = controller.region();
  close(dragged.left, 0.25, "a drag sets the left edge");
  close(dragged.top, 0.25, "a drag sets the top edge");
  close(dragged.width, 0.5, "a drag sets the width");
  close(dragged.height, 0.5, "a drag sets the height");
  check(reads.length === 0, "drawing a region never starts a read");

  const corner = nodes.visionSelectionBox.children[0];
  stage.emit("pointerdown", pointer(50, 25, corner));
  window.emit("pointermove", pointer(70, 35));
  window.emit("pointerup", pointer(70, 35));
  close(controller.region().left, 0.35, "the north-west handle moves the left edge");
  close(controller.region().width, 0.4, "the north-west handle keeps the right edge fixed");
  check(reads.length === 0, "resizing never starts a read");
}

/* ── Numeric bounds, validation, stale pairing and reset ──────────────── */
{
  const env = meet();
  const { controller, nodes, events, reads } = env;
  controller.enable();
  nodes.btnChooseArea.emit("click", {});

  nodes.visionAreaLeft.value = "10";
  nodes.visionAreaLeft.emit("input", {});
  nodes.visionAreaTop.value = "10";
  nodes.visionAreaTop.emit("input", {});
  nodes.visionAreaWidth.value = "30";
  nodes.visionAreaWidth.emit("input", {});
  nodes.visionAreaHeight.value = "20";
  nodes.visionAreaHeight.emit("input", {});
  const typed = controller.region();
  close(typed.left, 0.1, "a typed left bound reaches the region");
  close(typed.width, 0.3, "a typed width bound reaches the region");
  check(controller.valid() && !nodes.btnReadSelection.disabled, "typed in-bounds numbers enable the read");

  nodes.visionAreaLeft.value = "95";
  nodes.visionAreaLeft.emit("input", {});
  check(controller.valid() === false && nodes.btnReadSelection.disabled,
    "an area pushed outside the image blocks the read");
  check(nodes.visionSelectionStatus.getAttribute("data-tone") === "danger",
    "the invalid area is announced in the live status");

  const before = reads.length;
  nodes.btnReadSelection.emit("click", {});
  check(reads.length === before, "an invalid area never calls the read callback");

  nodes.visionAreaLeft.value = "10";
  nodes.visionAreaLeft.emit("input", {});
  nodes.btnReadSelection.emit("click", {});
  check(reads.length === before + 1 && controller.valid(), "Read selection hands over the valid region once");

  const signature = controller.signature();
  check(signature.length > 0 && events.some((event) => event.signature === signature),
    "every change reports the signature a result is paired with");

  nodes.btnResetArea.emit("click", {});
  check(controller.region() === null && reads.length === before + 1,
    "Reset area clears the selection without reading");
}

/* ── Source wiring: one request path for OCR, table and barcode ───────── */
{
  const html = read("botui/ui/suite/vision/vision.html");
  const js = read("botui/ui/suite/vision/vision.js");
  const css = read("botui/ui/suite/vision/vision-selection.css").replace(/\/\*[\s\S]*?\*\//g, "");

  check(html.includes('id="visionSelectionLayer"') && html.includes('id="visionSelectionBox"'),
    "the preview carries a selection layer and box");
  check(html.indexOf("23_vision_selection_core.js") !== -1 &&
    html.indexOf("23_vision_selection_core.js") < html.indexOf("23_vision_selection.js") &&
    html.indexOf("23_vision_selection.js") < html.indexOf("vision.js?v="),
    "the selection modules load, core first, before the app script");
  check(html.includes('id="visionSelectionStatus" role="status" aria-live="polite"'),
    "the selection status is a polite live region");
  check((html.match(/type="number"/g) || []).length === 4, "four numeric bounds are exposed");
  check((html.match(/inputmode="decimal"/g) || []).length === 4, "the numeric bounds accept decimal input");
  check(html.includes('id="btnChooseArea"') && html.includes('id="btnResetArea"') &&
    html.includes('id="btnReadSelection"'), "Choose, Reset and Read are separate actions");

  check(js.includes("module.cropFile(file, region)"), "the read path crops the original file");
  check(js.includes("image_url: payload.dataUrl"), "the OCR request carries the crop, not the full data URL");
  check(!js.includes("image_url: imageUrl"), "the old full-image OCR body is gone");
  check(js.includes("parameters.region = request.region") && js.includes("source_sha256"),
    "the region and the source digest travel with the request");
  check(js.includes("barcodeBody.append(\"file\", barcodePayload.blob"),
    "the barcode request also uses the cropped bytes");
  check(js.includes("data_base64: String(payload.dataUrl || \"\")"),
    "table extraction crops through the same payload");
  check(js.includes("state.resultRegion = request.region || \"\""),
    "a result is stored with the area it was read from");
  check(js.includes("state.resultRegion || \"\") === selectionSignature()"),
    "a stale result is detected by comparing signatures");
  check(js.includes("vision-selection-stale") && js.includes("fromReview ? \"\" : areaNote()"),
    "the stale note is rendered outside the recorded review");
  check(js.includes("state.token += 1") && js.includes("function selectionChanged()"),
    "moving the area invalidates an in-flight request");
  check(js.includes("function readSelection()") && js.includes("analyzeImage(state.file)"),
    "only the read action starts OCR");
  check(!/btnChooseArea[\s\S]{0,160}analyzeImage/.test(js), "Choose area does not start OCR");
  check(js.includes("selection.reset({ source: \"file\", silent: true })"),
    "a new file clears the old area without emitting a change");

  check(css.includes("var(--id-overlay)") && css.includes("var(--id-accent)"),
    "the selection uses identity tokens");
  check(/min-height:\s*44px/.test(css), "the controls keep 44 px touch targets");
  check(!/#[0-9a-fA-F]{3,6}/.test(css), "the selection styles add no ad-hoc colours");
  check(css.includes("touch-action: none"), "dragging does not scroll the page on touch");
  check(css.includes("@media (max-width: 550px)"), "a narrow window stacks the preview");
}

/* ── All ten catalogs carry the new copy ─────────────────────────────── */
for (const locale of LOCALES) {
  const catalog = read(`botlib/locales/${locale}/vision-selection.ftl`);
  for (const key of KEYS) {
    check(catalog.includes(`${key} =`), `${locale} carries ${key}`);
  }
  check(!read(`botlib/locales/${locale}/suite-apps-extra.ftl`).includes("vision-selection-choose ="),
    `${locale} keeps the selection copy in its own catalog`);
}

const pt = read("botlib/locales/pt-BR/vision-selection.ftl");
check(pt.includes("vision-selection-read = Ler seleção") &&
  pt.includes("vision-selection-invalid = A área deve ficar"),
  "pt-BR carries translated selection copy, not the English fallback");

/* ── cropFile: the request payload is the crop, never the full source ─── */
{
  const { api } = meet();
  const pixels = [[0, 1, 2, 3], [4, 5, 6, 7], [8, 9, 10, 11], [12, 13, 14, 15]];
  const canvas = {
    getContext() {
      return {
        drawImage(_source, sx, sy, sw, sh) {
          canvas.width = sw;
          canvas.height = sh;
          canvas._pixels = [];
          for (let y = 0; y < sh; y += 1) {
            canvas._pixels.push([]);
            for (let x = 0; x < sw; x += 1) canvas._pixels[y].push(pixels[sy + y][sx + x]);
          }
        }
      };
    },
    toDataURL() {
      return "data:image/png;base64," + Buffer.from(JSON.stringify(this._pixels)).toString("base64");
    },
    toBlob(callback) { callback({ type: "image/png", pixels: this._pixels }); }
  };
  const opts = {
    createBitmap: () => Promise.resolve({ width: 4, height: 4, drawable: {}, close() {} }),
    createCanvas: () => canvas
  };
  api.cropFile({ name: "slip.png" }, { left: 0.25, top: 0.25, width: 0.5, height: 0.5 }, opts)
    .then((crop) => {
      check(crop.signature === "0.2500,0.2500,0.5000,0.5000", "the crop carries its exact area signature");
      check(crop.width === 2 && crop.height === 2, "the crop reports the requested pixel size");
      check(String(crop.dataUrl).indexOf("data:image/png;base64,") === 0, "the request payload is a PNG crop");
      const decoded = JSON.parse(Buffer.from(crop.dataUrl.split(",")[1], "base64").toString());
      check(JSON.stringify(decoded) === JSON.stringify([[5, 6], [9, 10]]),
        "cropFile encodes only the selected pixels");
      check(crop.blob && crop.blob.type === "image/png", "the same crop is a blob for multipart requests");
      return api.cropFile({ name: "slip.png" }, { left: 1.2, top: 0, width: 0.2, height: 0.2 }, opts)
        .then(() => { throw new Error("an out-of-bounds crop must be refused"); },
          (error) => check(/area/i.test(error.message), "an out-of-bounds crop is refused before drawing"));
    })
    .then(() => {
      console.log(`issue_3999_offline: ${passed} checks passed`);
    })
    .catch((error) => {
      console.error("issue_3999_offline: FAIL", error);
      process.exit(1);
    });
}
