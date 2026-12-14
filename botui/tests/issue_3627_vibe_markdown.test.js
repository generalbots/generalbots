"use strict";

/* #3627 — Vibe chat must sanitize marked output before innerHTML.
 *
 * Vibe renders LLM/agent output (tool results, fetched pages, user prompts).
 * The bot/stream paths used `div.innerHTML = marked.parse(text)` with no
 * sanitizer, and the system path injected server error strings as HTML.
 * These tests pin: (1) marked output always goes through GBSanitize before
 * innerHTML, (2) system lines use textContent, (3) the sanitizer is required —
 * missing it falls back to escaped text.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SOURCE = path.join(__dirname, "..", "ui", "suite", "vibe", "vibe-helpers.js");
const PARTIAL = path.join(__dirname, "..", "ui", "suite", "partials", "vibe.html");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label);
  }
}

function makeElement(tag) {
  const el = {
    tagName: tag,
    style: {},
    className: "",
    children: [],
    scrollTop: 0,
    scrollHeight: 0,
    _textContent: "",
    _innerHTML: "",
    _innerHTMLAssignments: 0,
    appendChild(child) {
      this.children.push(child);
      return child;
    },
    removeAttribute() {},
  };
  Object.defineProperty(el, "textContent", {
    get() {
      return this._textContent;
    },
    set(value) {
      this._textContent = String(value);
      /* what `esc()` would produce from the text */
      this._innerHTML = String(value)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "&#39;");
    },
  });
  Object.defineProperty(el, "innerHTML", {
    get() {
      return this._innerHTML;
    },
    set(value) {
      this._innerHTMLAssignments++;
      this._innerHTML = String(value);
    },
  });
  return el;
}

function loadHelpers(options) {
  options = options || {};
  const elements = {
    vibeChatMirror: makeElement("div"),
    vibeRunnerLogList: makeElement("div"),
    "stream-1": makeElement("div"),
  };
  const sandbox = {
    console: console,
    document: {
      getElementById: function (id) {
        return Object.prototype.hasOwnProperty.call(elements, id) ? elements[id] : null;
      },
      createElement: function (tag) {
        return makeElement(tag);
      },
      body: { appendChild: function () {} },
    },
  };
  sandbox.window = sandbox;
  sandbox.elements = elements;
  sandbox.sanitizerCalls = [];
  sandbox.markedParseCalls = [];
  if (options.sanitizer !== false) {
    sandbox.GBSanitize = {
      html: function (html) {
        sandbox.sanitizerCalls.push(html);
        return "<p>sanitized</p>";
      },
    };
  }
  if (options.marked !== false) {
    sandbox.marked = {
      parse: function (text) {
        sandbox.markedParseCalls.push(text);
        return text; // marked passes raw HTML through
      },
    };
  }
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, {
    filename: "vibe-helpers.js",
  });
  return sandbox;
}

/* 1. Bot message: marked output is sanitized before the innerHTML assignment. */
const bot = loadHelpers();
const botPayload = '<img src=x onerror="alert(1)">';
bot.vibeAddMsg("bot", botPayload);
const botEl = bot.elements.vibeChatMirror.children[0];
check(bot.markedParseCalls[0] === botPayload, "marked.parse did not receive the payload");
check(bot.sanitizerCalls[0] === botPayload, "GBSanitize did not receive marked output");
check(botEl._innerHTML === "<p>sanitized</p>",
  "bot message bypassed the sanitizer: " + botEl._innerHTML);
check(botEl._innerHTMLAssignments === 1, "bot message was not assigned exactly once");

/* 2. System message: plain text, never HTML. */
const system = loadHelpers();
const systemPayload = '<img src=x onerror="alert(1)"> project "Evil <b>"';
system.vibeAddMsg("system", systemPayload);
const systemEl = system.elements.vibeRunnerLogList.children[0];
check(systemEl.textContent === systemPayload, "system message did not use textContent");
check(systemEl._innerHTMLAssignments === 0, "system message was injected as HTML");
check(systemEl._innerHTML.indexOf("<img") === -1, "system message kept raw markup");

/* 3. Streaming update and finalize use the same sanitized renderer. */
const stream = loadHelpers();
stream.vibeStreamId = "stream-1";
stream.vibeStreamContent = "";
stream.vibeUpdateStream("<script>alert(1)</script>");
check(stream.elements["stream-1"].innerHTML === "<p>sanitized</p>",
  "stream update bypassed the sanitizer");
check(stream.sanitizerCalls.length === 1, "stream update skipped GBSanitize");
stream.vibeFinalizeStream();
check(stream.elements["stream-1"].innerHTML === "<p>sanitized</p>",
  "stream finalize bypassed the sanitizer");

/* 4. Without the sanitizer the renderer fails closed to escaped text. */
const noSanitizer = loadHelpers({ sanitizer: false });
check(noSanitizer.vibeRenderMarkdown('<img src=x onerror="alert(1)">') ===
  "&lt;img src=x onerror=&quot;alert(1)&quot;&gt;",
  "missing sanitizer did not fall back to escaped text: " +
    noSanitizer.vibeRenderMarkdown('<img src=x onerror="alert(1)">'));

/* 5. Without marked, raw text is still escaped. */
const noMarked = loadHelpers({ marked: false });
check(noMarked.vibeRenderMarkdown("<b>x</b>") === "&lt;b&gt;x&lt;/b&gt;",
  "missing marked did not escape text");

/* 6. The vibe partial actually loads the shared sanitizer before its helpers. */
const partial = fs.readFileSync(PARTIAL, "utf8");
const sanitizerAt = partial.indexOf("/suite/chat/chat-sanitize.js");
const helpersAt = partial.indexOf("/suite/vibe/vibe-helpers.js");
check(sanitizerAt !== -1, "vibe partial does not load chat-sanitize.js");
check(sanitizerAt !== -1 && helpersAt !== -1 && sanitizerAt < helpersAt,
  "chat-sanitize.js must load before vibe-helpers.js");

if (failed) {
  console.error("issue_3627_vibe_markdown: " + passed + " passed, " + failed + " failed");
  process.exit(1);
}
console.log("issue_3627_vibe_markdown: " + passed + " passed");
