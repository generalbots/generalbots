#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline regression for unsupported Slides media representation and
 * compatibility warnings. Run:
 *   node botui/ui/suite/tests/issue_4186_slides_media_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const SLIDES = path.join(SUITE, "slides");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(file) { return fs.readFileSync(file, "utf8"); }

const importSource = read(path.join(ROOT, "botserver/crates/botslides/src/pptx/import.rs"));
const preserveExportSource = read(path.join(ROOT, "botserver/crates/botslides/src/pptx/preserve_export.rs"));
const patchReportSource = read(path.join(ROOT, "botserver/crates/botslides/src/types/patch_report.rs"));
const importNoticeSource = read(path.join(ROOT, "botserver/crates/botslides/src/import_notice.rs"));
const importPersistSource = read(path.join(ROOT, "botserver/crates/botslides/src/handlers/import_persist.rs"));
const initSource = read(path.join(SLIDES, "modules/99_init.js"));
const toolbarSource = read(path.join(SLIDES, "modules/08_toolbar.js"));

// --- backend contract -------------------------------------------------------

check(importSource.indexOf('element_type: "media".to_string()') >= 0,
  "unsupported media imports as an honest media element");
check(importSource.indexOf("picture_media_reference") >= 0 &&
  importSource.indexOf("media_kind_from_bytes") >= 0 &&
  importSource.indexOf("ftyp") >= 0,
  "import detects video/audio relationships and mp4 content by signature");
check(importSource.indexOf('_ => "image/png"') < 0,
  "unknown/media parts never fall back to image/png");
check(importSource.indexOf("shape_type: Some(kind.to_string())") >= 0 &&
  importSource.indexOf("alt: media_name.or(alt).or(name)") >= 0 &&
  importSource.indexOf("src: poster") >= 0,
  "media placeholder keeps honest media metadata and a real poster only");
check(importSource.indexOf("read_part_bytes(archive, path)") >= 0 &&
  importSource.indexOf("image_mime_for(path, &image_bytes)") >= 0,
  "poster bytes are validated as image content before encoding");
check(importNoticeSource.indexOf('"unsupported_media_preserved"') >= 0 &&
  importNoticeSource.indexOf("pub(crate) fn compatibility_warnings") >= 0,
  "import notice module emits unsupported_media_preserved warnings");
check(importPersistSource.indexOf('"compatibility_warnings".to_string()') >= 0,
  "import response carries compatibility_warnings");
check(patchReportSource.indexOf("UnsupportedMediaPreserved") >= 0 &&
  patchReportSource.indexOf('"unsupported_media_preserved"') >= 0,
  "export patch report has the unsupported_media_preserved warning code");
check(preserveExportSource.indexOf("unsupported_media_warnings") >= 0 &&
  preserveExportSource.indexOf('Some("media_rebuild_unsupported")') >= 0 &&
  preserveExportSource.indexOf("report.warnings.extend(media_warnings.iter().cloned())") >= 0,
  "preserved no-edit export warns while unsafe media rebuilds are refused");

// --- media fixture ----------------------------------------------------------

const MEDIA_DECK = {
  id: "deck-4186",
  name: "UnsupportedMedia",
  slides: [{
    id: "pptx:256:ppt/slides/slide1.xml",
    layout: "blank",
    elements: [
      {
        id: "pptx-picture-3",
        element_type: "media",
        x: 72, y: 144, width: 288, height: 162, rotation: 0, z_index: 1,
        locked: true,
        content: {
          text: "Video (preserved, read-only)",
          alt: "media1.mp4",
          shape_type: "video",
          src: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
        },
        style: { fill: "#f1f5f9", color: "#475569", font_size: 14, text_align: "center" },
        animations: []
      }
    ],
    background: { bg_type: "solid", color: "#ffffff" }
  }],
  compatibility_warnings: [{
    code: "unsupported_media_preserved",
    slide: 0,
    kind: "video",
    media_type: "video",
    name: "media1.mp4"
  }]
};

check(MEDIA_DECK.slides[0].elements.every(function (element) {
  return element.element_type !== "image" ||
    !/data:image\/[^;]+;base64,AAAAGGZ0eXBtcDQy/.test(String(element.content && element.content.src));
}), "fixture never mislabels raw mp4 bytes as image/png");
check(JSON.stringify(MEDIA_DECK).indexOf("AAAAGGZ0eXBtcDQy") < 0,
  "fixture does not embed the mp4 ftyp payload in any element source");
check(MEDIA_DECK.slides[0].elements[0].content.shape_type === "video" &&
  MEDIA_DECK.slides[0].elements[0].content.src.indexOf("data:image/png;base64,") === 0,
  "fixture carries a video placeholder with a real PNG poster");

// --- UI compatibility warning state ----------------------------------------

