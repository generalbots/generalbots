#!/usr/bin/env node
"use strict";

/*
 * #3667 — contextual Chat has one handoff for scoped drafts.
 *
 * The app descriptors (People profile/actions, the app assistant panel) no
 * longer write #messageInput themselves. They pass a draft key and a store to
 * GBEntityChat.handoff, which:
 *   1. keeps unrelated text in the composer and never seeds twice,
 *   2. restores a saved draft only into an empty composer, per record,
 *   3. drops a stale handoff when the scope changes while Chat loads,
 *   4. revalidates the reference before anything is written,
 *   5. focuses Chat, never sends, and keeps the draft plus Retry when Chat
 *      cannot open.
 *
 * Real modules run over the shared mini DOM. No server, browser or cargo.
 * Run: node botui/ui/suite/tests/issue_3667_entity_chat_handoff_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const readRepo = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

if (!MiniNode.prototype.append) {
  MiniNode.prototype.append = function () {
    for (let i = 0; i < arguments.length; i += 1) this.appendChild(arguments[i]);
  };
}

let passed = 0;
let failed = 0;
function check(label, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + label);
  } catch (error) {
    failed += 1;
    console.error("FAIL " + label + " — " + (error && (error.message || String(error))));
  }
}

function memoryStore(seed) {
  const map = new Map(Object.entries(seed || {}));
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
    keys() { return Array.from(map.keys()); }
  };
}

function makeEvent(type, init) {
  return {
    type: String(type), bubbles: !!(init && init.bubbles),
    defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this._stopped = true; }
  };
}

function build(options) {
  const opts = options || {};
  const doc = createDocument();
  const createElement = doc.createElement.bind(doc);
  doc.createElement = (tag) => {
    const node = createElement(tag);
    node.append = (...items) => items.forEach((item) => node.appendChild(item));
    if (String(tag).toLowerCase() === "textarea" && !Object.getOwnPropertyDescriptor(node, "rows")) {
      Object.defineProperty(node, "rows", { value: 2, writable: true, configurable: true });
    }
    return node;
  };

  const timers = [];
  let timerId = 0;
  function setTimeout(fn) {
    timerId += 1;
    timers.push({ id: timerId, fn: fn });
    return timerId;
  }
  function clearTimeout(id) {
    const at = timers.findIndex((item) => item.id === id);
    if (at !== -1) timers.splice(at, 1);
  }
  function flush(rounds) {
    for (let round = 0; round < (rounds || 8); round += 1) {
      const batch = timers.splice(0, timers.length);
      batch.forEach((item) => item.fn());
    }
  }

  const listeners = {};
  const toasts = [];
  const win = {
    gbT(key, fallback, params) {
      let text = String(fallback == null ? key : fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    ChatState: { selectedMentions: [], currentSessionId: "s1", currentBotId: "default" },
    APPS_REGISTRY: [{ id: "chat" }, { id: "people" }],
    GBToasts: { show(title, message, kind, toastOptions) { toasts.push({ title, message, kind, options: toastOptions }); } },
    Event: function Event(type, init) { return makeEvent(type, init); },
    CustomEvent: function CustomEvent(type, init) {
      const event = makeEvent(type, init);
      event.detail = init && init.detail;
      return event;
    },
    addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
    dispatchEvent(event) { (listeners[event.type] || []).forEach((handler) => handler(event)); return true; },
    setTimeout, clearTimeout,
    setInterval() { return 0; }, clearInterval() {},
    sendCalls: 0,
    sendMessage() { win.sendCalls += 1; }
  };
  win.window = win;
  win.document = doc;

  const sandbox = {
    window: win, document: doc, console,
    Event: win.Event, CustomEvent: win.CustomEvent,
    setTimeout, clearTimeout, setInterval: win.setInterval, clearInterval: win.clearInterval
  };
  vm.createContext(sandbox);
  vm.runInContext(read("js/entity-chat.js"), sandbox, { filename: "entity-chat.js" });
  const chat = win.GBEntityChat;

  const fx = {
    doc, win, chat, timers, toasts, flush,
    input: null, opened: 0, openedWith: null,
    mountChat(value) {
      if (fx.input) return fx.input;
      const body = doc.createElement("section");
      body.id = "window-body-chat";
      const input = doc.createElement("textarea");
      input.id = "messageInput";
      input.value = value || "";
      body.appendChild(input);
      doc.body.appendChild(body);
      fx.input = input;
      return input;
    },
    openWindow() {
      win.WindowManager = {
        openWindows: [],
        focus() {},
        toggleMinimize() {},
        openDeepLink(appId) {
          fx.opened += 1;
          fx.openedWith = appId;
          win.WindowManager.openWindows = [{ id: "chat" }];
        }
      };
    }
  };
  if (opts.chatOpen) fx.mountChat(opts.draft);
  if (opts.windowManager !== false) fx.openWindow();
  return fx;
}

const context = "About Ana:";
const question = "Draft a message to Ana for my review. Do not send it.";

check("the app panel and People actions no longer edit the composer", () => {
  const panel = read("js/entity-chat-app.js");
  assert(!/fallbackDraft|getElementById\(["']messageInput|querySelector\(["']#messageInput/.test(panel),
    "the app panel has no direct composer write");
  assert(panel.includes("api.handoff("), "the app panel uses the shared handoff");
  const people = read("people/modules/people-state/02b_contact_profile.js");
  const start = people.slice(people.indexOf("function startChat"), people.indexOf("function sendEmail"));
  assert(!/getElementById\(["']messageInput/.test(start), "People startChat has no direct composer write");
  assert(!/personDraftBound|personDraftKey/.test(start), "no local composer binding survives");
  assert(start.includes("api.handoff("), "People uses the one handoff");
  assert(start.includes("gb-chat-draft:person:"), "the per-contact draft key is preserved");
  assert(start.includes("draftStore: contactDraftStore()"), "the store is passed to the handoff");
  assert(read("people/modules/people-state/05_profile_handoff.js").includes("GBEntityChat.attach"),
    "the profile action stays a small adapter");
});

check("every reused handoff string exists in all ten catalogs", () => {
  LOCALES.forEach((locale) => {
    const common = readRepo("botlib/locales/" + locale + "/common.ftl");
    const chat = readRepo("botlib/locales/" + locale + "/entity-chat.ftl");
    const people = readRepo("botlib/locales/" + locale + "/contacts.ftl");
    assert(common.includes("action-retry ="), locale + " has the Retry label");
    assert(chat.includes("entity-chat-chat-unavailable ="), locale + " keeps the draft notice");
    assert(people.includes("people-chat-draft-prefix ="), locale + " has the contact context");
  });
});

check("Chat closed: the handoff opens it, writes once and focuses it", () => {
  const fx = build({ chatOpen: false });
  const store = memoryStore();
  const result = fx.chat.handoff("people", context, question, { draftKey: "person:a", draftStore: store });
  assert(result.ok === true, "the handoff is accepted");
  assert.strictEqual(fx.opened, 1, "Chat is opened in a window");
  assert.strictEqual(fx.openedWith, "chat", "the Chat app is the destination");
  assert.strictEqual(fx.input, null, "nothing is written before the composer exists");

  const input = fx.mountChat("");
  fx.flush();
  assert(input.value.indexOf("Context: " + context) !== -1, "the authorized context leads the draft");
  assert(input.value.indexOf(question) !== -1, "the reviewable question follows");
  assert.strictEqual(fx.doc.activeElement, input, "focus lands in the Chat composer");
  assert.strictEqual(store.getItem("person:a"), input.value, "the scoped draft is saved");
  assert.strictEqual(fx.win.sendCalls, 0, "nothing is sent automatically");
});

check("Chat open with unrelated text: the draft is kept and never duplicated", () => {
  const fx = build({ chatOpen: true, draft: "my unrelated draft" });
  const store = memoryStore();
  fx.chat.handoff("people", context, question, { draftKey: "person:a", draftStore: store });
  assert(fx.input.value.indexOf("my unrelated draft") !== -1, "the existing text survives");
  assert.strictEqual(fx.input.value.indexOf(question), fx.input.value.lastIndexOf(question),
    "the question appears once");
  const first = fx.input.value;
  fx.chat.handoff("people", context, question, { draftKey: "person:a", draftStore: store });
  assert.strictEqual(fx.input.value, first, "a repeated handoff does not stack a copy");
  assert.strictEqual(fx.win.sendCalls, 0, "no stray submission");
});

check("switching records preserves each scoped draft without cross-writing", () => {
  const fx = build({ chatOpen: true });
  const store = memoryStore();
  const a = { key: "person:a", context: "About Ana:", question: "Draft a message to Ana." };
  const b = { key: "person:b", context: "About Ben:", question: "Draft a message to Ben." };
  fx.chat.handoff("people", a.context, a.question, { draftKey: a.key, draftStore: store, placement: "below" });
  fx.input.value += "\nAna note";
  fx.input.dispatchEvent(makeEvent("input", { bubbles: true }));
  const aDraft = store.getItem(a.key);
  assert(aDraft.indexOf("Ana note") !== -1, "typing updates Ana's scoped draft");

  fx.chat.handoff("people", b.context, b.question, { draftKey: b.key, draftStore: store, placement: "below" });
  assert(fx.input.value.indexOf("Ana note") !== -1, "Ana's text is not overwritten by Ben");
  assert(fx.input.value.indexOf(b.question) !== -1, "Ben's reviewed question is present");
  assert.strictEqual(store.getItem(a.key), aDraft, "Ben's selection does not rewrite Ana's key");

  fx.input.value = "";
  fx.chat.handoff("people", a.context, a.question, { draftKey: a.key, draftStore: store, placement: "below" });
  assert(fx.input.value.indexOf("Ana note") !== -1, "an empty composer restores Ana's draft");
  assert(fx.input.value.indexOf(b.question) === -1, "Ben's draft never leaks into Ana's restore");
});

check("a changed scope during loading only lets the latest draft land", () => {
  const fx = build({ chatOpen: false });
  const store = memoryStore();
  fx.chat.handoff("people", "About Ana:", "Draft a message to Ana.", { draftKey: "person:a", draftStore: store });
  fx.chat.handoff("people", "About Ben:", "Draft a message to Ben.", { draftKey: "person:b", draftStore: store });
  const input = fx.mountChat("");
  fx.flush();
  assert(input.value.indexOf("About Ben:") !== -1, "the latest scope wins");
  assert(input.value.indexOf("About Ana:") === -1, "the stale scope never lands");
  assert.strictEqual(fx.win.sendCalls, 0, "no message is submitted");
});

check("a revoked reference is refused before the composer changes", () => {
  const fx = build({ chatOpen: true, draft: "keep" });
  const result = fx.chat.handoff("people", context, question, {
    draftKey: "person:a",
    checkAccess() { return { allowed: false, message: "access revoked" }; }
  });
  assert(result.ok === false, "the refusal is returned, not thrown");
  assert.strictEqual(result.reason, "access revoked", "the reason names the lost scope");
  assert.strictEqual(fx.input.value, "keep", "the existing draft is untouched");
  assert.strictEqual(fx.win.sendCalls, 0, "a revoked scope never sends");
});

check("Chat cannot open: the draft is kept and Retry is offered", () => {
  const fx = build({ chatOpen: false, windowManager: false });
  let offered = null;
  const result = fx.chat.handoff("people", context, question, {
    draftKey: "person:a",
    onUnavailable(payload, retry) { offered = { payload, retry }; }
  });
  assert(result.ok === false, "the handoff reports that Chat is unavailable");
  assert(offered && typeof offered.retry === "function", "a Retry callback is offered");
  assert(offered.payload.question === question, "the reviewed question is kept with Retry");
  const toast = fx.toasts[fx.toasts.length - 1];
  assert(toast && toast.options && toast.options.retry === offered.retry,
    "the toast carries the same Retry action");
  assert.strictEqual(fx.input, null, "no composer is written while Chat is closed");

  fx.openWindow();
  fx.mountChat("");
  offered.retry();
  fx.flush();
  assert(fx.input.value.indexOf(question) !== -1, "Retry seeds the kept draft once Chat opens");
  assert.strictEqual(fx.win.sendCalls, 0, "Retry still never sends");
});

check("the in-Chat event path keeps the draft and the Docs anchor", () => {
  const fx = build({ chatOpen: true, draft: "my draft" });
  fx.win.GBChatAskAbout = {};
  const seen = [];
  fx.win.addEventListener("gb:entity-chat-handoff", (event) => seen.push(event.detail));
  const result = fx.chat.handoff("docs", "Selected passage", "Improve this passage", {
    noMention: true,
    docsImproveAnchor: "docs-improve-42"
  });
  assert(result.ok === true, "the Chat-only path accepts the handoff");
  assert.strictEqual(seen.length, 1, "one in-memory payload reaches Chat");
  assert.strictEqual(fx.input.value, "my draft", "the composer is untouched by the service");
  assert.strictEqual(fx.input.dataset.docsImproveAnchor, "docs-improve-42",
    "the captured Docs anchor stays with the draft");
  assert.strictEqual(fx.win.sendCalls, 0, "the event path never sends");
});

check("attach routes its reviewed question through the same handoff", () => {
  const fx = build({ chatOpen: true });
  const host = fx.doc.createElement("section");
  fx.doc.body.appendChild(host);
  fx.chat.attach(host, {
    entity: { type: "person", id: "p-1", name: "Ana" },
    context: "Authorized profile: Ana",
    question: "What does this profile tell me?"
  });
  host.querySelector(".gb-entity-ask").click();
  const value = fx.input.value;
  assert(value.indexOf("@person:Ana") !== -1, "the record becomes a removable mention");
  assert(value.indexOf("Context: Authorized profile: Ana") !== -1, "the context stays explicit");
  assert(value.indexOf("What does this profile tell me?") !== -1, "the reviewed question is present");
  assert(host.querySelector(".gb-entity-chat-status").textContent.indexOf("draft") !== -1,
    "the panel says it is a draft");
  assert.strictEqual(fx.win.sendCalls, 0, "attach never sends");
});

console.log("\nissue_3667_entity_chat_handoff_offline: " + passed + " passed, " + failed + " failed");
if (failed) process.exit(1);
