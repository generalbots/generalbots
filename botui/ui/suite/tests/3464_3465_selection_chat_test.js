#!/usr/bin/env node
"use strict";

// #3464/#3465 — offline regression for the shared selection contract and the
// Chat handoff:
//   1. the contract is exactly { app, id, type, title }, normalized and capped,
//   2. the handoff opens Chat, never sends and never navigates,
//   3. Chat keeps the existing draft and only owns its own context line,
//   4. a second selection replaces the line instead of stacking contexts,
//   5. removing the chip leaves the draft intact.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const suiteDir = path.join(__dirname, "..");

function makeElement(tag) {
  const node = {
    tagName: String(tag || "div").toUpperCase(),
    id: "",
    className: "",
    type: "",
    value: "",
    hidden: false,
    textContent: "",
    style: {},
    parentNode: null,
    children: [],
    attrs: {},
    listeners: {},
    selectionStart: 0,
    selectionEnd: 0,
    appendChild(child) {
      child.parentNode = node;
      node.children.push(child);
      return child;
    },
    insertBefore(child, before) {
      child.parentNode = node;
      const at = before ? node.children.indexOf(before) : -1;
      if (at === -1) node.children.push(child);
      else node.children.splice(at, 0, child);
      return child;
    },
    removeChild(child) {
      const at = node.children.indexOf(child);
      if (at !== -1) node.children.splice(at, 1);
      child.parentNode = null;
    },
    remove() {
      if (node.parentNode) node.parentNode.removeChild(node);
    },
    setAttribute(name, value) {
      node.attrs[name] = String(value);
      if (name === "id") node.id = String(value);
      if (name === "class") node.className = String(value);
    },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
    },
    removeAttribute(name) {
      delete node.attrs[name];
    },
    addEventListener(type, handler) {
      (node.listeners[type] = node.listeners[type] || []).push(handler);
    },
    removeEventListener(type, handler) {
      node.listeners[type] = (node.listeners[type] || []).filter((fn) => fn !== handler);
    },
    dispatchEvent(event) {
      (node.listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
    focus() {},
    click() {},
    querySelector(selector) {
      if (selector === ".chat-selection-announce") {
        return node.children.find((child) => child.className === "chat-selection-announce") || null;
      }
      if (selector === ".gb-selection-pill-label") {
        return node.children.find((child) => child.className === "gb-selection-pill-label") || null;
      }
      if (selector === ".gb-selection-pill-ask") {
        return node.children.find((child) => child.className === "gb-selection-pill-ask") || null;
      }
      if (selector === ".gb-selection-pill-dismiss") {
        return node.children.find((child) => child.className === "gb-selection-pill-dismiss") || null;
      }
      return null;
    },
    querySelectorAll() { return []; },
    closest() { return null; },
    getBoundingClientRect() { return { left: 0, top: 0, bottom: 0, right: 0 }; },
  };
  return node;
}

function makeDocument(extraById) {
  const byId = Object.assign({}, extraById || {});
  const doc = {
    readyState: "complete",
    activeElement: null,
    body: makeElement("body"),
    documentElement: makeElement("html"),
    listeners: {},
    contains(node) { return !!node; },
    createElement(tag) { return makeElement(tag); },
    getElementById(id) {
      if (byId[id]) return byId[id];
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
    querySelector(selector) {
      if (selector === "#chat-app footer") return byId["chat-footer"] || null;
      if (selector === "#chat-app") return byId["chat-app"] || null;
      return null;
    },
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

function sandboxFor(doc, win) {
  const sandbox = {
    window: win,
    document: doc,
    console,
    JSON,
    Date,
    Math,
    String,
    Number,
    Object,
    Array,
    Promise,
    setTimeout: () => 0,
    clearTimeout: () => {},
    clearInterval: () => {},
    setInterval: () => 1,
  };
  sandbox.window.document = doc;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}

function fire(target, type, detail) {
  const event = { type, detail, key: "", bubbles: false };
  target.dispatchEvent(event);
  return event;
}

// ---- shell contract -------------------------------------------------------

const storage = {};
const shellDoc = makeDocument();
const shellWin = {
  sessionStorage: {
    getItem: (key) => (key in storage ? storage[key] : null),
    setItem: (key, value) => { storage[key] = value; },
    removeItem: (key) => { delete storage[key]; },
  },
  APPS_REGISTRY: [{ id: "calendar", title: "Calendar" }],
  gbAppTitle: (app) => app.title,
  CustomEvent: function CustomEvent(type, init) {
    this.type = type;
    this.detail = init && init.detail;
  },
  Event: function Event(type) { this.type = type; },
  gbT: (key, fallback, params) => {
    const values = params || {};
    return String(fallback).replace(/\{([^}]+)\}/g, (token, name) => (
      Object.prototype.hasOwnProperty.call(values, name) ? String(values[name]) : token
    ));
  },
  getSelection: () => ({ toString: () => "" }),
  openDeepLink: null,
  sendMessageCalls: 0,
  sendMessage: () => { shellWin.sendMessageCalls += 1; },
};
shellWin.window = shellWin;

const shellSandbox = sandboxFor(shellDoc, shellWin);
vm.runInContext(fs.readFileSync(path.join(suiteDir, "js", "selection-context.js"), "utf8"),
  shellSandbox, { filename: "selection-context.js" });

const GB = shellWin.GBSelection;
assert(GB, "the shell must expose GBSelection");

assert.strictEqual(
  JSON.stringify(GB.normalize({ app: " Calendar ", id: " 42 ", type: " event ", title: "  Week   planning " })),
  JSON.stringify({ app: "calendar", id: "42", type: "event", title: "Week planning" }),
  "normalize trims and joins whitespace"
);
assert.strictEqual(GB.normalize({ app: "calendar" }), null, "a selection needs an id or a title");
assert.strictEqual(
  GB.normalize({ app: "calendar", id: "1", type: "event", title: "x".repeat(500) }).title.length,
  200,
  "titles are capped at 200 characters"
);

const first = GB.set({ app: "calendar", id: "42", type: "event", title: "Week planning" });
assert.strictEqual(first.title, "Week planning");
assert.strictEqual(JSON.stringify(GB.snapshot()), JSON.stringify(first), "snapshot exposes the wire contract");
assert.strictEqual(GB.get().id, "42", "the active selection is readable by a Chat window in the same document");
assert.strictEqual(JSON.stringify(storage), "{}", "no name, id or title is written to storage");
assert(shellDoc.body.children.some((child) => child.id === "gb-selection-pill"), "the pill is the shell affordance");

let opened = 0;
shellWin.WindowManager = { openDeepLink: (appId) => { opened += 1; assert.strictEqual(appId, "chat"); } };
const handed = GB.handoff({ app: "billing", id: "inv-7", type: "invoice", title: "Invoice 7" });
assert.strictEqual(handed.id, "inv-7");
assert.strictEqual(opened, 1, "the handoff opens Chat in a window");
assert.strictEqual(shellWin.sendMessageCalls, 0, "the handoff never sends a message");
assert(!shellDoc.body.children.some((child) => child.id === "gb-selection-pill"),
  "the pill yields to Chat after the handoff");

const line = GB.prefillLine(first);
assert(line.indexOf("Week planning") !== -1, "the context line names the selection");
const kept = GB.replacePrefill("my draft", "", line);
assert.strictEqual(kept, line + "\nmy draft", "the draft is kept below the context line");
const replaced = GB.replacePrefill(kept, line, GB.prefillLine({ app: "calendar", id: "43", type: "event", title: "Retro" }));
assert(replaced.indexOf("Retro") !== -1 && replaced.indexOf("Week planning") === -1,
  "a new selection replaces the previous line");
assert(replaced.endsWith("my draft"), "replacing the context never touches the draft");
assert.strictEqual(GB.clearPrefill(replaced, GB.prefillLine({ app: "calendar", id: "43", type: "event", title: "Retro" })),
  "my draft", "removing the context leaves the draft");

// The shell menu is the keyboard/touch-safe affordance: a right-click (or a
// Shift+F10 / long press routed through the same builder) offers Ask Chat.
vm.runInContext(fs.readFileSync(path.join(suiteDir, "js", "simple-context-menu.js"), "utf8"),
  shellSandbox, { filename: "simple-context-menu.js" });
const rowNode = makeElement("div");
rowNode.setAttribute("data-gb-sel-app", "billing");
rowNode.setAttribute("data-gb-sel-id", "inv-9");
rowNode.setAttribute("data-gb-sel-type", "invoice");
rowNode.setAttribute("data-gb-sel-title", "Invoice 9");
const rowTarget = makeElement("span");
rowTarget.closest = (selector) => (selector.indexOf("data-gb-sel") !== -1 ? rowNode : null);
let prevented = false;
shellDoc.dispatchEvent({
  type: "contextmenu",
  target: rowTarget,
  clientX: 10,
  clientY: 10,
  defaultPrevented: false,
  preventDefault() { prevented = true; },
});
assert(prevented, "the shell takes the context menu for a selectable row");
const menuNode = shellDoc.body.children.find((child) => child.className.indexOf("simple-context-menu") !== -1);
assert(menuNode, "the context menu is the shell-owned surface");
const menuItems = menuNode.children.filter((child) => child.className === "desktop-context-item");
assert.strictEqual(menuItems[0].textContent, "Ask Chat about this", "the first action hands the selection to Chat");
menuItems[0].dispatchEvent({ type: "click", stopPropagation() {} });
assert.strictEqual(opened, 2, "the menu action performs the same handoff");
GB.clear();

// ---- Chat handoff ---------------------------------------------------------

const input = makeElement("textarea");
input.value = "my draft";
const form = makeElement("form");
const footer = makeElement("footer");
footer.appendChild(form);
const chatApp = makeElement("div");
const chatDoc = makeDocument({
  messageInput: input,
  chatForm: form,
  "chat-app": chatApp,
  "chat-footer": footer,
});
chatDoc.body.appendChild(footer);
const chatWin = {
  sessionStorage: shellWin.sessionStorage,
  APPS_REGISTRY: shellWin.APPS_REGISTRY,
  gbAppTitle: shellWin.gbAppTitle,
  CustomEvent: shellWin.CustomEvent,
  Event: shellWin.Event,
  gbT: shellWin.gbT,
  getSelection: shellWin.getSelection,
  listeners: {},
  addEventListener(type, handler) {
    (chatWin.listeners[type] = chatWin.listeners[type] || []).push(handler);
  },
  dispatchEvent(event) {
    (chatWin.listeners[event.type] || []).forEach((handler) => handler(event));
    return true;
  },
  sendMessageCalls: 0,
  sendMessage: () => { chatWin.sendMessageCalls += 1; },
  setInterval: () => 1,
  clearInterval: () => {},
  setTimeout: () => 0,
};
chatWin.window = chatWin;
chatDoc.activeElement = input;

const chatSandbox = sandboxFor(chatDoc, chatWin);
vm.runInContext(fs.readFileSync(path.join(suiteDir, "js", "selection-context.js"), "utf8"),
  chatSandbox, { filename: "selection-context.js" });
vm.runInContext(fs.readFileSync(path.join(suiteDir, "chat", "chat-selection-context.js"), "utf8"),
  chatSandbox, { filename: "chat-selection-context.js" });

chatWin.GBSelection.set({ app: "calendar", id: "42", type: "event", title: "Week planning" });
assert(input.value.indexOf("Week planning") !== -1, "Chat prefills the context");
assert(input.value.endsWith("my draft"), "Chat keeps the existing draft");
assert.strictEqual(chatWin.sendMessageCalls, 0, "Chat does not send on handoff");

fire(chatDoc, "gb:selection", { app: "calendar", id: "43", type: "event", title: "Retro" });
assert(input.value.indexOf("Retro") !== -1, "a new selection reaches the composer");
assert(input.value.indexOf("Week planning") === -1, "the previous context line is replaced");
assert(input.value.endsWith("my draft"), "the draft survives a second handoff");

const chip = chatDoc.getElementById("chat-app");
assert(chip, "the chat app stays mounted");
fire(chatWin, "gb-chat-message-sent", {});
assert.strictEqual(chatWin.GBSelection.get(), null, "sending consumes the selection");
assert.strictEqual(input.value, "my draft", "the sent context does not leak into the next draft");

chatWin.GBSelection.set({ app: "calendar", id: "44", type: "event", title: "Review" });
const chipNode = footer.children.find((child) => child.id === "chatSelectionContext");
assert(chipNode && chipNode.hidden === false, "Chat shows its context chip");
const removeBtn = chipNode.children.find((child) => child.className === "chat-selection-remove");
removeBtn.dispatchEvent({ type: "click" });
assert.strictEqual(input.value, "my draft", "removing the chip keeps the draft");
assert.strictEqual(chatWin.GBSelection.get(), null, "removing the chip clears the selection");

console.log("PASS selection-chat: contract + shell menu + chat handoff");
