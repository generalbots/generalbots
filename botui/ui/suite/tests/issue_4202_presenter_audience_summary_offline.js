#!/usr/bin/env node
"use strict";

/*
 * #4202 — offline regression for presenter notes/audience window behavior and
 * the pre-show unsupported summary.
 *
 * Covers:
 *  1. Presenter notes stay keyed to the resolved slide and stale responses are
 *     discarded when the presenter advances.
 *  2. A multi-window audience surface is slide-output only (no notes/controls)
 *     and falls back to the single-screen surface when popups are blocked or
 *     closed.
 *  3. The presenter summary lists unsupported builds, animations, transitions
 *     and media with slide/type detail instead of ignoring them.
 *
 * Run: node botui/ui/suite/tests/issue_4202_presenter_audience_summary_offline.js
 */

const fs = require("fs");
const path = require("path");
const H = require("./shared_ui_harness.js");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "slides", "modules");
const BACKEND = path.resolve(SUITE, "..", "..", "..", "botserver", "crates", "botslides", "src");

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

function delay(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms); });
}

function findByText(node, text) {
  if (!node) return null;
  if (node.textContent === text) return node;
  const children = node.children || [];
  for (let i = 0; i < children.length; i += 1) {
    const found = findByText(children[i], text);
    if (found) return found;
  }
  return null;
}

function makeSandbox(options) {
  const opts = options || {};
  const doc = H.makeDocument();
  doc.readyState = "loading";
  const sandbox = H.makeSandbox(doc);
  const window = sandbox.raw;

  const canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  canvas.setAttribute("data-slide-key", "s1");
  canvas.setAttribute("data-page-width", "960");
  canvas.setAttribute("data-page-height", "540");
  doc.body.appendChild(canvas);

  const presenterBtn = doc.createElement("button");
  presenterBtn.id = "presenterBtn";
  presenterBtn.textContent = "Presenter View";
  doc.body.appendChild(presenterBtn);

  const host = doc.createElement("div");
  host.id = "sidebar-thumbs";
  host.setAttribute("data-window-total", "3");
  doc.body.appendChild(host);

  const nodes = [];
  for (let index = 0; index < 3; index += 1) {
    const node = doc.createElement("div");
    node.className = "sl-thumb";
    node.setAttribute("data-index", String(index));
    node.setAttribute("data-slide", String(index));
    node.setAttribute("data-thumb-key", "s" + (index + 1));
    node.setAttribute("data-page-width", "960");
    node.setAttribute("data-page-height", "540");
    node.isConnected = true;
    nodes.push(node);
  }
  window.GBSlidesThumbWindow = {
    stateOf: function () { return null; },
    railNodes: function () { return nodes.slice(); },
    isActive: function () { return false; },
    scrollToIndex: function () { return null; }
  };

  ["51_delivery_state.js", "54_delivery_sections.js", "56_delivery_rehearsal.js", "59_delivery_init.js"]
    .forEach(function (name) {
      H.load(path.join("slides", "modules", name), sandbox);
    });

  const D = window.GBSlidesDelivery;
  window.getSlidesPresentationId = function () { return "deck-4202"; };
  nodes.forEach(function (node, index) {
    node.click = function () {
      canvas.setAttribute("data-slide-id", String(index));
      canvas.setAttribute("data-slide-key", "s" + (index + 1));
      D.notifySlideChanged();
    };
  });
  D.renderScene = function (targetHost, target, renderOptions) {
    const info = renderOptions && renderOptions.info ? renderOptions.info : D.resolveSlide(target);
    if (!targetHost || !info) return false;
    targetHost.textContent = "SCENE " + info.key;
    targetHost.setAttribute("data-slide-key", info.key);
    targetHost.setAttribute("data-slide-index", String(info.index));
    return true;
  };
  D.preloadScene = function (target, callback) {
    if (typeof callback === "function") callback(true);
    return true;
  };

  const notes = opts.notes || { 0: "Notes alpha", 1: "Notes beta", 2: "Notes gamma" };
  const summaryMedia = Array.isArray(opts.summaryMedia) ? opts.summaryMedia : [];
  const requests = [];
  window.fetch = function (url) {
    const parsed = new URL(String(url), "https://example.test");
    const index = Number(parsed.searchParams.get("slide_index"));
    const slideIndex = parsed.pathname.indexOf("/presenter/summary") >= 0 ? null : index;
    const response = {
      ok: true,
      json: function () {
        return Promise.resolve(slideIndex === null ? {
          presentation_id: "deck-4202", slides: 3, builds: [], animations: [],
          transitions: [], media: summaryMedia, timing: [], static_fallback: summaryMedia.length > 0
        } : { slide_index: slideIndex, notes: notes[slideIndex] || "" });
      }
    };
    if (opts.delaySlide === slideIndex) {
      return new Promise(function (resolve) {
        setTimeout(function () { resolve(response); }, 15);
      });
    }
    requests.push({ url: String(url), slideIndex: slideIndex });
    return Promise.resolve(response);
  };

  const popupDoc = H.makeDocument();
  const popup = {
    document: popupDoc,
    closed: false,
    focused: false,
    focusedCount: 0,
    close: function () { this.closed = true; },
    focus: function () { this.focused = true; this.focusedCount += 1; }
  };
  if (opts.allowPopup !== false) {
    window.open = function () { return popup; };
  } else {
    window.open = function () { return null; };
  }

  function dispatchKey(key) {
    const event = {
      key: key,
      target: doc.body,
      preventDefault: function () {},
      stopPropagation: function () {}
    };
    (doc._listeners.keydown || []).slice().forEach(function (handler) { handler(event); });
  }

  return {
    doc: doc, window: window, D: D, canvas: canvas, presenterBtn: presenterBtn,
    nodes: nodes, popup: popup, popupDoc: popupDoc, requests: requests, dispatchKey: dispatchKey
  };
}

