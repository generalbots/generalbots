#!/usr/bin/env node
"use strict";
/*
 * #3834 — explicit speaker notes must reach a reviewable Chat draft.
 *
 * Real client modules in a VM, synthetic data, no server write. The notes
 * request is asynchronous, so the regression covers:
 *   1. a loading state and duplicate-click suppression,
 *   2. notes rendered in a review panel keyed to the active slide,
 *   3. explicit removal before the draft is created,
 *   4. empty and failed retrieval kept distinct,
 *   5. stale responses discarded after a slide change,
 *   6. long notes preserved and handed over outside the short question.
 *
 * Run: node botui/ui/suite/tests/issue_3834_slides_present_notes_offline.js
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
const chatAskAbout = read("botui/ui/suite/chat/chat-ask-about.js");
const chatAskNotes = read("botui/ui/suite/chat/chat-ask-notes.js");
// The Chat review chip renders notes as a removable block and seeds the real
// composer text, so Send carries them without folding them into the question.
assert(chatAskNotes.includes("gb-chat-ask-notes"), "Chat renders a speaker-notes row");
assert(chatAskNotes.includes("function remove"), "removing notes clears the composer block");
assert(chatAskNotes.includes("function seed"), "the notes reach the composer draft");
assert(chatAskAbout.includes("GBChatAskNotes"), "the review panel uses the notes module");
assert(!/sendMessage\s*\(/.test(chatAskAbout), "notes are never sent automatically");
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
function build(options) {
  const config = options || {};
  const doc = makeDocument();
  const focusCalls = [];
  const sent = [];
  const fetchCalls = [];
  const delivered = [];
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
    __SLIDES_PRESENTATION_ID: "deck-3834",
    __SLIDES_REVISION__: "rev-8",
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
  const canvas = makeElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "2");
  const canvasTitle = makeElement("div");
  canvasTitle.className = "sl-element";
  canvasTitle.setAttribute("data-type", "title");
  canvasTitle.textContent = "Quarterly results";
  canvas.appendChild(canvasTitle);
  doc.body.appendChild(canvas);
  win.document = doc;
  win.window = win;
  win.GBChatAskAbout = {};
  win.addEventListener("gb:entity-chat-handoff", (event) => delivered.push(event.detail));
  const sandbox = {
    window: win,
    document: doc,
    Event: win.Event,
    CustomEvent: win.CustomEvent,
    console,
    fetch(url) {
      fetchCalls.push(String(url));
      return config.fetch
        ? config.fetch(String(url), fetchCalls.length)
        : Promise.resolve({ ok: false, json: () => Promise.resolve(null) });
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(entityChat, sandbox, { filename: "entity-chat.js" });
  vm.runInContext(presentChat, sandbox, { filename: "91b_present_chat.js" });
  vm.runInContext(presentNotes, sandbox, { filename: "91c_present_notes_review.js" });
  return {
    win, doc, input, canvas, delivered, sent, fetchCalls, focusCalls,
    app: win.GBSlidesPresentChat,
    notes: win.GBSlidesPresentNotes,
    panel() { return doc.getElementById("slPresentNotesPanel"); },
    status() {
      const node = doc.getElementById("slides-tools-status") ||
        doc.getElementById("slPresentChatStatus");
      return node ? node.textContent : "";
    },
    setSlide(id, title) {
      canvas.setAttribute("data-slide-id", String(id));
      const titleNode = canvas.querySelectorAll(".sl-element")[0];
      if (titleNode && title) titleNode.textContent = title;
    },
  };
}
const flush = () => new Promise((resolve) => setTimeout(resolve, 10));
const panelText = (fixture, selector) => {
  const panel = fixture.panel();
  const node = panel && panel.querySelector(selector);
  return node ? node.textContent : "";
};
(async () => {
  // 1. Loading state; a second click cannot start a second request.
  let release = null;
  let fixture = build({
    fetch: () => new Promise((resolve) => { release = resolve; }),
  });
  assert.strictEqual(fixture.app.open(true), true, "the notes review starts");
  assert.strictEqual(fixture.fetchCalls.length, 1, "one request starts");
  assert.strictEqual(fixture.status(), "Loading speaker notes…", "loading is announced");
  assert.strictEqual(fixture.panel().querySelector(".sl-present-notes-status").textContent,
    "Loading speaker notes…", "the panel shows the loading state");
  assert.strictEqual(fixture.app.open(true), false, "a duplicate click is suppressed");
  assert.strictEqual(fixture.fetchCalls.length, 1, "no duplicate request");
  release({ ok: true, json: () => Promise.resolve({ notes: "QA-42" }) });
  await flush();
  assert.strictEqual(panelText(fixture, ".sl-present-notes-body"), "QA-42",
    "the fetched notes are rendered in the review panel");
  assert.strictEqual(panelText(fixture, ".sl-present-notes-status"),
    "Review the speaker notes before adding them to Chat.", "the review state is visible");
  // 2. Adding the reviewed notes keeps them outside the short question.
  assert.strictEqual(fixture.app.addNotes(), true, "the reviewed notes are added");
  assert.strictEqual(fixture.delivered.length, 1, "one draft is handed to Chat");
  assert.strictEqual(fixture.delivered[0].notes, "QA-42", "Chat receives the notes separately");
  assert(fixture.delivered[0].question.indexOf("QA-42") === -1,
    "the notes are not folded into the question");
  assert(fixture.delivered[0].question.length <= 240, "the question keeps its short limit");
  assert(fixture.delivered[0].notesKey.indexOf("slide:2") !== -1,
    "the notes are keyed to the active slide");
  assert.strictEqual(fixture.panel(), null, "the panel closes after the handoff");
  assert.strictEqual(fixture.sent.length, 0, "nothing is sent automatically");
  // 3. Explicit removal before the handoff.
  fixture = build({
    fetch: () => Promise.resolve({ ok: true, json: () => Promise.resolve({ notes: "Remove me" }) }),
  });
  fixture.app.open(true);
  await flush();
  assert.strictEqual(fixture.app.removeNotes(), true, "the notes can be removed");
  assert.strictEqual(panelText(fixture, ".sl-present-notes-status"),
    "Speaker notes removed. The draft will open without them.", "removal is announced");
  assert.strictEqual(fixture.panel().querySelector(".sl-present-notes-body").hidden, true,
    "removed notes are no longer rendered");
  assert.strictEqual(fixture.app.addNotes(), true, "the draft can continue without the notes");
  assert.strictEqual(fixture.delivered[0].notes, undefined, "removed notes do not reach Chat");
  // 4. A genuinely empty response is distinct from a failed request.
  fixture = build({
    fetch: () => Promise.resolve({ ok: true, json: () => Promise.resolve({ notes: "" }) }),
  });
  fixture.app.open(true);
  await flush();
  assert.strictEqual(panelText(fixture, ".sl-present-notes-status"),
    "No speaker notes for this slide. Continue without them.", "empty notes are explicit");
  assert.strictEqual(fixture.status(), "No speaker notes for this slide.", "empty is announced");
  assert.strictEqual(fixture.app.continueWithoutNotes(), true, "continue without notes is offered");
  assert.strictEqual(fixture.delivered[0].notes, undefined, "empty notes stay empty");
  // 5. A failed request offers retry and continue; retry re-reads the slide.
  let attempts = 0;
  fixture = build({
    fetch: () => {
      attempts += 1;
      if (attempts === 1) return Promise.reject(new Error("offline"));
      return Promise.resolve({ ok: true, json: () => Promise.resolve({ notes: "Recovered" }) });
    },
  });
  fixture.app.open(true);
  await flush();
  assert.strictEqual(panelText(fixture, ".sl-present-notes-status"),
    "Could not load the speaker notes.", "a failed retrieval is not reported as empty");
  assert.strictEqual(fixture.delivered.length, 0, "nothing is handed over on failure");
  assert.strictEqual(fixture.app.retry(), true, "retry is available");
  await flush();
  assert.strictEqual(panelText(fixture, ".sl-present-notes-body"), "Recovered",
    "retry renders the current slide's notes");
  assert.strictEqual(fixture.app.continueWithoutNotes(), true, "continue without notes is available");
  assert.strictEqual(fixture.delivered[0].notes, undefined, "continue hands over without notes");
  // 6. A response that arrives after a slide change is discarded.
  release = null;
  fixture = build({
    fetch: () => new Promise((resolve) => { release = resolve; }),
  });
  fixture.app.open(true);
  fixture.setSlide(5, "Another slide");
  release({ ok: true, json: () => Promise.resolve({ notes: "Old slide notes" }) });
  await flush();
  assert.strictEqual(fixture.delivered.length, 0, "stale notes never reach Chat");
  assert.strictEqual(fixture.panel(), null, "the stale review panel is dismissed");
  assert.strictEqual(fixture.status(), "The deck changed, so the draft was not created.",
    "the stale result is reported");
  // 7. 500 characters and a unique suffix survive review without silent cuts.
  const longNotes = "n".repeat(500) + "-END-3834";
  fixture = build({
    fetch: () => Promise.resolve({ ok: true, json: () => Promise.resolve({ notes: longNotes }) }),
  });
  fixture.app.open(true);
  await flush();
  assert(panelText(fixture, ".sl-present-notes-body").indexOf("-END-3834") !== -1,
    "the review panel keeps the full note");
  assert.strictEqual(fixture.app.addNotes(), true, "long notes can be added");
  assert.strictEqual(fixture.delivered[0].notes, longNotes, "no silent truncation in the draft");
  // 8. Cancelling while pending discards the late response and restores focus.
  release = null;
  fixture = build({
    fetch: () => new Promise((resolve) => { release = resolve; }),
  });
  fixture.app.open(true);
  assert.strictEqual(fixture.app.cancel(), true, "the review can be cancelled");
  release({ ok: true, json: () => Promise.resolve({ notes: "Too late" }) });
  await flush();
  assert.strictEqual(fixture.delivered.length, 0, "a cancelled request never reaches Chat");
  assert.strictEqual(fixture.panel(), null, "the cancelled panel is closed");
  assert.strictEqual(fixture.status(), "Speaker notes review closed.", "cancellation is announced");
  // 8b. #4202 notes are keyed by the stable slide id and request it explicitly.
  let stableUrl = null;
  fixture = build({
    fetch: (url) => {
      stableUrl = String(url);
      return Promise.resolve({ ok: true, json: () => Promise.resolve({ notes: "Stable note" }) });
    },
  });
  fixture.win.GBSlidesDelivery = {
    slideKey: () => "slide-stable-77",
    revision: () => "rev-8",
  };
  assert.strictEqual(fixture.app.open(true), true, "the stable-slide notes path starts");
  await flush();
  assert(stableUrl && stableUrl.indexOf("/api/slides/presenter/notes") !== -1,
    "notes review reads the presenter notes endpoint");
  assert(stableUrl.indexOf("slide_id=slide-stable-77") !== -1,
    "notes request uses the stable slide id");
  assert(stableUrl.indexOf("slide_index=2") !== -1, "notes request keeps the resolved index");
  assert(stableUrl.indexOf("revision=rev-8") !== -1, "notes request carries the deck revision");
  assert.strictEqual(panelText(fixture, ".sl-present-notes-body"), "Stable note",
    "the fetched notes render for the stable slide");
  assert.strictEqual(fixture.app.addNotes(), true, "stable-slide notes can be added");
  assert(fixture.delivered[0].notesKey.indexOf("slide:slide-stable-77") !== -1,
    "the Chat draft key stays bound to the stable slide id");
  assert.strictEqual(fixture.panel(), null, "the stable-slide panel closes after handoff");
  // 9. The Chat chip seeds a removable notes block and keeps the draft.
  const notesDoc = makeDocument();
  const notesInput = makeElement("input");
  notesInput.id = "messageInput";
  notesInput.value = "my draft";
  notesDoc.body.appendChild(notesInput);
  const notesWin = {
    gbT: (key, fallback, params) => translate(fallback || key, params),
    Event: function Event(type) { this.type = type; },
  };
  notesWin.window = notesWin;
  notesWin.document = notesDoc;
  const notesSandbox = {
    window: notesWin,
    document: notesDoc,
    Event: notesWin.Event,
    console,
  };
  vm.createContext(notesSandbox);
  vm.runInContext(chatAskNotes, notesSandbox, { filename: "chat-ask-notes.js" });
  const chipNotes = notesWin.GBChatAskNotes;
  chipNotes.seed("QA-42");
  assert(notesInput.value.indexOf("my draft") !== -1, "the existing Chat draft is kept");
  assert(notesInput.value.indexOf("Speaker notes (private draft):\nQA-42") !== -1,
    "the notes reach the composer as a separate block");
  chipNotes.remove("QA-42");
  assert.strictEqual(notesInput.value, "my draft", "removing the notes leaves the draft intact");
  console.log("PASS slides-present-notes (#3834): notes reviewed, removable, stale discarded, empty/error distinct");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
