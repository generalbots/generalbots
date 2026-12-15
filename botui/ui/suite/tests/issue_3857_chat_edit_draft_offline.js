#!/usr/bin/env node
"use strict";

/*
 * #3857 — "Edit" on a completed answer must not replace the unsent question
 * or its saved draft.
 *
 * The shipping message-action bar and the draft store are loaded in a VM with
 * the narrow mini_dom. The Edit action now opens a buffer on the message
 * itself, so this asserts:
 *   1. clicking Edit leaves #messageInput and gb-chat-draft:* untouched;
 *   2. Save replaces only the message text in place and restores focus;
 *   3. Undo brings the original message back;
 *   4. Escape discards the buffer and keeps the draft;
 *   5. the same holds with an empty composer and for a user message.
 *
 * Run: node botui/ui/suite/tests/issue_3857_chat_edit_draft_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const DRAFT_KEY = "gb-chat-draft:bot:default";

let passed = 0;
let failed = 0;
const failures = [];

function record(label, success, detail) {
  if (success) {
    passed += 1;
    console.log("PASS " + label);
  } else {
    failed += 1;
    failures.push(label + (detail ? " — " + detail : ""));
    console.error("FAIL " + label + (detail ? " — " + detail : ""));
  }
}

function step(label, fn) {
  try {
    fn();
    record(label, true);
  } catch (error) {
    record(label, false, error && (error.message || String(error)));
  }
}

function memoryStorage(seed) {
  const map = new Map(Object.entries(seed || {}));
  return {
    get length() { return map.size; },
    key(index) { return Array.from(map.keys())[index] || null; },
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
    clear() { map.clear(); },
  };
}

function buildMessage(doc, messages, sender, text) {
  const message = doc.createElement("div");
  message.className = "message " + sender;
  message.dataset.messageId = "msg-" + sender;
  message.dataset.originalContent = text;
  if (sender === "user") {
    message.innerHTML = '<div class="message-content user-message"><div class="gb-message-text">' +
      text + "</div></div>";
  } else {
    message.innerHTML = '<div class="message-content bot-message"><p>' + text + "</p></div>";
  }
  messages.appendChild(message);
  return message;
}

function makeSandbox(doc, storage) {
  const timers = [];
  const sandbox = {
    console,
    document: doc,
    localStorage: storage,
    sessionStorage: memoryStorage(),
    Event: function Event(type, init) {
      this.type = String(type);
      this.bubbles = !!(init && init.bubbles);
      this.defaultPrevented = false;
      this.preventDefault = function () { this.defaultPrevented = true; };
    },
    CustomEvent: function CustomEvent(type, init) {
      this.type = String(type);
      this.detail = init && init.detail;
    },
    setTimeout(fn, ms) {
      const id = timers.length + 1;
      timers.push({ id: id, fn: fn, ms: ms || 0 });
      return id;
    },
    clearTimeout(id) {
      const at = timers.findIndex((timer) => timer.id === id);
      if (at !== -1) timers.splice(at, 1);
    },
    setInterval() { return 0; },
    clearInterval() {},
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent() { return true; },
    gbT(key, fallback) { return String(fallback == null ? key : fallback); },
    gbLogError() {},
    ChatState: { currentSessionId: "", currentBotId: "default" },
    __timers: timers,
    __flush() {
      let ran = 0;
      while (timers.length && ran < 50) {
        const timer = timers.shift();
        ran += 1;
        if (typeof timer.fn === "function") timer.fn();
      }
      return ran;
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}

function load(sandbox, rel) {
  vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
}

function setup(sender, text, draft) {
  const doc = createDocument();
  const messages = doc.createElement("main");
  messages.id = "messages";
  doc.body.appendChild(messages);
  const input = doc.createElement("textarea");
  input.id = "messageInput";
  input.value = draft || "";
  doc.body.appendChild(input);
  const message = buildMessage(doc, messages, sender, text);
  const storage = memoryStorage(draft ? { [DRAFT_KEY]: draft } : {});
  const sandbox = makeSandbox(doc, storage);
  load(sandbox, "botui/ui/suite/chat/messages/50_message_a_helpers.js");
  load(sandbox, "botui/ui/suite/chat/messages/51_message_edit.js");
  load(sandbox, "botui/ui/suite/chat/chat-ask-drafts.js");
  sandbox.GBChatDrafts.save();
  sandbox.attachMessageActions(message, sender, text);
  return {
    doc, input, message, storage, sandbox,
    editBtn: message.querySelector(".message-action-edit"),
  };
}

function visibleText(message) {
  const el = message.querySelector(".gb-message-text");
  return el ? el.textContent : "";
}

/* ── Static wiring ───────────────────────────────────────────────────── */