function modelFixture() {
  return {
    id: "deck-4202",
    slides: [
      { id: "s1", elements: [] },
      {
        id: "s2",
        transition_config: { transition_type: "morph", sound: { src: "x.wav", name: "chime" } },
        timing: { advance_after_time: 5 },
        elements: [
          {
            id: "vid-2", element_type: "video",
            animations: [{ animation_type: "fade", trigger: "on_click" }]
          },
          {
            id: "txt-2", element_type: "text",
            animations: [{ animation_type: "paragraph-build", trigger: "on_click" }]
          }
        ]
      },
      { id: "s3", elements: [{ id: "audio-3", element_type: "audio", animations: [] }] }
    ]
  };
}

async function multiWindowAndNotes() {
  const env = makeSandbox();
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = modelFixture();
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;

  env.doc.activeElement = env.doc.body;
  D.presenter.start({ from: "current", presenter: true });
  await delay(5);

  const summary = env.doc.getElementById("sd-presenter-summary");
  check(summary && summary.textContent.indexOf("Unsupported transitions: 1") >= 0,
    "summary lists unsupported morph/sound transition");
  check(summary && summary.textContent.indexOf("Unsupported animations: 2") >= 0,
    "summary lists every unsupported animation");
  check(summary && summary.textContent.indexOf("Unsupported builds: 1") >= 0,
    "summary lists unsupported paragraph builds");
  check(summary && summary.textContent.indexOf("Unsupported media: 2") >= 0,
    "summary lists video and audio media");
  check(summary && summary.textContent.indexOf("Original timing preserved") >= 0,
    "summary discloses preserved original timing");
  check(summary && summary.textContent.indexOf("slide 2: morph+sound") >= 0,
    "summary names slide and transition reasons");
  const counts = summary && summary.getAttribute("data-unsupported-counts");
  check(counts && JSON.parse(counts).animations === 2, "summary exposes structured counts");

  check(D.presenter.audienceMode() === "window", "audience opens in a separate window when allowed");
  const popupRoot = env.popupDoc.getElementById("sd-audience-window");
  check(!!popupRoot, "audience popup builds an audience-only root");
  check(popupRoot && popupRoot.getAttribute("data-role") === "audience",
    "audience popup root carries the audience role");
  check(popupRoot && popupRoot.textContent === "SCENE s1",
    "audience popup renders the current slide scene");
  check(popupRoot && !findByText(popupRoot, "Notes alpha") && !popupRoot.textContent.includes("Notes"),
    "audience popup never shows speaker notes");
  check(popupRoot && popupRoot.children.length === 0 && !(popupRoot.querySelectorAll &&
    popupRoot.querySelectorAll("button,input,select,textarea,a").length),
    "audience popup contains no controls");

  const notesNode = env.doc.getElementById("sd-presenter-notes");
  check(notesNode && notesNode.textContent === "Notes alpha",
    "presenter notes load for the current slide");
  check(notesNode && notesNode.getAttribute("data-slide-key") === "s1",
    "presenter notes are keyed to the stable current slide");

  const root = env.doc.getElementById("sd-presenter-mode");
  check(root && root.getAttribute("data-audience-mode") === "window",
    "presenter root reports the multi-window audience mode");
  const status = env.doc.getElementById("sd-presenter-audience-status");
  check(status && /Audience window open/.test(status.textContent),
    "presenter dock reports the audience window state");

  const next = findByText(root, "Next");
  next.click();
  await delay(5);
  check(D.presenter.current() && D.presenter.current().index === 1,
    "presenter advances to slide 2");
  check(notesNode && notesNode.textContent === "Notes beta",
    "presenter notes advance with the current slide");
  check(notesNode && notesNode.getAttribute("data-slide-key") === "s2",
    "presenter notes key advances to slide 2");
  check(popupRoot && popupRoot.textContent === "SCENE s2",
    "audience window advances with the presenter");
  check(popupRoot && popupRoot.getAttribute("data-slide-key") === "s2",
    "audience window uses the stable slide key");
  const mainAudience = env.doc.getElementById("sd-presenter-audience");
  check(mainAudience && mainAudience.textContent === "SCENE s2",
    "single-screen audience surface stays in sync");

  env.popup.closed = true;
  D.presenter.sync();
  check(D.presenter.audienceMode() === "single-screen",
    "closing the audience window falls back to single-screen mode");
  check(root && root.getAttribute("data-audience-mode") === "single-screen",
    "presenter root updates its audience mode attribute");
  check(status && /Single-screen fallback/.test(status.textContent),
    "presenter dock reports the single-screen fallback");
  check(mainAudience && mainAudience.textContent === "SCENE s2",
    "fallback audience surface still shows the current slide");

  env.dispatchKey("Escape");
  check(!D.presenter.isActive(), "Escape exits presenter mode");
  check(env.popup.closed === true, "exiting presenter mode closes the audience window");
}

