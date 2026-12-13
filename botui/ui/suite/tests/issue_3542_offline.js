#!/usr/bin/env node
"use strict";
/*
 * #3542 — goal planning stays discoverable in Chat after the Concierge
 * launcher was removed. Offline only: static contracts plus the real
 * entity-chat handoff in a tiny VM. No server, browser, network or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3542_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "chat-empty-plan",
  "chat-plan-goal-title",
  "chat-plan-goal-context",
  "chat-plan-goal-prompt",
  "chat-plan-goal-question",
  "chat-plan-goal-open",
  "chat-plan-goal-unavailable",
];

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function src(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function el(tag) {
  const node = {
    tagName: String(tag || "div").toUpperCase(),
    id: "",
    className: "",
    type: "",
    value: "",
    hidden: false,
    disabled: false,
    textContent: "",
    dataset: {},
    attributes: {},
    children: [],
    parentNode: null,
    listeners: {},
    isConnected: true,
    selectionStart: 0,
    selectionEnd: 0,
    scrollTop: 0,
    scrollHeight: 0,
    classList: {
      add: (name) => { node.className = (node.className + " " + name).trim(); },
      remove: (name) => {
        node.className = (" " + node.className + " ").replace(" " + name + " ", " ").trim();
      },
      contains: (name) => (" " + node.className + " ").indexOf(" " + name + " ") !== -1,
    },
    append: (...items) => items.forEach((item) => node.appendChild(item)),
    appendChild: (child) => {
      child.parentNode = node;
      node.children.push(child);
      return child;
    },
    removeChild: (child) => {
      const at = node.children.indexOf(child);
      if (at !== -1) node.children.splice(at, 1);
      child.parentNode = null;
    },
    remove: () => { if (node.parentNode) node.parentNode.removeChild(node); },
    setAttribute: (name, value) => {
      node.attributes[name] = String(value);
      if (name === "id") node.id = String(value);
      if (name === "class") node.className = String(value);
    },
    getAttribute: (name) => (name in node.attributes ? node.attributes[name] : null),
    removeAttribute: (name) => { delete node.attributes[name]; },
    addEventListener: (type, handler) => {
      (node.listeners[type] = node.listeners[type] || []).push(handler);
    },
    dispatchEvent: (event) => {
      (node.listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
    focus: () => { node.focused = true; },
    setSelectionRange: (start, end) => { node.selectionStart = start; node.selectionEnd = end; },
    querySelector: (selector) => {
      const walk = (item) => {
        const name = selector.slice(1);
        if (selector.charAt(0) === "." && item.classList.contains(name)) return item;
        for (const child of item.children) {
          const found = walk(child);
          if (found) return found;
        }
        return null;
      };
      return walk(node);
    },
    querySelectorAll: () => [],
    closest: () => null,
  };
  return node;
}

function makeSandbox() {
  const input = el("textarea");
  input.id = "messageInput";
  input.value = "my draft";
  const document = {
    readyState: "complete",
    activeElement: null,
    body: el("body"),
    listeners: {},
    createElement: (tag) => el(tag),
    getElementById: (id) => (id === "messageInput" ? input : null),
    querySelector: (selector) => (selector === "#window-body-chat #messageInput" ? input : null),
    querySelectorAll: () => [],
    addEventListener: (type, handler) => {
      (document.listeners[type] = document.listeners[type] || []).push(handler);
    },
  };
  const window = {
    document,
    location: { search: "", href: "http://localhost:3000/suite/desktop.html?app=chat" },
    history: { replaceState: () => {} },
    APPS_REGISTRY: [{ id: "chat" }],
    ChatState: { selectedMentions: [] },
    openWindows: [],
    WindowManager: {
      openWindows: [],
      openDeepLink: () => {},
      focus: () => {},
      toggleMinimize: () => {},
    },
    toasts: [],
    GBToasts: { show: (title, message) => { window.toasts.push(message); } },
    gbT: (key, fallback) => fallback == null ? key : fallback,
    setTimeout: (fn) => { window.timers.push(fn); return window.timers.length; },
    clearTimeout: () => {},
    timers: [],
    Event: function Event(type) { this.type = type; },
  };
  window.window = window;
  window.globalThis = window;
  vm.createContext(window);
  return { window, input, document };
}

function load(sandbox, rel) {
  const file = path.join(SUITE, rel);
  vm.runInContext(fs.readFileSync(file, "utf8"), sandbox.window, { filename: file });
  return sandbox.window.GBEntityChat;
}

// 1. The retired endpoint is gone from every discovery path.
const spotlight = src("js/spotlight.js");
const executor = src("js/agent-executor.js");
const goalHandoff = src("js/entity-chat-goal.js");
assert(spotlight.indexOf("GBEntityChat.planGoal") !== -1, "search hands the goal to Chat");
assert(spotlight.indexOf("AgentExecutor") === -1, "search no longer runs the old executor");
assert(spotlight.indexOf("/api/agent/plan") === -1, "search never calls the retired endpoint");
assert(executor.indexOf("/api/agent/plan") === -1, "the executor never calls the retired endpoint");
assert(goalHandoff.indexOf("/api/agent/plan") === -1, "goal handoff never calls the retired endpoint");
assert(goalHandoff.indexOf("fetch(") === -1, "goal handoff never sends a request");

// 2. Empty Chat keeps both frequent commands and exposes the planning panel.
const empty = src("chat/messages/50_message_a_helpers.js");
const html = src("partials/chat.html");
assert(empty.indexOf("gb-chat-empty-plan") !== -1, "Chat empty state has a Plan a goal action");
assert(empty.indexOf("GBEntityChat.attachGoal") !== -1, "the action reuses the shared handoff");
assert(html.indexOf("entity-chat-goal.js") !== -1, "Chat loads the goal handoff adapter");
assert(html.indexOf("chat-goal-plan.js") !== -1, "Chat loads the legacy shortcut resolver");
assert(html.indexOf("entity-chat.css") !== -1, "Chat loads the shared chip/question styles");
assert(html.indexOf("entity-chat-goal.js") > html.indexOf("entity-chat.js"),
  "the goal adapter loads after the shared handoff");

// 3. The retired deep link explains itself and uses the reviewed handoff.
const registry = src("js/window-manager/01_registry.js");
const deeplinks = src("js/window-manager/06_deeplinks.js");
const conciergeLine = registry.split("\n").find((line) => line.trim().startsWith("concierge:"));
assert(conciergeLine && conciergeLine.indexOf('handoff: "goal"') !== -1,
  "Concierge destination declares the goal handoff");
assert(registry.indexOf("chat-plan-goal-open") !== -1, "the action label is catalogued");
assert(deeplinks.indexOf("GBEntityChat.planGoal") !== -1,
  "the removed-app action hands the old shortcut to Chat");
assert(deeplinks.indexOf("/api/agent/plan") === -1, "the removed-app action never calls the endpoint");
assert(deeplinks.indexOf("concierge-planning-prompt") === -1,
  "the old duplicated planning prompt is gone");

// 4. Saved URLs land on Chat instead of a blank or a bot-name guess.
const server = read("botui/src/ui_server/mod.rs") +
  read("botui/src/ui_server/legacy_redirects.rs");
assert(server.indexOf('"/suite/desktop.html?app=chat&plan=goal"') !== -1,
  "the legacy route targets Chat with the planning control");
assert(server.indexOf('route("/suite/concierge/*path"') !== -1,
  "old /suite/concierge paths are redirected");
assert(server.indexOf('route("/concierge/*path"') !== -1,
  "old host-root /concierge paths are redirected");

// 5. The query only names the control; the resolver never auto-sends.
const resolver = src("chat/chat-goal-plan.js");
assert(resolver.indexOf('get("plan") === "goal"') !== -1, "the resolver reads the plan control");
assert(resolver.indexOf("planGoal") !== -1, "a non-empty conversation uses the composer handoff");
assert(resolver.indexOf("button.click()") !== -1, "an empty conversation opens the inline panel");
assert(resolver.indexOf("sendMessage") === -1, "the resolver never sends a message");

// 6. Every locale carries the seven review strings and the new search wording.
LOCALES.forEach((locale) => {
  const catalog = read("botlib/locales/" + locale + "/ui-chat.ftl");
  KEYS.forEach((key) => {
    assert(new RegExp("^" + key + " = .+", "m").test(catalog),
      locale + " is missing " + key);
  });
  const shell = read("botlib/locales/" + locale + "/ui-shell.ftl");
  assert(/^spotlight-goal-subtitle = Concierge/m.test(shell),
    locale + " keeps the Concierge search subtitle");
  assert(shell.indexOf("execute across apps") === -1,
    locale + " no longer promises automatic execution");
});

// 7. The real handoff inserts an editable draft and keeps the existing one.
const sandbox = makeSandbox();
const GB = load(sandbox, "js/entity-chat.js");
load(sandbox, "js/entity-chat-goal.js");
assert(GB && typeof GB.planGoal === "function", "planGoal is exported");
assert(typeof GB.attachGoal === "function", "attachGoal is exported");
assert(GB.planGoal("Ship the launch") === true, "planGoal starts the Chat handoff");
assert.strictEqual(sandbox.input.value, "my draft\nShip the launch",
  "the goal prompt is appended below the existing draft");
assert.deepStrictEqual(sandbox.window.ChatState.selectedMentions, [],
  "a goal prompt creates no fake record mention");
assert.strictEqual(sandbox.window.toasts.length, 0, "the available path shows no error");

const host = el("div");
const handle = GB.attachGoal(host, {});
assert(handle && typeof handle.update === "function", "attachGoal returns the shared panel");
const chip = host.querySelector(".gb-entity-chip");
const question = host.querySelector(".gb-entity-question");
const ask = host.querySelector(".gb-entity-ask");
assert(chip && !chip.hidden, "the removable context chip is visible");
assert(question && question.value === "Help me break down a goal",
  "the question is editable and prefilled with the planning prompt");
assert(ask && ask.textContent === "Plan in Chat", "the action says what it does");

// Removing the chip must leave the typed question and the draft untouched.
const remove = host.querySelector(".gb-entity-chip-remove");
remove.dispatchEvent({ type: "click" });
assert(chip.hidden === true, "the context chip can be removed");
assert.strictEqual(question.value, "Help me break down a goal", "removing the chip keeps the question");
assert.strictEqual(sandbox.input.value, "my draft\nShip the launch", "removing the chip keeps the draft");

// 8. Unavailable Chat is explained inline/through a dismissible toast, not a send.
sandbox.window.WindowManager = null;
assert(GB.planGoal("Ship the launch") === false, "an unavailable Chat refuses the handoff");
assert(sandbox.window.toasts.length === 1 && /unavailable/i.test(sandbox.window.toasts[0]),
  "the unavailable path explains itself without sending");
assert.strictEqual(sandbox.window.ChatState.selectedMentions.length, 0,
  "the unavailable path leaves mentions untouched");

console.log("issue_3542_offline: all checks passed");
