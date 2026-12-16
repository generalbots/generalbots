#!/usr/bin/env node
"use strict";

/*
 * #3977 — a late transcript replaced the conversation under another
 * customer's header.
 *
 * Boots the shipped attendant modules in the real MiniNode DOM with controlled
 * message requests. Offline only: synthetic conversations, no browser, server,
 * database or cargo. No reply is ever posted.
 *
 * Run: node botui/ui/suite/tests/issue_3977_attendant_stale_transcript_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const SUITE = path.join(ROOT, "botui", "ui", "suite");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = ["attendant-retry", "attendant-no-messages", "attendant-server-error", "attendant-http-error"];

let passed = 0;
function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}
function src(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function t(key, fallback, params) {
  let text = fallback == null ? String(key) : String(fallback);
  Object.keys(params || {}).forEach((name) => {
    text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
  });
  return text;
}
async function flush() {
  for (let round = 0; round < 3; round += 1) {
    for (let i = 0; i < 24; i += 1) await Promise.resolve();
    await new Promise((resolve) => setImmediate(resolve));
  }
}
function mount(document, parent, tag, id) {
  const node = document.createElement(tag);
  if (id) node.setAttribute("id", id);
  parent.appendChild(node);
  return node;
}
function message(sender, content) {
  return { sender: sender, content: content, created_at: new Date().toISOString() };
}
function ok(payload) {
  return { ok: true, status: 200, text: () => Promise.resolve(JSON.stringify(payload)) };
}

function boot() {
  const document = createDocument();
  document.readyState = "loading";
  const body = document.body;
  const chat = mount(document, body, "div", "chatMessages");
  chat.setAttribute("role", "log");
  chat.setAttribute("aria-live", "polite");
  mount(document, body, "div", "noConversation");
  const activeChat = mount(document, body, "div", "activeChat");
  activeChat.style.display = "none";
  const header = mount(document, body, "div", "customerName");
  mount(document, body, "div", "customerAvatar");
  mount(document, body, "div", "customerChannel");
  mount(document, body, "div", "customerStatusText");
  const details = mount(document, body, "div", "customerDetails");
  details.hidden = true;
  mount(document, body, "div", "detailEmail");
  mount(document, body, "div", "detailPhone");
  mount(document, body, "div", "detailTags");
  mount(document, body, "div", "conversationHistory");
  mount(document, body, "div", "suggestedReplies");
  mount(document, body, "div", "sentimentValue");
  mount(document, body, "div", "intentValue");
  mount(document, body, "div", "summaryValue");
  mount(document, body, "div", "toastContainer");

  const pending = [];
  const posts = [];
  const calls = { drafts: [], drawer: [] };
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Date: Date,
    Math: Math,
    Array: Array,
    Object: Object,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    setInterval: () => 1,
    clearInterval: () => {},
    navigator: { onLine: true },
    location: { protocol: "http:", host: "localhost:3000" },
    gbT: t,
    gbFormatTime: (date) => String(date),
    gbFormatDate: (date) => String(date),
    gbLog: { debug: () => {} },
  };
  sandbox.window = sandbox;
  sandbox.window.addEventListener = () => {};
  sandbox.window.removeEventListener = () => {};
  sandbox.GBSession = {
    fetch: (url, init) => {
      if (init && init.method === "POST") {
        posts.push({ url: url, body: init.body });
        return Promise.resolve(ok({ success: true }));
      }
      return new Promise((resolve, reject) => {
        const entry = {
          url: url,
          done: false,
          resolve: (payload) => {
            entry.done = true;
            resolve(ok(payload));
          },
          reject: (error) => {
            entry.done = true;
            reject(error);
          },
        };
        pending.push(entry);
      });
    },
  };
  sandbox.GBAttendantDrafts = {
    swapThread: (id) => calls.drafts.push(String(id)),
  };
  sandbox.AttendantQueueToggle = (open) => {
    calls.drawer.push(open);
    sandbox.drawerOpen = open;
    return open;
  };
  vm.createContext(sandbox);
  ["attendant/attendant-state.js",
    "attendant/attendant-events/03_queue_render.js",
    "attendant/attendant-events/02_chat_transfer.js",
    "attendant/attendant-events/01_init_queue.js",
    "attendant/attendant-transfer.js"].forEach((file) => {
    vm.runInContext(src(file), sandbox, { filename: file });
  });
  vm.runInContext(
    'currentAttendantId = "agent-1"; currentAttendantStatus = "online"; attendantJoined = true;\n' +
    'attendants = [{ agent_id: "agent-1", name: "Ana" }];\n' +
    'conversations = [\n' +
    '  { session_id: "A", user_name: "Alpha", channel: "web", status: "assigned", assigned_to: "agent-1" },\n' +
    '  { session_id: "B", user_name: "Beta", channel: "web", status: "assigned", assigned_to: "agent-1" }\n' +
    '];',
    sandbox,
  );
  return {
    sandbox,
    document,
    chat,
    pending,
    posts,
    calls,
    select: (id) => vm.runInContext("selectConversation(" + JSON.stringify(id) + ")", sandbox),
    state: (expr) => vm.runInContext(expr, sandbox),
    requests: (id) => pending.filter((item) => !item.done && item.url.indexOf("/sessions/" + encodeURIComponent(id) + "/messages") !== -1),
  };
}

async function main() {
  // Existing copy only: every supported catalog carries the reused keys.
  LOCALES.forEach((locale) => {
    const ftl = read("botlib/locales/" + locale + "/ui-attendant.ftl");
    KEYS.forEach((key) => check(new RegExp("^" + key + " = .+", "m").test(ftl), locale + " missing " + key));
  });
  check(src("attendant/attendant-templates.js").indexOf('id="chatMessages" role="log" aria-live="polite"') !== -1,
    "the transcript is an accessible live log");
  const chatCode = src("attendant/attendant-events/02_chat_transfer.js");
  check(chatCode.indexOf("if (sessionId !== currentSessionId) return false;") !== -1,
    "a read for a non-selected session never starts");
  check((chatCode.match(/if \(!isCurrent\(\)\) return false;/g) || []).length >= 3,
    "the spinner, messages and error paths all re-check the read");
  const queueCode = src("attendant/attendant-events/01_init_queue.js");
  check((queueCode.match(/selectionIsCurrent\(selection\)/g) || []).length >= 4,
    "the selection chain checks the epoch before insights and drawer updates");
  check(src("attendant/attendant-queue-messages.css").indexOf(".chat-messages .transcript-state .action-btn") !== -1,
    "the transcript retry keeps a touch target style");

  const ctx = boot();
  const { document, chat, calls } = ctx;

  // A => B, with A's read finishing last.
  const aFirst = ctx.select("A");
  check(chat.querySelector(".loading-spinner") !== null, "A shows its own loading state");
  const bFirst = ctx.select("B");
  check(document.getElementById("customerName").textContent === "Beta", "B's header is applied immediately");
  check(calls.drafts.join(",") === "A,B", "only selection switches touch the composer drafts");
  ctx.requests("B")[0].resolve({ messages: [message("customer", "Beta")] });
  await flush();
  check(chat.textContent.indexOf("Beta") !== -1 && chat.querySelector(".loading-spinner") === null,
    "B renders its transcript and clears the loading state");
  ctx.requests("A")[0].resolve({ messages: [message("customer", "Alpha")] });
  await flush();
  await Promise.all([aFirst, bFirst]);
  check(chat.textContent.indexOf("Alpha") === -1, "a late A response never paints under B's header");
  check(chat.textContent.indexOf("Beta") !== -1 && document.getElementById("customerName").textContent === "Beta",
    "B keeps its messages, header and name");
  check(document.getElementById("customerAvatar").textContent === "B", "B keeps its avatar");
  check(calls.drafts.join(",") === "A,B", "the late A response never swaps a draft");

  // A => B => A: the first A response must not overwrite the reopened A.
  const a1 = ctx.select("A");
  const b2 = ctx.select("B");
  const a2 = ctx.select("A");
  const aReads = ctx.requests("A");
  check(aReads.length === 2, "reopening A starts a newer transcript read");
  aReads[1].resolve({ messages: [message("customer", "Alpha final")] });
  await flush();
  ctx.requests("B")[0].resolve({ messages: [message("customer", "Beta second")] });
  await flush();
  aReads[0].resolve({ messages: [message("customer", "Alpha stale")] });
  await flush();
  await Promise.all([a1, b2, a2]);
  check(chat.textContent.indexOf("Alpha final") !== -1 && chat.textContent.indexOf("Alpha stale") === -1,
    "A => B => A keeps the newest A transcript");
  check(document.getElementById("customerName").textContent === "Alpha", "A keeps its header after the round trip");

  // An older failure after a newer success cannot clear the pane.
  const failingA = ctx.select("A");
  const goodB = ctx.select("B");
  ctx.requests("B")[0].resolve({ messages: [message("customer", "Beta third")] });
  await flush();
  const staleError = new Error("messages unavailable");
  staleError.status = 503;
  ctx.requests("A")[0].reject(staleError);
  await flush();
  await Promise.all([failingA, goodB]);
  check(chat.textContent.indexOf("Beta third") !== -1 && chat.textContent.indexOf("messages unavailable") === -1,
    "a rejected older read never clears or replaces B");

  // A genuine B failure owns the error and its retry.
  const failingB = ctx.select("B");
  const bError = new Error("messages unavailable");
  bError.status = 503;
  ctx.requests("B")[0].reject(bError);
  await flush();
  await failingB;
  check(chat.textContent.indexOf("messages unavailable") !== -1, "a genuine B failure is shown in the pane");
  const retry = chat.querySelector("button");
  check(!!retry && retry.textContent === "Retry", "the B failure offers a retry for B");
  check(chat.querySelector(".transcript-state") && chat.querySelector(".transcript-state").getAttribute("role") === "alert",
    "the transcript error is announced as an alert");
  retry.click();
  ctx.requests("B")[0].resolve({ messages: [message("customer", "Beta recovered")] });
  await flush();
  check(chat.textContent.indexOf("Beta recovered") !== -1 && chat.textContent.indexOf("messages unavailable") === -1,
    "retry reloads B from the server");
  check(ctx.posts.length === 0, "no reply was sent during any transcript load");

  // A late response cannot close a reopened queue drawer or repaint insights.
  const slowA = ctx.select("A");
  const slowB = ctx.select("B");
  ctx.requests("B")[0].resolve({ messages: [message("customer", "Beta drawer")] });
  await flush();
  const drawerCalls = calls.drawer.length;
  check(document.getElementById("summaryValue").textContent.indexOf("Beta") !== -1,
    "B's insights belong to B");
  ctx.sandbox.drawerOpen = true; // the attendant reopens the queue drawer
  ctx.requests("A")[0].resolve({ messages: [message("customer", "Alpha drawer")] });
  await flush();
  await Promise.all([slowA, slowB]);
  check(calls.drawer.length === drawerCalls, "a stale chain never toggles the drawer again");
  check(ctx.sandbox.drawerOpen === true, "the reopened queue drawer stays open");
  check(document.getElementById("summaryValue").textContent.indexOf("Beta") !== -1,
    "a stale chain never overwrites B's insights");

  // Leaving the console invalidates the in-flight read.
  const afterClose = ctx.select("A");
  vm.runInContext("closeConversation()", ctx.sandbox);
  ctx.requests("A")[0].resolve({ messages: [message("customer", "Alpha after close")] });
  await flush();
  await afterClose;
  check(ctx.state("currentSessionId") === null, "closing the conversation clears the selection");
  check(chat.textContent.indexOf("Alpha after close") === -1, "a read finishing after close never paints");

  // A direct read for another session is refused before it touches the pane.
  const before = chat.textContent;
  const refused = await vm.runInContext("loadMessages('A')", ctx.sandbox);
  check(refused === false && chat.textContent === before, "a non-selected read leaves the current pane untouched");
  check(ctx.posts.length === 0, "the whole regression sent zero replies");

  console.log("issue_3977_attendant_stale_transcript: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
