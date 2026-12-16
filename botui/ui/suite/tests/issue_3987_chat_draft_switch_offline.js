#!/usr/bin/env node
"use strict";

/*
 * #3987 — switching conversations within 200 ms of typing must not erase the
 * destination's saved draft.
 *
 * The shipping draft module runs in a Node vm over an in-memory localStorage
 * and a fake clock. The composer and chat window are the narrow DOM the module
 * touches, so every debounce, restore and key change is deterministic:
 *   1. switch at 20, 120, 199 and 250 ms — A keeps Alpha, B keeps Beta;
 *   2. A -> B -> C with typing during C's restore — no stale timer overwrites;
 *   3. clearing B empties only B, keeps focus and announces the conversation;
 *   4. blur and deliberate clearing during a restore never delete the target.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3987_chat_draft_switch_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const DRAFTS = "botui/ui/suite/chat/chat-ask-drafts.js";
const CHAT_HTML = "botui/ui/suite/partials/chat.html";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const PREFIX = "gb-chat-draft:";

let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

class MemoryStorage {
  constructor(initial) { this.data = Object.assign({}, initial || {}); }
  getItem(key) { return Object.prototype.hasOwnProperty.call(this.data, key) ? this.data[key] : null; }
  setItem(key, value) { this.data[key] = String(value); }
  removeItem(key) { delete this.data[key]; }
}

class Clock {
  constructor() { this.now = 0; this.seq = 0; this.timers = []; }
  setTimeout(fn, ms) {
    const timer = { at: this.now + (ms || 0), fn: fn, order: ++this.seq };
    this.timers.push(timer);
    return timer;
  }
  clearTimeout(timer) {
    if (!timer) return;
    this.timers = this.timers.filter((entry) => entry !== timer);
  }
  advance(ms) {
    const target = this.now + (ms || 0);
    for (;;) {
      this.timers.sort((a, b) => a.at - b.at || a.order - b.order);
      const due = this.timers[0];
      if (!due || due.at > target) break;
      this.timers.shift();
      this.now = due.at;
      if (typeof due.fn === "function") due.fn();
    }
    this.now = target;
  }
}

function catalogValue(key) {
  const templates = {
    "chat-conversation-active": "Active conversation: { $title }",
    "chat-conversation-untitled": "Untitled conversation"
  };
  return templates[key];
}

function gbT(key, fallback, params) {
  let text = catalogValue(key);
  if (text === undefined) text = fallback == null ? key : String(fallback);
  if (!params || typeof params !== "object") return text;
  return text.replace(/\{\s*\$?([^{}]+?)\s*\}/g, (token, name) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
}

function conversationItem(sessionId, title) {
  return {
    dataset: { sessionId: sessionId },
    querySelector(selector) {
      return selector === ".chat-sidebar-conv-name" ? { textContent: title } : null;
    }
  };
}

function makeEnv(seed, items) {
  const clock = new Clock();
  const storage = new MemoryStorage(seed);
  const listeners = {};
  const handlers = {};
  const sidebar = items || [];

  const input = {
    id: "messageInput",
    value: "",
    dataset: {},
    addEventListener(type, fn) {
      (handlers[type] = handlers[type] || []).push(fn);
    },
    dispatchEvent(event) {
      (handlers[event.type] || []).slice().forEach((fn) => fn(event));
      return true;
    },
    focus() { document.activeElement = input; }
  };
  const live = { id: "gbChatDraftLive", textContent: "" };
  const log = {
    id: "messages", scrollTop: 0, dataset: {},
    addEventListener() {}, querySelector() { return null; }, querySelectorAll() { return []; }
  };
  const body = { id: "body" };
  const document = {
    readyState: "complete",
    body: body,
    activeElement: input,
    getElementById(id) {
      if (id === "messageInput") return input;
      if (id === "gbChatDraftLive") return live;
      if (id === "messages") return log;
      return null;
    },
    addEventListener(type, fn) { (listeners["doc:" + type] = listeners["doc:" + type] || []).push(fn); },
    querySelectorAll() { return sidebar; }
  };

  const window = {
    localStorage: storage,
    ChatState: { currentSessionId: "A", currentBotId: "default" },
    Event: function Event(type, init) { this.type = type; this.bubbles = !!(init && init.bubbles); },
    CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
    gbT: gbT,
    gbLogError() {},
    setTimeout(fn, ms) { return clock.setTimeout(fn, ms); },
    clearTimeout(timer) { clock.clearTimeout(timer); },
    setInterval() { return 0; },
    clearInterval() {},
    addEventListener(type, fn) { (listeners["win:" + type] = listeners["win:" + type] || []).push(fn); },
    dispatchEvent(event) {
      (listeners["win:" + event.type] || []).slice().forEach((fn) => fn(event));
      return true;
    }
  };
  window.window = window;
  window.document = document;

  vm.runInContext(read(DRAFTS), vm.createContext(window), { filename: DRAFTS });

  function type(value) {
    input.value = value;
    input.dispatchEvent(new window.Event("input", { bubbles: true }));
  }
  function switchTo(sessionId) {
    window.ChatState.currentSessionId = sessionId;
    window.dispatchEvent(new window.CustomEvent("gb-chat-session-changed", {
      detail: { session_id: sessionId }
    }));
  }
  function blur() { input.dispatchEvent({ type: "blur" }); }
  function draft(sessionId) { return storage.getItem(PREFIX + sessionId); }

  return { clock, storage, window, document, input, live, type, blur, switchTo, draft };
}

/* 1. A debounce left behind by the departing thread never erases the target. */
function switchAtEveryDebounceBoundary() {
  [20, 120, 199, 250].forEach((delay) => {
    const env = makeEnv({ [PREFIX + "B"]: "Beta" });
    check(env.draft("A") === null, delay + "ms: A starts without a draft");

    env.type("Alpha");
    env.clock.advance(delay);
    check(env.input.value === "Alpha", delay + "ms: A still shows Alpha before the switch");

    env.switchTo("B");
    env.clock.advance(400);

    check(env.input.value === "Beta", delay + "ms: B restores its saved draft");
    check(env.draft("A") === "Alpha", delay + "ms: A keeps Alpha");
    check(env.draft("B") === "Beta", delay + "ms: B still keeps Beta");

    env.switchTo("A");
    env.clock.advance(400);
    check(env.input.value === "Alpha", delay + "ms: returning to A restores Alpha");
    check(env.draft("B") === "Beta", delay + "ms: B survived the return trip");
    console.log("  switch at " + delay + "ms -> Alpha and Beta both survive");
  });
}

