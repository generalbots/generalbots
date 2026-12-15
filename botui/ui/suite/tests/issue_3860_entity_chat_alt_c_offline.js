#!/usr/bin/env node
"use strict";

/*
 * #3860 — the shared contextual-Chat shortcut must act on the panel the person
 * is working in, not on the first visible panel in DOM order.
 *
 * This runs the shipped botui/ui/suite/js/entity-chat.js against the narrow
 * offline mini_dom with several attached, visible panels. No server, browser,
 * network or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3860_entity_chat_alt_c_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SOURCE = fs.readFileSync(
  path.join(ROOT, "botui/ui/suite/js/entity-chat.js"), "utf8");

function makeEvent(type, init) {
  return {
    type,
    bubbles: !!(init && init.bubbles),
    altKey: !!(init && init.altKey),
    ctrlKey: !!(init && init.ctrlKey),
    metaKey: !!(init && init.metaKey),
    shiftKey: !!(init && init.shiftKey),
    key: (init && init.key) || "",
    defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this._stopped = true; }
  };
}

function build(order) {
  const doc = createDocument();
  // The shared mini_dom predates ParentNode.append; the shipped panel uses it.
  const createElement = doc.createElement.bind(doc);
  doc.createElement = (tag) => {
    const node = createElement(tag);
    node.append = (...items) => items.forEach((item) => node.appendChild(item));
    // MiniNode exposes a table-only `rows` getter; a textarea sets its own.
    if (String(tag).toLowerCase() === "textarea") {
      Object.defineProperty(node, "rows", {
        value: 0, writable: true, configurable: true, enumerable: true
      });
      node.setSelectionRange = (start, end) => {
        node.selectionStart = start;
        node.selectionEnd = end;
      };
    }
    return node;
  };
  const win = {
    gbT(key, fallback) { return fallback == null ? key : fallback; },
    ChatState: { selectedMentions: [] },
    APPS_REGISTRY: [{ id: "chat" }],
    GBToasts: { show() {} },
    WindowManager: {
      openWindows: [{ id: "chat" }],
      focus() {},
      openDeepLink() {},
      toggleMinimize() {}
    },
    Event: function Event(type, init) { return makeEvent(type, init); },
    CustomEvent: function CustomEvent(type, init) {
      const event = makeEvent(type, init);
      event.detail = init && init.detail;
      return event;
    }
  };
  win.window = win;
  win.document = doc;

  const sandbox = {
    window: win,
    document: doc,
    console,
    setTimeout() { return 0; },
    clearTimeout() {},
    Event: win.Event,
    CustomEvent: win.CustomEvent
  };
  vm.createContext(sandbox);
  vm.runInContext(SOURCE, sandbox, { filename: "entity-chat.js" });

  const chat = doc.createElement("section");
  chat.id = "window-body-chat";
  const input = doc.createElement("textarea");
  input.id = "messageInput";
  chat.appendChild(input);
  doc.body.appendChild(chat);

  const labels = { a: "Docs", b: "Slides" };
  const panels = {};
  const handles = {};
  (order || ["a", "b"]).forEach((id) => {
    const section = doc.createElement("section");
    section.id = id;
    section.offsetParent = doc.body;
    doc.body.appendChild(section);
    handles[id] = win.GBEntityChat.attach(section, {
      entity: { type: "app", id: labels[id].toLowerCase(), name: labels[id] },
      context: labels[id] + " selection",
      question: "Question " + labels[id]
    });
    section.offsetParent = doc.body;
    section.querySelector(".gb-entity-ask").offsetParent = doc.body;
    panels[id] = section;
  });

  return {
    doc, win, chat, input, panels,
    handles,
    question(id) { return panels[id].querySelector(".gb-entity-question"); },
    ask(id) { return panels[id].querySelector(".gb-entity-ask"); },
    status(id) { return panels[id].querySelector(".gb-entity-chat-status"); },
    press() {
      const event = makeEvent("keydown", {
        altKey: true, key: "c", bubbles: true
      });
      doc.dispatchEvent(event);
      return event;
    },
    point() { doc.activeElement = null; }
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

// 1. Focused panel B wins even though panel A comes first in DOM order.
check("Alt+C drafts the focused panel's question, not the first visible one", () => {
  const fx = build(["a", "b"]);
  fx.question("b").focus();
  assert.strictEqual(fx.doc.activeElement.value, "Question Slides");
  const event = fx.press();
  assert.strictEqual(event.defaultPrevented, true, "the shortcut is claimed");
  assert.ok(fx.input.value.indexOf("@app:Slides Question Slides") !== -1,
    "the focused panel's question reaches Chat");
  assert.ok(fx.input.value.indexOf("@app:Docs") === -1,
    "the first panel's question is not used");
  assert.ok(fx.input.value.indexOf("Context: Slides selection") !== -1);
  assert.ok(fx.input.value.indexOf("Context: Docs selection") === -1);
});

// 2. Opposite DOM/visual order: focused panel A must still win.
check("the result follows focus, not DOM order", () => {
  const fx = build(["b", "a"]);
  fx.question("a").focus();
  fx.press();
  assert.ok(fx.input.value.indexOf("@app:Docs Question Docs") !== -1);
  assert.ok(fx.input.value.indexOf("@app:Slides") === -1);
  assert.ok(fx.input.value.indexOf("Context: Docs selection") !== -1);
});

// 3. The owning panel's status is the only one that reports success.
check("success is announced only in the owning panel", () => {
  const fx = build(["a", "b"]);
  fx.question("b").focus();
  fx.press();
  assert.ok(/draft/i.test(fx.status("b").textContent),
    "the focused panel reports the handoff");
  assert.strictEqual(fx.status("a").textContent, "",
    "the first panel stays untouched");
});

// 4. No focus: fall back to the last panel that received focus.
check("Alt+C falls back to the last-focused panel", () => {
  const fx = build(["a", "b"]);
  fx.question("b").focus();
  fx.doc.body.focus();
  assert.strictEqual(fx.doc.activeElement, fx.doc.body);
  fx.press();
  assert.ok(fx.input.value.indexOf("@app:Slides Question Slides") !== -1,
    "the last-focused panel is reused");
  assert.ok(fx.input.value.indexOf("@app:Docs") === -1);
});

// 5. No focus and no history: fall back to the first visible panel.
check("Alt+C falls back to the first visible panel", () => {
  const fx = build(["a", "b"]);
  fx.point();
  fx.press();
  assert.ok(fx.input.value.indexOf("@app:Docs Question Docs") !== -1,
    "the first visible panel is the last resort");
  assert.ok(fx.input.value.indexOf("@app:Slides") === -1);
});

// 6. A hidden panel is never chosen by the fallback.
check("Alt+C skips a hidden panel", () => {
  const fx = build(["a", "b"]);
  fx.panels.a.offsetParent = null;
  fx.ask("a").offsetParent = null;
  fx.point();
  fx.press();
  assert.ok(fx.input.value.indexOf("@app:Slides Question Slides") !== -1,
    "the visible panel is used");
  assert.ok(fx.input.value.indexOf("@app:Docs") === -1,
    "the hidden panel is skipped");
});

// 7. A disabled owning action must not fall through to another panel.
check("Alt+C never falls through from a disabled panel", () => {
  const fx = build(["a", "b"]);
  fx.panels.b.querySelector(".gb-entity-chip-remove").click();
  assert.strictEqual(fx.ask("b").disabled, true, "B's action is disabled");
  fx.question("b").focus();
  fx.press();
  assert.strictEqual(fx.input.value, "", "nothing was handed to Chat");
  assert.strictEqual(fx.status("a").textContent, "",
    "the unrelated panel was not used");
  assert.ok(/removed/i.test(fx.status("b").textContent),
    "B explains its own state");
});

// 8. Another editor keeps its Alt+C; the shared panels stay quiet.
check("Alt+C does not hijack an unrelated editor", () => {
  const fx = build(["a", "b"]);
  const editor = fx.doc.createElement("textarea");
  editor.id = "other-editor";
  fx.doc.body.appendChild(editor);
  editor.focus();
  const event = fx.press();
  assert.strictEqual(event.defaultPrevented, false, "the shortcut is not claimed");
  assert.strictEqual(fx.input.value, "");
  assert.strictEqual(fx.status("a").textContent, "");
  assert.strictEqual(fx.status("b").textContent, "");
});

// 9. Alt+C and the panel's own button produce the same draft.
check("Alt+C matches the focused panel's direct action", () => {
  const shortcut = build(["a", "b"]);
  shortcut.question("b").focus();
  shortcut.press();
  const viaKey = shortcut.input.value;

  const direct = build(["a", "b"]);
  direct.ask("b").click();
  assert.strictEqual(viaKey, direct.input.value,
    "the shortcut and the button hand over the same draft");
  assert.ok(viaKey.indexOf("Intro") === -1, "no stray draft is introduced");
});

// 10. The preceding chat draft is preserved rather than replaced.
check("Alt+C keeps the existing Chat draft", () => {
  const fx = build(["a", "b"]);
  fx.input.value = "Intro chat";
  fx.question("b").focus();
  fx.press();
  assert.ok(fx.input.value.indexOf("Intro chat") !== -1, "the prior draft remains");
  assert.ok(fx.input.value.indexOf("Question Slides") !== -1);
  assert.ok(fx.input.value.indexOf("Question Docs") === -1);
});

console.log("\nissue_3860_entity_chat_alt_c_offline: " +
  passed + " passed, " + failed + " failed");
if (failed) process.exit(1);
