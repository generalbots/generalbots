#!/usr/bin/env node
"use strict";

/*
 * #3834 — fetched speaker notes must seed a reviewable Chat draft bound to the
 * active deck/slide, and an empty note must never create that draft.
 *
 * Real client modules in a VM (slides panel -> entity-chat handoff -> Chat
 * review), synthetic data, no server write. Covers:
 *   1. notes present: composer keeps the short question, notes ride beside it,
 *   2. the review snapshot names the deck/slide the notes came from,
 *   3. removal leaves the draft without notes and the question untouched,
 *   4. an empty response creates no draft until the presenter asks to continue,
 *   5. a payload whose notes are not bound to its source drops the notes,
 *   6. nothing is ever sent automatically.
 *
 * Run: node botui/ui/suite/tests/issue_3834_chat_notes_draft_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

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
    for (const child of node.children || []) { out.push(child); walk(child); }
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
    tagName: String(tag || "div").toUpperCase(), id: "", className: "", type: "", value: "",
    title: "", textContent: "", innerHTML: "", hidden: false, isConnected: true, style: {},
    dataset: {}, attrs: {}, children: [], listeners: {}, parentNode: null,
    scrollTop: 0, scrollHeight: 0,
    appendChild(child) { child.parentNode = node; node.children.push(child); return child; },
    insertBefore(child, ref) {
      child.parentNode = node;
      const at = node.children.indexOf(ref);
      if (at === -1) node.children.push(child); else node.children.splice(at, 0, child);
      return child;
    },
    removeChild(child) {
      const at = node.children.indexOf(child);
      if (at !== -1) node.children.splice(at, 1);
      child.parentNode = null;
      return child;
    },
    remove() { if (node.parentNode) node.parentNode.removeChild(node); },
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
  node.classList = { add() {}, remove() {}, toggle() {}, contains() { return false; } };
  return node;
}

function makeDocument() {
  const doc = {
    readyState: "complete",
    body: makeElement("body"),
    documentElement: makeElement("html"),
    activeElement: null,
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

const translate = (fallback, params) => String(fallback == null ? "" : fallback)
  .replace(/\{([^}]+)\}/g, (token, name) => (
    params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token));

// ---- fixture ---------------------------------------------------------------

function build(notes) {
  const doc = makeDocument();
  const sent = [];
  const delivered = [];
  const stageCalls = [];

  const slidesApp = makeElement("div");
  slidesApp.id = "slides-app";
  const toolbar = makeElement("div");
  toolbar.className = "slides-toolbar-row-main";
  slidesApp.appendChild(toolbar);
  const status = makeElement("div");
  status.id = "slides-tools-status";
  slidesApp.appendChild(status);
  doc.body.appendChild(slidesApp);

  const canvas = makeElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "2");
  const title = makeElement("div");
  title.className = "sl-element";
  title.setAttribute("data-type", "title");
  title.textContent = "Quarterly results";
  canvas.appendChild(title);
  doc.body.appendChild(canvas);

  const chatApp = makeElement("div");
  chatApp.id = "chat-app";
  const footer = makeElement("footer");
  const form = makeElement("form");
  form.id = "chatForm";
  const input = makeElement("textarea");
  input.id = "messageInput";
  form.appendChild(input);
  footer.appendChild(form);
  chatApp.appendChild(footer);
  doc.body.appendChild(chatApp);

  // The real chip is built through innerHTML; this fixture pre-creates the
  // same child nodes so the review module can render into it.
  const chip = makeElement("div");
  chip.id = "gbChatAskAbout";
  chip.className = "gb-chat-ask";
  chip.hidden = true;
  for (const name of ["gb-chat-ask-mark", "gb-chat-ask-text", "gb-chat-ask-audience",
    "gb-chat-ask-jump", "gb-chat-ask-insert", "gb-chat-ask-remove", "gb-chat-ask-status"]) {
    const child = makeElement(name.indexOf("jump") !== -1 || name.indexOf("insert") !== -1 ||
      name.indexOf("remove") !== -1 ? "button" : "span");
    child.className = name;
    chip.appendChild(child);
  }
  footer.insertBefore(chip, form);

  const win = {
    gbT: (key, fallback, params) => translate(fallback || key, params),
    Event: function Event(type) { this.type = type; },
    CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
    listeners: {},
    addEventListener(type, handler) { (win.listeners[type] = win.listeners[type] || []).push(handler); },
    dispatchEvent(event) { (win.listeners[event.type] || []).forEach((handler) => handler(event)); return true; },
    setTimeout: (fn) => setTimeout(fn, 0),
    clearTimeout: () => {},
    setInterval: () => 0,
    clearInterval: () => {},
    MutationObserver: null,
    WindowManager: { openWindows: [{ id: "chat" }], focus() {}, openDeepLink() {}, toggleMinimize() {} },
    ChatState: { currentSessionId: "session-1", currentBotId: "default", selectedMentions: [] },
    sendMessage(message) { sent.push(message); },
    gbLogError() {},
    __SLIDES_PRESENTATION_ID: "deck-3834",
    __SLIDES_REVISION__: "rev-8",
  };
  win.window = win;
  win.document = doc;
  win.addEventListener("gb:entity-chat-handoff", (event) => delivered.push(event.detail));
  const sandbox = {
    window: win,
    document: doc,
    Event: win.Event,
    CustomEvent: win.CustomEvent,
    console,
    setTimeout: win.setTimeout,
    clearTimeout: win.clearTimeout,
    setInterval: win.setInterval,
    clearInterval: win.clearInterval,
    fetch: () => Promise.resolve({ ok: true, json: () => Promise.resolve({ notes }) }),
  };
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/js/entity-chat.js"), sandbox, { filename: "entity-chat.js" });
  vm.runInContext(read("botui/ui/suite/chat/chat-ask-notes.js"), sandbox, { filename: "chat-ask-notes.js" });
  vm.runInContext(read("botui/ui/suite/chat/chat-ask-about.js"), sandbox, { filename: "chat-ask-about.js" });
  vm.runInContext(read("botui/ui/suite/slides/modules/91b_present_chat.js"), sandbox, { filename: "91b_present_chat.js" });
  vm.runInContext(read("botui/ui/suite/slides/modules/91c_present_notes_review.js"), sandbox, { filename: "91c_present_notes_review.js" });
  const app = win.GBSlidesPresentChat;
  const stage = app.stage;
  app.stage = function (slide, notes) {
    stageCalls.push({ slide: slide.id, notes: notes });
    return stage.apply(app, arguments);
  };
  return {
    win, doc, input, chip, sent, delivered, stageCalls,
    app, notesPanel: win.GBSlidesPresentNotes, chat: win.GBChatAskAbout,
    panel() { return doc.getElementById("slPresentNotesPanel"); },
  };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 30));

(async () => {
  // 1. Notes present: a reviewable Chat draft bound to the active deck/slide.
  const fixture = build("QA-42");
  assert.strictEqual(fixture.app.open(true), true, "the explicit notes action starts");
  await flush();
  assert.strictEqual(fixture.app.addNotes(), true, "reviewed notes are added to the draft");
  await flush();

  assert.strictEqual(fixture.stageCalls.length, 1, "one draft is staged");
  assert.strictEqual(fixture.stageCalls[0].notes, "QA-42", "the panel hands the fetched notes over");
  assert.strictEqual(fixture.delivered.length, 1, "Chat receives one handoff payload");
  const payload = fixture.delivered[0];
  assert.strictEqual(payload.notes, "QA-42", "the payload carries the notes");
  assert.strictEqual(payload.notesKey, payload.source,
    "the notes are bound to the deck and slide in the payload");
  assert.strictEqual(payload.source, "slides:deck-3834:slide:2",
    "the payload names the deck and slide");
  assert(payload.question.indexOf("QA-42") === -1, "notes never fold into the question");
  assert(payload.question.length <= 240, "the question keeps Chat's short limit");

  const review = fixture.chat.review();
  assert(review, "Chat exposes the reviewable draft");
  assert.strictEqual(review.notes, "QA-42", "the review keeps the notes");
  assert.strictEqual(review.source, "slides:deck-3834:slide:2",
    "the review is bound to the active deck and slide");
  assert.strictEqual(review.notesKey, review.source, "the review keys the notes to that source");
  assert.strictEqual(review.question, payload.question, "the review keeps the short question");
  assert(fixture.input.value.indexOf("QA-42") !== -1, "the composer draft carries the notes");
  assert(fixture.input.value.indexOf("Speaker notes (private draft):\nQA-42") !== -1,
    "the notes are a separate composer block");
  assert.strictEqual(fixture.sent.length, 0, "nothing is sent automatically");

  // 2. Explicit removal keeps the question and drops only the notes.
  const question = fixture.input.value;
  fixture.chat.removeNotes();
  assert.strictEqual(fixture.chat.review().notes, undefined, "removed notes leave the review");
  assert.strictEqual(fixture.chat.review().source, "slides:deck-3834:slide:2",
    "removal keeps the deck/slide binding");
  assert(fixture.input.value.indexOf("QA-42") === -1, "removal clears the notes block");
  assert(fixture.input.value.indexOf("Help me present slide 3") !== -1,
    "removal keeps the short question");

  // 3. Empty notes: no draft at all until the presenter chooses to continue.
  const empty = build("");
  assert.strictEqual(empty.app.open(true), true, "the notes request starts");
  await flush();
  assert.strictEqual(empty.stageCalls.length, 0, "an empty response creates no draft");
  assert.strictEqual(empty.delivered.length, 0, "an empty response never reaches Chat");
  assert.strictEqual(empty.chat.review(), null, "Chat holds no reviewable draft");
  assert.strictEqual(empty.input.value, "", "the composer stays empty");
  assert.strictEqual(empty.notesPanel.isPending(), false, "the empty response settled");
  assert.strictEqual(empty.app.continueWithoutNotes(), true, "continue without notes is explicit");
  assert.strictEqual(empty.delivered.length, 1, "continuing hands over the slide context");
  assert.strictEqual(empty.delivered[0].notes, undefined, "the continued draft has no notes");

  // 4. Notes that do not belong to their source are dropped, not mislabelled.
  const bound = build("");
  bound.win.GBEntityChat.handoff("slides:deck-3834:slide:7", "slide 7 context", "question", {
    notes: "notes from slide 2",
    notesKey: "slides:deck-3834:slide:2",
  });
  await flush();
  assert.strictEqual(bound.chat.review().notes, undefined, "unbound notes are not offered");
  assert.strictEqual(bound.chat.review().source, "slides:deck-3834:slide:7",
    "the draft keeps its own slide binding");

  // 5. A matching source seeds the notes again (the retry/correct-slide path).
  bound.win.GBEntityChat.handoff("slides:deck-3834:slide:7", "slide 7 context", "question", {
    notes: "slide 7 notes",
    notesKey: "slides:deck-3834:slide:7",
  });
  await flush();
  assert.strictEqual(bound.chat.review().notes, "slide 7 notes", "bound notes reach the review");
  assert.strictEqual(bound.sent.length, 0, "no path sends the draft automatically");

  console.log("PASS slides-present-notes-draft (#3834): notes bound to the deck/slide, empty creates none");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