async function blockedPopupFallback() {
  const env = makeSandbox({ allowPopup: false });
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = { id: "deck-4202", slides: [{ id: "s1", elements: [] }] };
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;

  D.presenter.start({ from: "current", presenter: true });
  await delay(5);
  check(D.presenter.audienceMode() === "single-screen",
    "blocked popup gracefully uses single-screen fallback");
  const root = env.doc.getElementById("sd-presenter-mode");
  check(root && root.getAttribute("data-audience-window") === "false",
    "fallback root marks there is no external audience window");
  const audience = env.doc.getElementById("sd-presenter-audience");
  check(audience && audience.textContent === "SCENE s1", "fallback audience renders the slide");
  check(audience && !audience.textContent.includes("Notes"), "fallback audience excludes notes");
  const summary = env.doc.getElementById("sd-presenter-summary");
  check(summary && summary.textContent === "Ready to present",
    "clean deck keeps the ready summary");
  D.presenter.exit();
}

async function staleNotesAndBackendContract() {
  const env = makeSandbox({ delaySlide: 0, notes: { 0: "Notes alpha", 1: "Notes beta" } });
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = { id: "deck-4202", slides: [{ id: "s1", elements: [] }, { id: "s2", elements: [] }] };
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;
  D.presenter.start({ from: "current", presenter: true });
  // Advance before the delayed slide 1 notes response resolves.
  D.presenter.advance(1);
  await delay(25);
  const notesNode = env.doc.getElementById("sd-presenter-notes");
  check(notesNode && notesNode.textContent === "Notes beta",
    "stale notes response cannot overwrite the current slide notes");
  check(notesNode && notesNode.getAttribute("data-slide-key") === "s2",
    "stale notes response keeps the current slide key");
  D.presenter.exit();

  const summarySource = fs.readFileSync(path.join(BACKEND, "handlers", "presenter_summary.rs"), "utf8");
  check(summarySource.indexOf("load_pptx_preserving") >= 0 &&
    summarySource.indexOf("<a:videoFile") >= 0,
  "backend presenter summary scans preserved package timing and media");
  const routesSource = fs.readFileSync(path.join(BACKEND, "routes.rs"), "utf8");
  check(routesSource.indexOf('"/api/slides/presenter/summary"') >= 0,
    "backend registers the presenter summary endpoint");
  const summaryModule = fs.readFileSync(path.join(MODULES, "56_delivery_rehearsal.js"), "utf8");
  check(summaryModule.indexOf("/api/slides/presenter/summary") >= 0,
    "presenter view refreshes the pre-show summary from the server");
}