/* 2. Rapid A -> B -> C with typing during C's restoration. */
function rapidSwitchAndTypeDuringRestore() {
  const env = makeEnv({
    [PREFIX + "A"]: "Alpha",
    [PREFIX + "B"]: "Beta",
    [PREFIX + "C"]: "Gamma"
  });

  env.switchTo("B");
  env.clock.advance(50);
  env.switchTo("C");
  env.clock.advance(50);
  env.type("Edited in C");

  env.clock.advance(100);
  check(env.input.value === "Edited in C", "typing during the restore is kept");

  env.clock.advance(200);
  check(env.input.value === "Edited in C", "no stale timer replaces the typed text");
  check(env.draft("C") === "Edited in C", "C saves the deliberate edit");
  check(env.draft("B") === "Beta", "a skipped restore never blanked B");
  check(env.draft("A") === "Alpha", "A is untouched by the rapid switch");

  env.switchTo("B");
  env.clock.advance(400);
  check(env.input.value === "Beta", "B still restores after the burst");
  env.switchTo("A");
  env.clock.advance(400);
  check(env.input.value === "Alpha", "A still restores after the burst");
  console.log("  A -> B -> C with typing in C -> no stale timer wins");
}

/* 3. Clearing B empties only B, keeps focus and announces the conversation. */
function clearingOneDraftStaysLocal() {
  const env = makeEnv({
    [PREFIX + "A"]: "Alpha",
    [PREFIX + "B"]: "Beta"
  }, [conversationItem("B", "Beta plan")]);

  env.switchTo("B");
  env.clock.advance(400);
  check(env.input.value === "Beta", "B opens with Beta");
  check(env.live.textContent === "Active conversation: Beta plan",
    "the active conversation is announced (got: " + env.live.textContent + ")");
  check(env.document.activeElement === env.input, "focus stays in the composer");

  env.type("");
  env.clock.advance(250);
  check(env.draft("B") === null, "the deliberate clear removes only B");

  env.switchTo("A");
  env.clock.advance(400);
  check(env.input.value === "Alpha", "A reopens with Alpha");
  check(env.draft("A") === "Alpha", "A is not cleared with B");
  check(env.document.activeElement === env.input, "focus is retained when A reopens");

  env.switchTo("B");
  env.clock.advance(400);
  check(env.input.value === "", "B reopens empty");
  check(env.draft("B") === null, "B stays empty");
  check(env.draft("A") === "Alpha", "A survives B's empty reopen");
  console.log("  clearing B -> only B is empty, focus and announcement hold");
}

