#!/usr/bin/env node
"use strict";

/*
 * #3832 — "Improve this paragraph" rejected a valid selection before Chat
 * opened. The button handed GBEntityChat.open() an `app`/`title`/object
 * context instead of a record with a top-level type/id pair, so makeReference
 * returned null and open() bailed out with focus left on the editor.
 *
 * Runs the shipped js/entity-chat.js and docs/modules/93_style_nav.js in a Node
 * vm over tests/lib/mini_dom.js. The valid case selects "Alfa 42" across an
 * inline <strong> and asserts that Chat receives a scoped, reviewable draft
 * (document id, revision, excerpt) and that nothing is sent. The invalid cases
 * assert an explicit inline message and no Chat call at all.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3832_docs_improve_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}

function check(condition, label) {
  if (!condition) throw new Error(label);
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function translations(key, fallback, params) {
  let text = fallback || key;
  Object.keys(params || {}).forEach((name) => {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}

class FakeEvent {
  constructor(type, init) {
    this.type = type;
    this.bubbles = !!(init && init.bubbles);
    this.defaultPrevented = false;
    this._stopped = false;
  }
  preventDefault() { this.defaultPrevented = true; }
  stopPropagation() { this._stopped = true; }
}

/* A selection view over the article. Its default span starts inside the
 * <strong> so toString() crosses inline formatting, exactly like a real Range
 * over formatted text. A cross-paragraph case passes both containers and the
 * article as the common ancestor; a collapsed caret passes one container and
 * an empty string. */
function makeRange(common, startContainer, endContainer, text, collapsed) {
  return {
    commonAncestorContainer: common,
    startContainer,
    endContainer,
    collapsed: collapsed === true,
    cloneRange() { return makeRange(common, startContainer, endContainer, text, collapsed); },
    toString() { return text; }
  };
}