async function mediaSummaryCountsEachElementOnce() {
  const env = makeSandbox({
    summaryMedia: [
      { slide: 0, type: "video", element: "pptx-picture-3", reasons: ["static-fallback"], preserved: true },
      { slide: 0, type: "video", reasons: ["preserved"], preserved: true },
      { slide: 0, type: "media", reasons: ["preserved"], preserved: true }
    ]
  });
  const D = env.D;
  env.window.__SLIDES_CURRENT_DECK__ = {
    id: "deck-4186",
    slides: [{
      id: "s1",
      elements: [{
        id: "pptx-picture-3",
        element_type: "media",
        content: { shape_type: "video", alt: "media1.mp4", text: "Video (preserved, read-only)" }
      }]
    }]
  };
  env.window.__SLIDES_PRESENTATION__ = env.window.__SLIDES_CURRENT_DECK__;
  D.presenter.start({ from: "current", presenter: true });
  await delay(10);
  const summary = env.doc.getElementById("sd-presenter-summary");
  const counts = summary && JSON.parse(summary.getAttribute("data-unsupported-counts"));
  check(counts && counts.media === 1,
    "one preserved video element is counted once after server summary merge: " +
    JSON.stringify(counts));
  check(summary && summary.textContent.indexOf("Unsupported media: 1") >= 0 &&
    summary.textContent.indexOf("slide 1: video") >= 0,
    "merged media disclosure names the video once: " +
    (summary && summary.textContent));
  check(summary && summary.textContent.indexOf("slide 1: preserved") < 0 &&
    summary.textContent.indexOf("slide 1: media") < 0,
    "package/media markers do not replace the video kind or add duplicate slides");
  D.presenter.exit();

  const many = makeSandbox({
    summaryMedia: [
      { slide: 0, type: "video", element: "vid", reasons: ["static-fallback"], preserved: true },
      { slide: 0, type: "video", reasons: ["preserved"], preserved: true },
      { slide: 1, type: "audio", element: "aud", reasons: ["static-fallback"], preserved: true },
      { slide: 1, type: "audio", reasons: ["preserved"], preserved: true },
      { slide: 2, type: "iframe", element: "frame", reasons: ["static-fallback"], preserved: true },
      { slide: 2, type: "media", reasons: ["preserved"], preserved: true },
      { slide: 3, type: "embedded_object", element: "ole", reasons: ["static-fallback"], preserved: true },
      { slide: 3, type: "media", reasons: ["preserved"], preserved: true }
    ]
  });
  many.window.__SLIDES_CURRENT_DECK__ = {
    id: "deck-4186",
    slides: [
      { id: "s1", elements: [{ id: "vid", element_type: "video", content: { src: "v.mp4" } }] },
      { id: "s2", elements: [{ id: "aud", element_type: "audio", content: { src: "a.mp3" } }] },
      { id: "s3", elements: [{ id: "frame", element_type: "iframe", content: { src: "https://example.test" } }] },
      { id: "s4", elements: [{ id: "ole", element_type: "unsupported", content: { shape_type: "embedded_object", text: "Embedded object (preserved)" } }] }
    ]
  };
  many.window.__SLIDES_PRESENTATION__ = many.window.__SLIDES_CURRENT_DECK__;
  many.D.presenter.start({ from: "current", presenter: true });
  await delay(10);
  const manySummary = many.doc.getElementById("sd-presenter-summary");
  const manyCounts = manySummary && JSON.parse(manySummary.getAttribute("data-unsupported-counts"));
  check(manyCounts && manyCounts.media === 4,
    "video/audio/iframe/embedded_object each count once per element: " +
    JSON.stringify(manyCounts));
  many.D.presenter.exit();
}

async function main() {
  await multiWindowAndNotes();
  await blockedPopupFallback();
  await staleNotesAndBackendContract();
  await mediaSummaryCountsEachElementOnce();
  if (failures.length) {
    console.error("#4202 presenter audience/summary checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4202 presenter audience/summary checks passed: " + passed);
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