function fakeNode(tag) {
  var node = {
    tagName: String(tag || "div").toUpperCase(),
    className: "",
    textContent: "",
    dataset: {},
    attributes: {},
    children: [],
    style: {},
    parentNode: null,
    appendChild: function (child) {
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    removeChild: function (child) {
      var index = this.children.indexOf(child);
      if (index >= 0) this.children.splice(index, 1);
      child.parentNode = null;
      return child;
    },
    setAttribute: function (name, value) {
      this.attributes[name] = String(value);
      if (name === "class") this.className = String(value);
    },
    getAttribute: function (name) {
      if (name === "class") return this.className;
      return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
    },
    removeAttribute: function (name) { delete this.attributes[name]; },
    addEventListener: function () {},
    querySelector: function (selector) {
      if (selector === ".sl-view-header") {
        return this.children.filter(function (child) { return child.className === "sl-view-header"; })[0] || null;
      }
      if (selector === ".sl-deck-state") {
        return this.children.filter(function (child) { return child.className === "sl-deck-state"; })[0] || null;
      }
      if (selector === ".sl-deck-warning") {
        return this.children.filter(function (child) { return child.className === "sl-deck-warning"; })[0] || null;
      }
      if (selector === "#slides-content .sl-view" || selector === ".sl-view[data-presentation-id]") {
        return this._view || null;
      }
      return null;
    },
    querySelectorAll: function () { return []; }
  };
  return node;
}

const header = fakeNode("div");
header.className = "sl-view-header";
const deckState = fakeNode("div");
deckState.className = "sl-deck-state";
header.appendChild(deckState);
const view = fakeNode("div");
view.className = "sl-view";
view.dataset.presentationId = "deck-4186";
view.children.push(header);
view.querySelector = function (selector) {
  if (selector === ".sl-view-header") return header;
  return null;
};
const windowRoot = fakeNode("div");
windowRoot._view = view;
windowRoot.querySelector = function (selector) {
  if (selector === "#slides-content .sl-view" || selector === ".sl-view[data-presentation-id]") return view;
  if (selector === "#presTitle") return null;
  if (selector === "[data-gb-app=\"slides\"]") return null;
  return null;
};
windowRoot.dataset = {};

const doc = {
  cookie: "csrf_token=csrf-4186-token",
  readyState: "loading",
  addEventListener: function () {},
  querySelector: function (selector) {
    if (selector === "[id^=\"window-body-slides\"]") return windowRoot;
    return null;
  },
  querySelectorAll: function () { return []; },
  getElementById: function () { return null; },
  createElement: fakeNode,
  body: fakeNode("body"),
  documentElement: fakeNode("html")
};
const sandbox = {
  console: console,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Date: Date,
  Error: Error,
  Promise: Promise,
  RegExp: RegExp,
  isFinite: isFinite,
  parseInt: parseInt,
  parseFloat: parseFloat,
  decodeURIComponent: decodeURIComponent,
  encodeURIComponent: encodeURIComponent,
  document: doc,
  addEventListener: function () {},
  gbT: function (key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
        text = text.split("{ $" + name + " }").join(String(params[name]));
      });
    }
    return text;
  }
};
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
vm.runInContext(read(path.join(SLIDES, "modules/98_open_guard.js")), sandbox,
  { filename: "98_open_guard.js" });
vm.runInContext(initSource, sandbox, { filename: "99_init.js" });

const notice = sandbox.gbSlidesImportFidelityNotice(MEDIA_DECK);
check(typeof notice === "string" && notice.length > 0,
  "opening a media deck computes a compatibility notice");
check(/video/i.test(notice) && /read-only|export|editing/i.test(notice),
  "compatibility notice names the unsupported video and advises review: " + notice);
check(sandbox.gbSlidesImportFidelityNotice({ slides: [{ elements: [{ element_type: "text" }] }] }) === "",
  "ordinary decks keep no compatibility warning");
check(sandbox.gbSlidesImportFidelityNotice({
  slides: [],
  compatibility_warnings: [{ code: "unsupported_media_preserved", media_type: "video" }]
}).indexOf("video") >= 0,
  "server compatibility_warnings also surface when element details are absent");

sandbox.gbSlidesSetDeckMeta({
  id: "deck-4186",
  persisted: true,
  source: { kind: "device", file: "UnsupportedMedia.pptx" },
  saveTarget: { bucket: "gbo", path: "users/u1/presentations/deck-4186.json" },
  localOnlyObjects: [],
  compatibilityWarnings: ["unsupported_media_preserved"],
  notice: notice
});
const warningNode = header.querySelector(".sl-deck-warning");
check(!!warningNode, "compatibility warning renders in the deck header warning state");
check(warningNode && warningNode.className === "sl-deck-warning" &&
  warningNode.getAttribute("role") === "status" &&
  warningNode.getAttribute("aria-live") === "polite",
  "deck warning is an accessible status region");
check(warningNode && warningNode.getAttribute("data-slides-deck-warning-codes") === "unsupported_media_preserved",
  "deck warning carries the compatibility warning code");
check(warningNode && /video/i.test(warningNode.textContent),
  "deck warning text names the preserved unsupported media");

check(initSource.indexOf("compatibilityWarningCodes") >= 0 &&
  initSource.indexOf("importFidelityNotice(presentation)") >= 0,
  "library/reopen path derives the compatibility warning from the stored deck");
check(initSource.indexOf("data-slides-deck-warning-codes") >= 0,
  "deck warning state exposes its warning codes");
check(toolbarSource.indexOf('if (fidelity === "preserved") return null;') >= 0,
  "a preserved PPTX export is never presented as a degraded rebuild");

if (failures.length) {
  console.error("#4186 slides media checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4186 slides media checks passed: " + passed);
