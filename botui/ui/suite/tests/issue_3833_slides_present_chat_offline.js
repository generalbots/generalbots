#!/usr/bin/env node
"use strict";

/*
 * #3833 — offline regression for "Help present this slide".
 *
 * Reproduction from the issue: synthetic data, real client modules, no server
 * write. The handoff must:
 *   1. resolve the active slide id, title and body at click time,
 *   2. stage a scoped instruction in Chat and never send it,
 *   3. keep the presenter's existing draft,
 *   4. report an error when no slide is active (and when Chat is absent),
 *   5. re-check the slide after the asynchronous notes request.
 *
 * Run: node botui/ui/suite/tests/issue_3833_slides_present_chat_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const entityChat = read("botui/ui/suite/js/entity-chat.js");
const presentChat = read("botui/ui/suite/slides/modules/91b_present_chat.js");
const presentNotes = read("botui/ui/suite/slides/modules/91c_present_notes_review.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

// ---- static guards --------------------------------------------------------

assert(presentChat.includes("helper.handoff("),
  "the presenter hands the slide context to the shared handoff");
assert(!/GBEntityChat\.open\s*\(/.test(presentChat),
  "the old open() path without a record identity is gone");
assert(!/sendMessage\s*\(/.test(presentChat), "the handoff never sends a message");
assert(!/requestSubmit\s*\(/.test(presentChat), "the handoff never submits the composer");
assert(!/localStorage|sessionStorage/.test(presentChat), "the handoff stores no draft or id");
assert(presentChat.includes("checkAccess"),
  "the handoff re-checks the active slide before delivering");

for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/slides-outline.ftl");
  for (const key of ["slides-present-question", "slides-present-slide-label",
    "slides-present-content", "slides-present-no-slide", "slides-present-unavailable",
    "slides-present-staged"]) {
    assert(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

// ---- minimal DOM ----------------------------------------------------------

function parseCompound(part) {
  const out = { tag: "", id: "", classes: [] };
  part = part.replace(/\.[\w-]+/g, (token) => { out.classes.push(token.slice(1)); return ""; });
  part = part.replace(/#[\w-]+/g, (token) => { out.id = token.slice(1); return ""; });
  out.tag = (part.match(/^[\w-]+/) || [""])[0].toLowerCase();
  return out;
}

function matches(node, compound) {
  if (!node || typeof node.tagName !== "string") return false;
  if (compound.tag && node.tagName.toLowerCase() !== compound.tag) return false;
  if (compound.id && node.id !== compound.id) return false;
  const classes = String(node.className || "").split(/\s+/).filter(Boolean);
  return compound.classes.every((name) => classes.indexOf(name) !== -1);
}

function descendants(root) {
  const out = [];
  const walk = (node) => {
    for (const child of node.children || []) {
      out.push(child);
      walk(child);
    }
  };
  walk(root);
  return out;
}

function findAll(root, selector) {
  const parts = String(selector || "").trim().split(/\s+/).map(parseCompound);
  if (!parts.length) return [];
  return descendants(root).filter((node) => {
    if (!matches(node, parts[parts.length - 1])) return false;
    let index = parts.length - 2;
    let parent = node.parentNode;
    while (index >= 0 && parent) {
      if (matches(parent, parts[index])) index -= 1;
      parent = parent.parentNode;
    }
    return index < 0;
  });
}

function makeElement(tag) {
  const node = {
    tagName: String(tag || "div").toUpperCase(),
    id: "",
    className: "",
    type: "",
    value: "",
    title: "",
    textContent: "",
    innerHTML: "",
    hidden: false,
    isConnected: true,
    style: {},
    dataset: {},
    attrs: {},
    children: [],
    listeners: {},
    parentNode: null,
    scrollTop: 0,
    scrollHeight: 0,
    appendChild(child) {
      child.parentNode = node;
      node.children.push(child);
      return child;
    },
    removeChild(child) {
      const at = node.children.indexOf(child);
      if (at !== -1) node.children.splice(at, 1);
      child.parentNode = null;
      return child;
    },
    setAttribute(name, value) {
      node.attrs[name] = String(value);
      if (name === "id") node.id = String(value);
      if (name === "class") node.className = String(value);
    },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
    },
    removeAttribute(name) { delete node.attrs[name]; },
    addEventListener(type, handler) {
      (node.listeners[type] = node.listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (node.listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
    focus() { node.focused = true; },
    setSelectionRange() {},
    querySelector(selector) { return findAll(node, selector)[0] || null; },
    querySelectorAll(selector) { return findAll(node, selector); },
    closest() { return null; },
    getBoundingClientRect() { return { left: 0, top: 0, bottom: 0, right: 0, width: 0, height: 0 }; },
  };
  return node;
}

function makeDocument() {
  const doc = {
    readyState: "complete",
    body: makeElement("body"),
    documentElement: makeElement("html"),
    listeners: {},
    createElement(tag) { return makeElement(tag); },
    getElementById(id) {
      const walk = (node) => {
        if (node.id === id) return node;
        for (const child of node.children) {
          const found = walk(child);
          if (found) return found;
        }
        return null;
      };
      return walk(doc.body);
    },
    querySelector(selector) { return findAll(doc.body, selector)[0] || null; },
    querySelectorAll(selector) { return findAll(doc.body, selector); },
    addEventListener(type, handler) {
      (doc.listeners[type] = doc.listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (doc.listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
  };
  return doc;
}

function translate(fallback, params) {
  return String(fallback == null ? "" : fallback).replace(/\{([^}]+)\}/g, (token, name) => (
    params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token
  ));
}

// ---- sandbox --------------------------------------------------------------

function build(options) {
  const config = options || {};
  const doc = makeDocument();
  const focusCalls = [];
  const sent = [];
  const fetchCalls = [];
  const win = {
    gbT: (key, fallback, params) => translate(fallback || key, params),
    Event: function Event(type) { this.type = type; },
    CustomEvent: function CustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    listeners: {},
    addEventListener(type, handler) {
      (win.listeners[type] = win.listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (win.listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
    setTimeout: () => 0,
    clearTimeout: () => {},
    MutationObserver: null,
    WindowManager: {
      openWindows: [{ id: "chat" }],
      focus(id) { focusCalls.push(id); },
      openDeepLink(id) { focusCalls.push(id); },
      toggleMinimize(id) { focusCalls.push(id); },
    },
    sendMessage(message) { sent.push(message); },
    gbLogError() {},
    __SLIDES_PRESENTATION_ID: "deck-3833",
    __SLIDES_REVISION__: "rev-7",
  };

  const slidesApp = makeElement("div");
  slidesApp.id = "slides-app";
  const toolbar = makeElement("div");
  toolbar.className = "slides-toolbar-row-main";
  slidesApp.appendChild(toolbar);
  const sharedStatus = makeElement("div");
  sharedStatus.id = "slides-tools-status";
  sharedStatus.className = "slides-tools-status";
  sharedStatus.setAttribute("role", "status");
  sharedStatus.setAttribute("aria-live", "polite");
  slidesApp.appendChild(sharedStatus);
  doc.body.appendChild(slidesApp);

  const chatBody = makeElement("div");
  chatBody.id = "window-body-chat";
  const input = makeElement("textarea");
  input.id = "messageInput";
  input.value = config.draft || "";
  chatBody.appendChild(input);
  doc.body.appendChild(chatBody);

  let canvas = null;
  let canvasBody = null;
  let thumbsHost = null;
  let thumb = null;
  if (config.hasSlide !== false) {
    thumbsHost = makeElement("div");
    thumbsHost.id = "sidebar-thumbs";
    thumb = makeElement("div");
    thumb.className = "sl-thumb";
    thumb.setAttribute("data-slide", "2");
    thumb.setAttribute("data-index", "2");
    const thumbTitle = makeElement("div");
    thumbTitle.className = "sl-element";
    thumbTitle.setAttribute("data-type", "title");
    thumbTitle.textContent = "Quarterly results";
    thumb.appendChild(thumbTitle);
    thumbsHost.appendChild(thumb);
    doc.body.appendChild(thumbsHost);

    canvas = makeElement("div");
    canvas.id = "slide-canvas";
    canvas.setAttribute("data-slide-id", "2");
    const canvasTitle = makeElement("div");
    canvasTitle.className = "sl-element";
    canvasTitle.setAttribute("data-type", "title");
    canvasTitle.textContent = "Quarterly results";
    canvas.appendChild(canvasTitle);
    const canvasBodyNode = makeElement("div");
    canvasBodyNode.className = "sl-element";
    canvasBodyNode.setAttribute("data-type", "text");
    canvasBodyNode.textContent = "Revenue grew 12%";
    canvas.appendChild(canvasBodyNode);
    canvasBody = canvasBodyNode;
    doc.body.appendChild(canvas);
  }

  win.document = doc;
  win.window = win;
  const sandbox = {
    window: win,
    document: doc,
    Event: win.Event,
    CustomEvent: win.CustomEvent,
    console,
    fetch(url) {
      fetchCalls.push(String(url));
      return config.fetch
        ? config.fetch(String(url))
        : Promise.resolve({ ok: false, json: () => Promise.resolve(null) });
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(entityChat, sandbox, { filename: "entity-chat.js" });
  vm.runInContext(presentChat, sandbox, { filename: "91b_present_chat.js" });
  vm.runInContext(presentNotes, sandbox, { filename: "91c_present_notes_review.js" });
  if (config.loadEntityChat === false) delete win.GBEntityChat;

  return {
    win, doc, input, canvas, thumb, thumbsHost, toolbar, canvasBody,
    focusCalls, sent, fetchCalls,
    app: win.GBSlidesPresentChat,
    status() {
      const node = doc.getElementById("slides-tools-status") ||
        doc.getElementById("slPresentChatStatus");
      return node ? node.textContent : "";
    },
    setSlide(id, title) {
      if (!canvas) return;
      canvas.setAttribute("data-slide-id", String(id));
      const titleNode = canvas.querySelectorAll(".sl-element")[0];
      if (titleNode && title) titleNode.textContent = title;
    },
  };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 10));

(async () => {
  // 1. The active slide is resolved at click time and staged as a draft.
  let fixture = build({ draft: "my draft" });
  assert.strictEqual(fixture.app.open(false), true, "the handoff accepts the active slide");
  assert.strictEqual(fixture.fetchCalls.length, 0, "the no-notes path requests no notes");
  assert(fixture.input.value.indexOf("Quarterly results") !== -1,
    "the staged instruction carries the slide title");
  assert(fixture.input.value.indexOf("Slide 3") !== -1, "the staged instruction names the slide");
  assert(fixture.input.value.indexOf("my draft") !== -1, "the existing draft is kept");
  assert(fixture.input.value.trim().endsWith("my draft"), "the instruction is prepended");
  assert(fixture.focusCalls.indexOf("chat") !== -1, "Chat is opened/focused");
  assert.strictEqual(fixture.sent.length, 0, "nothing is sent automatically");
  assert(fixture.status().indexOf("ready to discuss") !== -1, "progress is announced");

  // 2. Without an active thumbnail the canvas still supplies identity + title.
  fixture.thumbsHost.removeChild(fixture.thumb);
  fixture.input.value = "draft two";
  assert.strictEqual(fixture.app.open(false), true, "a missing active thumbnail is not fatal");
  assert(fixture.input.value.indexOf("Quarterly results") !== -1,
    "the canvas title is the fallback source");
  assert(fixture.input.value.indexOf("draft two") !== -1, "the second draft is kept");

  // 3. After a reorder the source title follows the active canvas identity.
  fixture.setSlide(0, "Opening");
  fixture.input.value = "";
  assert.strictEqual(fixture.app.open(false), true, "the reordered slide still resolves");
  assert(fixture.input.value.indexOf("Slide 1") !== -1, "the new position is used");
  assert(fixture.input.value.indexOf("Opening") !== -1, "the title follows the new slide");

  // 4. When Chat has its own chip module the payload arrives as a draft event.
  fixture.win.GBChatAskAbout = {};
  const delivered = [];
  fixture.win.addEventListener("gb:entity-chat-handoff", (event) => delivered.push(event.detail));
  fixture.input.value = "untouched";
  assert.strictEqual(fixture.app.open(false), true, "the event path reports success");
  assert.strictEqual(delivered.length, 1, "Chat receives exactly one handoff");
  assert(delivered[0].context.indexOf("Opening") !== -1, "the payload carries the slide context");
  assert(delivered[0].question.indexOf("Opening") !== -1, "the payload asks about the slide");
  const payload = delivered[0];
  assert.strictEqual(payload.source, "slides:deck-3833:slide:0",
    "the payload is bound to the current deck and slide");
  assert(payload.context.indexOf("rev-7") !== -1, "the payload carries the deck revision");
  assert(payload.context.indexOf("Revenue grew 12%") !== -1,
    "the payload carries the active slide's own text");
  assert(payload.context.length <= 240, "the snapshot fits Chat's context line");
  assert(payload.question.indexOf("Help me present slide 1") === 0,
    "the payload is a presentation-help prompt for that slide");
  assert.strictEqual(fixture.input.value, "untouched", "the chip owns the draft on the event path");
  assert.strictEqual(fixture.sent.length, 0, "the event path never sends");

  // 4b. A body longer than the context line is clipped explicitly, not silently.
  fixture.canvasBody.textContent = "x".repeat(400);
  assert.strictEqual(fixture.app.open(false), true, "a long slide body still hands off");
  const clipped = delivered[delivered.length - 1];
  assert(clipped.context.length <= 240, "a long slide body stays inside Chat's limit");
  assert(/\u2026$/.test(clipped.context), "the clipped body is marked with an ellipsis");

  // 5. No active slide is an error, not a Chat window with slide 0.
  fixture = build({ hasSlide: false });
  const rejected = [];
  fixture.win.addEventListener("gb:entity-chat-handoff", (event) => rejected.push(event.detail));
  assert.strictEqual(fixture.app.open(false), false, "the click fails without an active slide");
  assert.strictEqual(fixture.status(), "Select a slide, then try again.",
    "the failure is visible and specific");
  assert.strictEqual(rejected.length, 0, "no Chat handoff is dispatched without a slide");
  assert.strictEqual(fixture.focusCalls.length, 0, "Chat is never activated");
  assert.strictEqual(fixture.input.value, "", "the composer is untouched");

  // 6. A missing Chat helper reports an error instead of throwing.
  fixture = build({ loadEntityChat: false });
  assert.strictEqual(fixture.app.open(false), false, "a missing helper returns false");
  assert.strictEqual(fixture.status(), "Could not open the chat.",
    "the inaccessible Chat is announced");

  // 7. Notes are requested for the resolved slide and staged after re-validation.
  fixture = build({
    draft: "keep",
    fetch: () => Promise.resolve({
      ok: true,
      json: () => Promise.resolve({ notes: "Pause before the chart." }),
    }),
  });
  assert.strictEqual(fixture.app.open(true), true, "the notes path starts");
  assert.strictEqual(fixture.fetchCalls.length, 1, "exactly one notes request");
  assert(fixture.fetchCalls[0].indexOf("slide_index=2") !== -1,
    "the request targets the active slide index");
  assert(fixture.fetchCalls[0].indexOf("slide_id=2") !== -1,
    "the request also carries the active slide identity");
  assert(fixture.fetchCalls[0].indexOf("revision=rev-7") !== -1,
    "the request carries the deck revision");
  await flush();
  var notesPanel = fixture.doc.getElementById("slPresentNotesPanel");
  assert(notesPanel, "the fetched notes open a review panel");
  assert(notesPanel.querySelector(".sl-present-notes-body").textContent.indexOf("Pause before the chart.") !== -1,
    "the notes are rendered in the review panel");
  assert.strictEqual(fixture.app.addNotes(), true, "the presenter can add the reviewed notes");
  assert(fixture.input.value.indexOf("Pause before the chart.") !== -1,
    "the notes reach the reviewed draft");
  assert(fixture.input.value.indexOf("Revenue grew 12%") !== -1,
    "the notes path still carries the active slide's text");
  assert(fixture.input.value.indexOf("keep") !== -1, "the draft survives the notes path");
  assert.strictEqual(fixture.sent.length, 0, "notes are never sent");

  // 8. If the deck moves while the notes request is pending, the result is stale.
  fixture = build({
    draft: "keep",
    fetch: () => Promise.resolve({
      ok: true,
      json: () => Promise.resolve({ notes: "Old slide notes." }),
    }),
  });
  assert.strictEqual(fixture.app.open(true), true, "the notes path starts");
  fixture.setSlide(5, "Another slide");
  await flush();
  assert.strictEqual(fixture.input.value, "keep", "stale notes are discarded");
  assert.strictEqual(fixture.status(), "The deck changed, so the draft was not created.",
    "the stale result is reported");
  assert.strictEqual(fixture.sent.length, 0, "stale notes are never sent");

  console.log("PASS slides-present-chat (#3833): active slide resolved, scoped draft staged, errors reported");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