/* 4. A blurred or deliberately emptied destination is never re-filled. */
function destinationEditsBeatTheRestore() {
  const blurred = makeEnv({ [PREFIX + "B"]: "Beta" });
  blurred.switchTo("B");
  blurred.clock.advance(60);
  blurred.blur();
  blurred.clock.advance(400);
  check(blurred.input.value === "Beta", "a blur during the restore keeps Beta");
  check(blurred.draft("B") === "Beta", "a blur never deletes Beta");

  const emptied = makeEnv({ [PREFIX + "B"]: "Beta" });
  emptied.switchTo("B");
  emptied.clock.advance(60);
  emptied.type("");
  emptied.clock.advance(400);
  check(emptied.input.value === "", "clearing during the restore stays empty");
  check(emptied.draft("B") === null, "clearing during the restore removes B");
  console.log("  blur / clear during restore -> destination edits win");
}

/* 5. Static wiring: the live region, the module and all catalogs. */
function staticWiring() {
  const html = read(CHAT_HTML);
  check(/chat-ask-drafts\.js\?v=\d+/.test(html), "chat.html loads the draft module");

  const drafts = read(DRAFTS);
  check(drafts.includes("gbChatDraftLive"), "the module owns the draft live region");
  check(drafts.includes('region.className = "sr-only"'), "the region is visually hidden");
  check(drafts.includes('setAttribute("role", "status")'), "the region is a status");
  check(drafts.includes('setAttribute("aria-live", "polite")'), "the region is polite");
  check(drafts.includes("clearTimeout(STATE.timer)"), "the switch cancels the save debounce");
  check(drafts.includes("clearTimeout(STATE.restoreTimer)"), "the switch cancels a pending restore");
  check(drafts.includes("generation !== STATE.gen"), "delayed restores are generation-bound");
  check(drafts.includes("composerOwned"), "a transiently empty composer is not saved");
  check(!/sendMessage\s*\(/.test(drafts), "the draft module never sends");
  check(!/\bfetch\s*\(/.test(drafts), "the draft module never calls the network");

  LOCALES.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/ui-chat.ftl");
    check(catalog.includes("chat-conversation-active ="),
      locale + " carries chat-conversation-active");
  });
}

switchAtEveryDebounceBoundary();
rapidSwitchAndTypeDuringRestore();
clearingOneDraftStaysLocal();
destinationEditsBeatTheRestore();
staticWiring();

console.log("issue #3987 chat draft switching: " + passed + " checks passed, 0 failed");