function boot(options) {
  const document = createDocument();
  const host = document.createElement("div");
  host.id = "docs-shell";
  document.body.appendChild(host);

  const content = document.createElement("div");
  content.id = "docs-content";
  host.appendChild(content);

  const article = document.createElement("article");
  article.className = "docs-doc-view";
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "d1";
  article.dataset.revision = "7";
  content.appendChild(article);

  const paragraph = document.createElement("p");
  const first = document.createTextNode("Alfa ");
  const strong = document.createElement("strong");
  const emphasis = document.createTextNode("42");
  strong.appendChild(emphasis);
  paragraph.appendChild(first);
  paragraph.appendChild(strong);
  article.appendChild(paragraph);

  const paragraph2 = document.createElement("p");
  const second = document.createTextNode("Beta 7");
  paragraph2.appendChild(second);
  article.appendChild(paragraph2);

  const button = document.createElement("button");
  button.id = "docsImproveBtn";
  button.type = "button";
  document.body.appendChild(button);

  const chatBody = document.createElement("div");
  chatBody.id = "window-body-chat";
  const input = document.createElement("textarea");
  input.id = "messageInput";
  input.value = "";
  input.setSelectionRange = function () {};
  chatBody.appendChild(input);
  document.body.appendChild(chatBody);

  const range = makeRange(
    options.crossParagraph ? article : paragraph,
    emphasis,
    options.crossParagraph ? second : emphasis,
    options.selectionText || "",
    options.collapsed
  );
  const selection = {
    rangeCount: options.empty ? 0 : 1,
    getRangeAt() { return range; },
    removeAllRanges() { this.rangeCount = 0; },
    addRange() { this.rangeCount = 1; }
  };

  const focusCalls = [];
  const timers = [];
  const sandbox = {
    console,
    document,
    Event: FakeEvent,
    gbT: translations,
    getSelection: () => selection,
    getActiveArticle: () => article,
    docsIsReadOnly: () => false,
    setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    GBToasts: { show() {} },
    APPS_REGISTRY: [{ id: "chat" }, { id: "docs" }],
    ChatState: { selectedMentions: [] },
    WindowManager: {
      openWindows: [{ id: "chat" }],
      focus(id) { focusCalls.push(id); },
      toggleMinimize() {},
      openDeepLink() {}
    }
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;

  const dispatched = [];
  const nativeDispatch = input.dispatchEvent.bind(input);
  input.dispatchEvent = function (event) {
    dispatched.push(event.type);
    return nativeDispatch(event);
  };

  vm.createContext(sandbox);
  vm.runInContext(readSuite("js/entity-chat.js"), sandbox, { filename: "entity-chat.js" });
  vm.runInContext(readSuite("docs/modules/93_style_nav.js"), sandbox, { filename: "93_style_nav.js" });

  const openCalls = [];
  const openResults = [];
  const realOpen = sandbox.GBEntityChat.open;
  sandbox.GBEntityChat.open = function (record) {
    openCalls.push(record);
    const result = realOpen.call(this, record);
    openResults.push(result);
    return result;
  };

  button.click();

  return { document, article, input, button, paragraph, paragraph2, second, emphasis,
    focusCalls, openCalls, openResults, dispatched };
}

function previewLabel(document) {
  const bar = document.getElementById("docs-style-preview-bar");
  if (!bar || bar.hidden) return "";
  const label = bar.querySelector(".docs-style-preview-label");
  return label ? label.textContent : "";
}

test("a valid selection across inline formatting opens Chat with a scoped draft", () => {
  const run = boot({ selectionText: "Alfa 42" });
  const context = "Document d1 · revision 7 · 7 characters: Alfa 42";

  check(run.openCalls.length === 1, "GBEntityChat.open must be called exactly once");
  check(run.openResults[0] === true, "open must return true for a valid selection");
  const call = run.openCalls[0];
  check(call.type === "app" && call.id === "docs",
    "open needs a valid top-level type/id pair, got " + call.type + "/" + call.id);
  check(call.noMention === true, "the docs handoff must not create a fake @app mention");
  check(call.context === context, "scoped context must carry id, revision and excerpt: " + call.context);
  check(call.question.indexOf("Improve the selected passage") === 0,
    "the instruction must be staged: " + call.question);
  check(run.focusCalls.indexOf("chat") !== -1, "Chat must take focus");

  check(run.input.value.indexOf("Improve the selected passage") === 0,
    "the composer must receive the instruction: " + run.input.value);
  check(run.input.value.indexOf("Context: " + context) !== -1,
    "the composer must receive the scoped context: " + run.input.value);
  check(run.input.value.indexOf("Alfa 42") !== -1, "the selected words must reach Chat");
  check(run.document.activeElement === run.input, "the composer caret must be ready for editing");
  check(run.dispatched.filter((type) => type === "input").length === 1,
    "staging must emit one input event: " + run.dispatched.join(","));
  check(run.dispatched.every((type) => type === "input" || type === "focus"),
    "no send event may be emitted: " + run.dispatched.join(","));
  check(run.dispatched.indexOf("send") === -1 && run.dispatched.indexOf("submit") === -1,
    "nothing may be sent from the handoff");
  check(run.document.querySelector("#messages") === null, "nothing may be rendered as a sent message");
  check(previewLabel(run.document) === "", "a valid selection must not show the empty-selection message");
});

test("an empty selection shows the explicit message and never opens Chat", () => {
  const run = boot({ empty: true, selectionText: "" });
  check(run.openCalls.length === 0, "Chat must not open without a selection");
  check(run.focusCalls.length === 0, "Chat must not take focus without a selection");
  check(previewLabel(run.document) === "Select a passage you want to improve first.",
    "the inline status must explain the missing selection: " + previewLabel(run.document));
  const bar = run.document.getElementById("docs-style-preview-bar");
  check(bar && bar.hidden === false, "the status bar must be visible");
  check(bar.querySelector(".docs-style-preview-actions").hidden === true,
    "the apply/cancel actions must stay hidden while prompting");
  check(run.input.value === "", "the composer must stay untouched");
});

test("a whitespace-only selection is treated as no selection", () => {
  const run = boot({ selectionText: "  \n\t  " });
  check(run.openCalls.length === 0, "whitespace must not count as a selection");
  check(run.focusCalls.length === 0, "Chat must not take focus for whitespace");
  check(previewLabel(run.document) === "Select a passage you want to improve first.",
    "the same explicit message must appear for whitespace");
  check(run.input.value === "", "the composer must stay untouched");
});

test("a selection spanning two paragraphs is rejected before Chat opens", () => {
  const run = boot({ selectionText: "Alfa 42Beta 7", crossParagraph: true });
  check(run.openCalls.length === 0, "two paragraphs must not become one draft");
  check(run.focusCalls.length === 0, "Chat must not take focus for a cross-paragraph range");
  check(previewLabel(run.document) ===
    "Select text inside one paragraph to improve it, then try again.",
    "the inline status must explain the single-paragraph rule: " + previewLabel(run.document));
  check(run.input.value === "", "the composer must stay untouched");
});

test("a collapsed caret is rejected even when it sits inside a paragraph", () => {
  const run = boot({ selectionText: "", collapsed: true });
  check(run.openCalls.length === 0, "a caret is not a selection");
  check(run.focusCalls.length === 0, "Chat must not take focus for a caret");
  check(previewLabel(run.document) === "Select a passage you want to improve first.",
    "the inline status must ask for a selection: " + previewLabel(run.document));
  check(run.input.value === "", "the composer must stay untouched");
});

console.log("issue #3832 docs improve handoff: " + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