step("the chat page loads the in-place editor module", () => {
  const html = read("botui/ui/suite/partials/chat.html");
  assert(html.includes("/suite/chat/messages/51_message_edit.js"), "script tag missing");
  assert(html.indexOf("50_message_a_helpers.js") < html.indexOf("51_message_edit.js"),
    "editor must load after the action bar helpers");
});

step("the editor strings exist in every locale catalogue", () => {
  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const keys = ["chat-edit-answer", "chat-edit-save", "chat-edit-cancel",
    "chat-edit-saved", "chat-edit-undo"];
  locales.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/ui-chat.ftl");
    keys.forEach((key) => {
      assert(catalog.indexOf(key + " =") !== -1, locale + " misses " + key);
    });
  });
});

step("the Edit action no longer writes to the composer", () => {
  const helper = read("botui/ui/suite/chat/messages/50_message_a_helpers.js");
  const start = helper.indexOf('makeBtn("edit"');
  const end = helper.indexOf('makeBtn("regenerate"');
  const block = helper.slice(start, end);
  assert(block.includes("GBChatMessageEdit.open"), "Edit must delegate to the editor");
  assert(!/input\.value\s*=/.test(block), "Edit must not assign #messageInput.value");
  assert(!/dispatchEvent\(new Event\("input"/.test(block), "Edit must not dispatch input");
});

/* ── Completed answer: combo keeps its draft ─────────────────────────── */

const bot = setup("bot", "Resumo.", "Rascunho 42");
const botHost = bot.message.querySelector(".message-content");

step("bot answer: clicking Edit keeps the typed question", () => {
  bot.editBtn.click();
  assert.strictEqual(bot.input.value, "Rascunho 42", "composer changed: " + bot.input.value);
});

step("bot answer: clicking Edit keeps the saved draft", () => {
  bot.sandbox.__flush();
  bot.sandbox.GBChatDrafts.save();
  assert.strictEqual(bot.storage.getItem(DRAFT_KEY), "Rascunho 42",
    "draft changed: " + bot.storage.getItem(DRAFT_KEY));
});

step("bot answer: Edit opens a local buffer with the original text", () => {
  const editor = bot.message.querySelector(".gb-message-editor-input");
  assert(editor, "missing .gb-message-editor-input");
  assert.strictEqual(editor.value, "Resumo.");
  assert.strictEqual(bot.doc.activeElement, editor, "editor should take focus");
  assert.strictEqual(botHost.hidden, true, "original answer should be hidden while editing");
  assert.strictEqual(bot.message.dataset.originalContent, "Resumo.");
});

step("bot answer: Save replaces only the message in place", () => {
  const editor = bot.message.querySelector(".gb-message-editor-input");
  editor.value = "Resumo revisado.";
  bot.message.querySelector(".gb-message-editor-save").click();
  assert.strictEqual(bot.message.dataset.originalContent, "Resumo revisado.");
  assert.strictEqual(visibleText(bot.message), "Resumo revisado.");
  assert.strictEqual(bot.message.querySelector(".gb-message-editor"), null, "editor should close");
  assert.strictEqual(botHost.hidden, false, "original host should be visible again");
  assert.strictEqual(bot.doc.activeElement, bot.editBtn, "focus should return to Edit");
});

step("bot answer: Save still keeps the typed question and draft", () => {
  assert.strictEqual(bot.input.value, "Rascunho 42");
  bot.sandbox.__flush();
  bot.sandbox.GBChatDrafts.save();
  assert.strictEqual(bot.storage.getItem(DRAFT_KEY), "Rascunho 42");
});

step("bot answer: the in-place edit offers Undo and restores the original", () => {
  const status = bot.message.querySelector(".gb-message-edit-status");
  assert(status, "missing edit status");
  assert.strictEqual(status.getAttribute("role"), "status");
  bot.message.querySelector(".gb-message-edit-undo").click();
  assert.strictEqual(bot.message.dataset.originalContent, "Resumo.");
  assert.strictEqual(bot.message.querySelector(".message-content p").textContent, "Resumo.");
  assert.strictEqual(bot.message.querySelector(".gb-edited-answer"), null);
  assert.strictEqual(bot.message.querySelector(".gb-message-edit-status"), null);
  assert.strictEqual(bot.input.value, "Rascunho 42");
  assert.strictEqual(bot.storage.getItem(DRAFT_KEY), "Rascunho 42");
});

step("bot answer: Escape discards the buffer and keeps the draft", () => {
  bot.editBtn.click();
  const editor = bot.message.querySelector(".gb-message-editor-input");
  editor.value = "Não salvar";
  let prevented = false;
  editor.dispatchEvent({
    type: "keydown",
    key: "Escape",
    preventDefault() { prevented = true; },
  });
  assert.strictEqual(prevented, true, "Escape should prevent the default");
  assert.strictEqual(bot.message.querySelector(".gb-message-editor"), null);
  assert.strictEqual(bot.message.dataset.originalContent, "Resumo.");
  assert.strictEqual(bot.message.querySelector(".message-content p").textContent, "Resumo.");
  assert.strictEqual(bot.input.value, "Rascunho 42");
  assert.strictEqual(bot.storage.getItem(DRAFT_KEY), "Rascunho 42");
  assert.strictEqual(bot.doc.activeElement, bot.editBtn);
});

/* ── Empty composer still edits in place ─────────────────────────────── */

step("empty composer: Edit does not pull the answer into the composer", () => {
  const empty = setup("bot", "Outra resposta.", "");
  empty.editBtn.click();
  assert.strictEqual(empty.input.value, "", "composer must stay empty");
  const editor = empty.message.querySelector(".gb-message-editor-input");
  assert(editor, "missing editor");
  assert.strictEqual(editor.value, "Outra resposta.");
  assert.strictEqual(empty.storage.getItem(DRAFT_KEY), null);
});

/* ── User message path ───────────────────────────────────────────────── */

step("user message: Edit updates only that message", () => {
  const user = setup("user", "Pergunta antiga", "Pergunta nova");
  user.editBtn.click();
  assert.strictEqual(user.input.value, "Pergunta nova");
  const editor = user.message.querySelector(".gb-message-editor-input");
  assert(editor, "missing editor");
  assert.strictEqual(editor.value, "Pergunta antiga");
  editor.value = "Pergunta editada";
  user.message.querySelector(".gb-message-editor-save").click();
  assert.strictEqual(visibleText(user.message), "Pergunta editada");
  assert.strictEqual(user.message.dataset.originalContent, "Pergunta editada");
  assert.strictEqual(user.input.value, "Pergunta nova");
  user.sandbox.GBChatDrafts.save();
  assert.strictEqual(user.storage.getItem(DRAFT_KEY), "Pergunta nova");
  assert.strictEqual(user.doc.activeElement, user.editBtn);
});

/* ── Runner ──────────────────────────────────────────────────────────── */

console.log("\n" + passed + " passed, " + failed + " failed");
if (failures.length) {
  console.error("\nFailures:\n- " + failures.join("\n- "));
  process.exit(1);
}
