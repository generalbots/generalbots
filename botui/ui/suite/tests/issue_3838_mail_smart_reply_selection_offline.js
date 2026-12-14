#!/usr/bin/env node
"use strict";

/*
 * #3838 — clicking a Smart Reply suggestion opened Compose empty.
 *
 * The chip writes the chosen text into #compose-body and then calls
 * openCompose(). openCompose() resets the composer (resetComposeModel), so the
 * suggestion was erased and the delayed local-draft restore (02b_drafts.begin,
 * 60 ms) could put an older message in its place instead.
 *
 * This Node/VM regression loads the shipped Smart Reply module and the shipped
 * chip wrapper in a tiny sandbox whose openCompose mirrors 01_compose.js:
 *   1. the dialog is shown and every field is cleared;
 *   2. a local draft restore runs later and only fills an empty composer.
 * It proves the chosen suggestion is applied after the reset, survives that
 * delayed restore, replaces a previous choice, and never reopens with a stale
 * suggestion.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3838_mail_smart_reply_selection_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SMART_REPLY = "botui/ui/suite/mail/modules/05a_smart_reply.js";
const WRAPPER = "botui/ui/suite/mail/modules/05_init_extras.js";
const STALE_DRAFT = "Stale draft from before the selection";

function escapeHtml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function boot() {
  const timers = [];
  const events = [];
  const body = {
    _text: "",
    _html: "",
    focus() {
      events.push("body:focus");
    },
    dispatchEvent(event) {
      events.push("body:" + (event && event.type ? event.type : "event"));
      return true;
    },
  };
  /* A real DOM keeps textContent and innerHTML in sync; 02b_drafts.js checks
   * the body's innerHTML when deciding whether a local draft may be applied. */
  Object.defineProperty(body, "textContent", {
    get() {
      return this._text;
    },
    set(value) {
      this._text = String(value);
      this._html = escapeHtml(this._text);
    },
  });
  Object.defineProperty(body, "innerHTML", {
    get() {
      return this._html;
    },
    set(value) {
      this._html = String(value);
      this._text = this._html
        .replace(/<[^>]*>/g, "")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&quot;/g, '"')
        .replace(/&amp;/g, "&");
    },
  });
  const nodes = { "compose-body": body };
  nodes["compose-modal"] = {
    open: false,
    showModal() {
      this.open = true;
      events.push("modal:open");
    },
  };

  /* Mirrors 01_compose.js: show the dialog, clear the whole model, then let
   * 02b_drafts.begin() restore a local snapshot 60 ms later when the composer
   * still has no intent. */
  function openCompose() {
    events.push("openCompose");
    nodes["compose-modal"].showModal();
    body.textContent = "";
    body.innerHTML = "";
    timers.push(function () {
      events.push("draft:check");
      if (!String(body.innerHTML || "").trim()) {
        body.textContent = STALE_DRAFT;
        events.push("draft:restored");
      }
    });
  }

  const document = {
    readyState: "loading",
    body: { addEventListener() {} },
    addEventListener() {},
    getElementById(id) {
      return nodes[id] || null;
    },
    querySelector() {
      return null;
    },
    querySelectorAll() {
      return [];
    },
    createElement() {
      return { dataset: {}, setAttribute() {}, appendChild() {} };
    },
  };
  const window = {
    gbT(key, fallback) {
      return fallback;
    },
    getGBAccessToken() {
      return "";
    },
    openCompose,
    Event: function Event(type, init) {
      this.type = type;
      this.bubbles = !!(init && init.bubbles);
    },
  };
  const sandbox = {
    window,
    document,
    console: {
      log: console.log,
      debug() {},
      warn: console.warn,
      error: console.error,
    },
    Promise,
    JSON,
    String,
    RegExp,
    Object,
    Array,
    Date,
    URLSearchParams,
    atob(value) {
      return Buffer.from(value, "base64").toString("binary");
    },
    escape: global.escape,
    setTimeout(callback) {
      timers.push(callback);
      return timers.length;
    },
    clearTimeout() {},
    fetch() {
      throw new Error("selecting a suggestion must not fetch");
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(read(SMART_REPLY), sandbox, { filename: "05a_smart_reply.js" });
  vm.runInContext(read(WRAPPER), sandbox, { filename: "05_init_extras.js" });
  return {
    sandbox,
    window,
    body,
    nodes,
    events,
    runTimers() {
      while (timers.length) timers.shift()();
    },
  };
}

function pass(label) {
  console.log("PASS " + label);
}

function select(env, text) {
  assert.strictEqual(typeof env.window.useSmartReply, "function",
    "the chip wrapper exposes window.useSmartReply");
  env.window.useSmartReply(text);
}

function main() {
  // 1. The chosen suggestion is applied after openCompose cleared the model.
  let env = boot();
  env.body.textContent = "Old reply from the previous composer";
  select(env, "Yes — I can help with that.");
  assert.strictEqual(env.nodes["compose-modal"].open, true,
    "selecting a suggestion opens the composer");
  assert.strictEqual(env.body.textContent, "Yes — I can help with that.",
    "the chosen suggestion survives the composer reset");
  assert(env.events.indexOf("openCompose") !== -1, "openCompose ran");
  assert(env.events.indexOf("body:focus") > env.events.indexOf("openCompose"),
    "the body is filled after the composer reset, not before it");
  assert(env.events.indexOf("body:input") !== -1,
    "the applied suggestion is announced as an input edit");
  pass("chosen suggestion survives openCompose and is applied afterwards");

  // 2. The delayed local-draft restore sees intent and never overwrites it.
  env.runTimers();
  assert.strictEqual(env.body.textContent, "Yes — I can help with that.",
    "the 60 ms draft restore does not replace the selection");
  assert.strictEqual(env.events.indexOf("draft:restored"), -1,
    "no stale draft is restored over the chosen suggestion");
  pass("delayed draft restore does not overwrite the selection");

  // 3. Direct module use (the same function the wrapper calls) behaves the same.
  env = boot();
  env.window.GBMailSmartReply.use("Glad it helped.");
  assert.strictEqual(env.body.textContent, "Glad it helped.",
    "GBMailSmartReply.use fills the composer after opening it");
  pass("direct use() keeps the suggestion");

  // 4. A second selection replaces the first; running both timers keeps the
  //    newest suggestion rather than the first or a stale draft.
  env = boot();
  select(env, "First suggestion");
  select(env, "Second suggestion");
  env.runTimers();
  assert.strictEqual(env.body.textContent, "Second suggestion",
    "the newest choice is what remains in the composer");
  assert.strictEqual(env.events.filter(function (name) {
    return name === "openCompose";
  }).length, 2, "every selection opens the composer again");
  pass("a new selection replaces the previous one");

  // 5. Markup is selected as text: the body gets textContent, never markup.
  env = boot();
  const markup = "<img src=x onerror=alert(1)>";
  select(env, markup);
  assert.strictEqual(env.body.textContent, markup, "the suggestion is kept as text");
  assert.strictEqual(env.body.innerHTML.indexOf("<img"), -1,
    "selecting never injects markup");
  pass("the suggestion is applied as text");

  // 6. Opening Compose later (without a chip) does not re-apply a stale choice.
  env = boot();
  select(env, "Selected for this reply");
  env.runTimers();
  assert.strictEqual(env.body.textContent, "Selected for this reply",
    "the selection is still there after its draft check");
  env.window.openCompose();
  assert.strictEqual(env.body.textContent, "", "a fresh compose starts empty");
  env.runTimers();
  assert.strictEqual(env.body.textContent, STALE_DRAFT,
    "only the existing draft store may fill a fresh empty composer");
  pass("a later New message does not reuse the old selection");

  console.log("issue_3838_mail_smart_reply_selection_offline: PASS");
}

try {
  main();
} catch (error) {
  console.error("FAIL " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
}
