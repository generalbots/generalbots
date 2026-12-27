"use strict";
/* #4343 — Ask about this change must preview and submit the same project,
 * branch and file identity, block stale drafts, keep snippet opt-out intact,
 * and surface retryable context/attachment failures. */
var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var ROOT = path.resolve(__dirname, "../../../..");
var SUITE = path.join(ROOT, "botui/ui/suite");
var passed = 0;
function check(condition, label) { assert.ok(condition, label); passed += 1; }

function parseFtl(locale, name) {
  var text = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, name + ".ftl"), "utf8");
  var entries = {};
  text.split(/\r?\n/).forEach(function (line) {
    if (!line || line.charAt(0) === "#" || line.charAt(0) === " ") return;
    var at = line.indexOf(" = ");
    if (at === -1) return;
    entries[line.slice(0, at).trim()] = line.slice(at + 3).trim();
  });
  return entries;
}

function translator(locale) {
  var strings = {};
  ["chat-ask", "entity-chat", "ui-chat", "common", "jira"].forEach(function (name) {
    try { Object.assign(strings, parseFtl(locale, name)); } catch (error) { /* optional file */ }
  });
  return function (key, fallback, params) {
    var text = Object.prototype.hasOwnProperty.call(strings, key) ? strings[key] : (fallback || key);
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  };
}

function makeDoc() {
  var doc = { _ids: {}, _listeners: {}, readyState: "complete", activeElement: null };
  function El(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.className = "";
    this.dataset = {};
    this.children = [];
    this.parentNode = null;
    this.value = "";
    this.hidden = false;
    this.textContent = "";
    this._html = "";
    this._attrs = {};
    this._listeners = {};
    this._q = {};
    this.style = {};
    this.isConnected = true;
    var self = this;
    this.classList = {
      add: function (name) { self.className = (self.className + " " + name).trim(); },
      remove: function (name) {
        self.className = (" " + self.className + " ").replace(" " + name + " ", " ").trim();
      },
      toggle: function (name, force) {
        if (force === false) this.remove(name); else this.add(name);
      },
      contains: function (name) { return (" " + self.className + " ").indexOf(" " + name + " ") >= 0; }
    };
  }
  Object.defineProperty(El.prototype, "id", {
    get: function () { return this._id || ""; },
    set: function (value) { this._id = String(value); doc._ids[this._id] = this; }
  });
  Object.defineProperty(El.prototype, "innerHTML", {
    get: function () { return this._html; },
    set: function (value) { this._html = String(value); }
  });
  El.prototype.setAttribute = function (name, value) {
    this._attrs[name] = String(value);
    if (name === "id") this.id = value;
  };
  El.prototype.getAttribute = function (name) {
    return Object.prototype.hasOwnProperty.call(this._attrs, name) ? this._attrs[name] : null;
  };
  El.prototype.addEventListener = function (type, fn) {
    this._listeners[type] = this._listeners[type] || [];
    this._listeners[type].push(fn);
  };
  El.prototype.removeEventListener = function () {};
  El.prototype.dispatchEvent = function (event) {
    var self = this;
    (this._listeners[event && event.type] || []).forEach(function (fn) { fn(event); });
    return !self._prevented;
  };
  El.prototype.click = function () {
    (this._listeners.click || []).forEach(function (fn) {
      fn({ target: this, preventDefault: function () {}, stopPropagation: function () {} });
    });
  };
  El.prototype.focus = function () { doc.activeElement = this; };
  El.prototype.appendChild = function (child) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id) doc._ids[child.id] = child;
    return child;
  };
  El.prototype.insertBefore = function (child) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id) doc._ids[child.id] = child;
    return child;
  };
  El.prototype.remove = function () { this.isConnected = false; };
  El.prototype.contains = function (node) { return node === this || this.children.indexOf(node) !== -1; };
  El.prototype.closest = function () { return null; };
  El.prototype.querySelector = function (selector) {
    if (!this._q[selector]) this._q[selector] = new El("div");
    return this._q[selector];
  };
  El.prototype.querySelectorAll = function () { return []; };
  doc.createElement = function (tag) { return new El(tag); };
  doc.getElementById = function (id) { return doc._ids[id] || null; };
  doc.querySelector = function (selector) {
    if (selector === "#window-body-chat #messageInput") return doc.getElementById("messageInput");
    return null;
  };
  doc.querySelectorAll = function () { return []; };
  doc.addEventListener = function (type, fn) {
    doc._listeners[type] = doc._listeners[type] || [];
    doc._listeners[type].push(fn);
  };
  doc.removeEventListener = function () {};
  doc.dispatchEvent = function (event) {
    (doc._listeners[event && event.type] || []).forEach(function (fn) { fn(event); });
  };
  doc.body = new El("body");
  doc.head = new El("head");
  doc.documentElement = new El("html");
  return { doc: doc, El: El };
}

function makeChat(locale) {
  var dom = makeDoc();
  var doc = dom.doc, El = dom.El;
  var root = new El("div"); root.id = "window-body-chat";
  var app = new El("div"); app.id = "chat-app";
  var form = new El("form"); form.id = "chatForm";
  var input = new El("textarea"); input.id = "messageInput";
  root.appendChild(app); app.appendChild(form); form.appendChild(input);
  doc.activeElement = input;
  var timers = [];
  var sent = [];
  var notices = [];
  var listeners = {};
  var win = {
    console: console, JSON: JSON, Object: Object, String: String, Date: Date, Math: Math, RegExp: RegExp,
    Promise: Promise, Array: Array, Error: Error, URLSearchParams: URLSearchParams,
    document: doc,
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
    setInterval: function () { return 1; },
    clearInterval: function () {},
    addEventListener: function (type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    dispatchEvent: function (event) {
      (listeners[event && event.type] || []).forEach(function (fn) { fn(event); });
    },
    location: { search: "", href: "https://example.test/suite/desktop.html" },
    gbT: translator(locale || "en"),
    Event: function (name) { this.type = name; },
    CustomEvent: function (name, init) { this.type = name; this.detail = init && init.detail; },
    WebSocket: { OPEN: 1 },
    ChatState: null,
    MessageType: { USER: "user" },
    currentProject: "Alpha",
    currentProjectId: "p-alpha",
    notify: function (message, kind, options) { notices.push({ message: message, kind: kind, options: options }); },
    setChatStatus: function () {},
    addMessage: function () {},
    hideMentionDropdown: function () {},
    finalizeStreaming: function () {},
    scrollToBottom: function () {},
    updateConnectionStatus: function () {},
    showThinkingIndicator: function () {},
    gbText: function (key, fallback) { return fallback || key; }
  };
  win.window = win;
  win.globalThis = win;
  win.ChatState = {
    currentBotId: "bot-1", currentUserId: "user-1", currentSessionId: "session-1",
    currentBotName: "Bot", clientId: "client-1", selectedMentions: [],
    ws: { readyState: 1, send: function (text) { sent.push(JSON.parse(text)); } },
    offlineQueue: [], activeSwitchers: []
  };
  vm.createContext(win);
  vm.runInContext(fs.readFileSync(path.join(SUITE, "chat/chat-ask-about.js"), "utf8"), win, { filename: "chat-ask-about.js" });
  root.dataset.gbChatSessionReady = "1";
  vm.runInContext(fs.readFileSync(path.join(SUITE, "chat/chat-send_context.js"), "utf8"), win, { filename: "chat-send_context.js" });
  vm.runInContext(fs.readFileSync(path.join(SUITE, "chat/chat-send_a.js"), "utf8"), win, { filename: "chat-send-a.js" });
  return { win: win, doc: doc, root: root, input: input, sent: sent, notices: notices, timers: timers };
}

function payload(context, question, entity, recheck) {
  return {
    context: context,
    question: question || "Explain the selected change and suggest a test.",
    projectId: entity.projectId, projectName: entity.projectName,
    branch: entity.branch, file: entity.file,
    entity: entity,
    recheck: recheck
  };
}

function sampleEntity() {
  return { type: "app", id: "vibe-p-alpha-main-index.html", name: "index.html",
    projectId: "p-alpha", projectName: "Alpha", branch: "main", file: "index.html" };
}

function sampleContext() {
  return "Project: Alpha (p-alpha) · Branch: main · File: index.html";
}

(function () {
  var chat = makeChat("en");
  var entity = sampleEntity();
  var live = { projectId: "p-alpha" };
  var accepted = chat.win.GBChatAskAbout.acceptHandoff(payload(sampleContext(),
    "Explain the selected change and suggest a test.", entity, function () {
      return live.projectId === "p-alpha" ? { allowed: true } :
        { allowed: false, message: "That project or file is no longer selected. Pick it again." };
    }));
  check(accepted === true, "ready Chat accepts the review handoff");
  var preview = chat.win.GBChatAskAbout.review();
  check(preview && preview.context === sampleContext(), "preview keeps the selected context");
  check(preview.projectId === "p-alpha" && preview.branch === "main" && preview.file === "index.html",
    "preview exposes explicit project, branch and file identity");
  check(chat.input.value.indexOf("Explain the selected change") !== -1, "question is seeded into the composer");
  chat.win.sendMessage();
  check(chat.sent.length === 1, "one outgoing message is sent");
  var content = chat.sent[0].content;
  check(content.indexOf(preview.context) !== -1, "submitted content contains the exact preview context");
  check(content.indexOf("p-alpha") !== -1 && content.indexOf("Alpha") !== -1 &&
    content.indexOf("main") !== -1 && content.indexOf("index.html") !== -1,
    "submitted content carries project, id, branch and file: " + content);
  check(content.indexOf("selected change:") === -1 && content.indexOf("-old") === -1,
    "snippet opt-out sends metadata only");
  check(content.indexOf("Explain the selected change") !== -1, "submitted content keeps the read-only question");
  check(chat.sent[0].project_context === undefined, "context question does not rebind the active project payload");
  check(chat.win.currentProject === "Alpha" && chat.win.currentProjectId === "p-alpha",
    "the original selected project stays unchanged");
  check(chat.win.GBChatAskAbout.review() === null, "sending clears the ask draft");

  accepted = chat.win.GBChatAskAbout.acceptHandoff(payload(sampleContext(), "", entity, function () {
    return live.projectId === "p-alpha" ? { allowed: true } :
      { allowed: false, message: "That project or file is no longer selected. Pick it again." };
  }));
  check(accepted === true, "second draft is accepted");
  live.projectId = "p-beta";
  chat.win.sendMessage();
  check(chat.sent.length === 1, "a stale draft is not sent after the project changes");
  check(chat.notices.some(function (note) {
    return note.kind === "error" && note.message.indexOf("no longer selected") !== -1;
  }), "stale send surfaces an error instead of guessing identity");
})();

(function () {
  var chat = makeChat("pt-BR");
  var entity = sampleEntity();
  var incomplete = payload("Projeto: Alpha (p-alpha)", "", entity);
  check(chat.win.GBChatAskAbout.acceptHandoff(incomplete) === true,
    "incomplete attachment is present in the draft");
  chat.win.sendMessage();
  check(chat.sent.length === 0, "incomplete context blocks a context-dependent request");
  var failure = chat.notices[chat.notices.length - 1];
  check(failure && failure.kind === "error" && failure.options &&
    typeof failure.options.retry === "function", "missing context surfaces a retryable failure");
  check(failure.message.indexOf("{ $") === -1, "localized failure has no raw variables: " + failure.message);
  var full = payload(sampleContext(), "", entity);
  chat.win.GBChatAskAbout.acceptHandoff(full);
  return failure.options.retry().then(function (ok) {
    check(ok === true && chat.sent.length === 1, "retry sends once the context is attached");
    check(chat.sent[0].content.indexOf("index.html") !== -1, "retried request carries the file identity");
  });
})().then(function () {
  var chat = makeChat("en");
  chat.root.className = "window-element-glass closing";
  check(chat.win.GBChatAskAbout.isReady() === false, "a closing Chat window is not ready for handoff");
  check(chat.win.GBChatAskAbout.acceptHandoff(payload(sampleContext(), "", sampleEntity())) === false,
    "handoff is refused while the old Chat window is closing");
  chat.root.className = "";
  check(chat.win.GBChatAskAbout.isReady() === true, "the live Chat window becomes ready again");
});

(function () {
  var notices = [];
  var win = {
    console: console, Object: Object, String: String, RegExp: RegExp,
    document: { addEventListener: function () {} },
    gbT: translator("pt-BR")
  };
  win.window = win; win.globalThis = win;
  win.GBToasts = { show: function (title, message, kind, options) {
    notices.push({ title: title, message: message, kind: kind, options: options });
  } };
  vm.createContext(win);
  ["01_state_mime.js", "02_links.js"].forEach(function (name) {
    vm.runInContext(fs.readFileSync(path.join(SUITE, "chat/modules/vm_attachments", name), "utf8"),
      win, { filename: name });
  });
  var retried = 0;
  var retry = function () { retried += 1; return Promise.resolve(true); };
  win.vmNotifyError(new Error("HTTP 401"), retry);
  check(notices.length === 1 && notices[0].kind === "error", "attachment failure raises an error toast");
  check(notices[0].message.indexOf("Falha no anexo: HTTP 401") !== -1 &&
    notices[0].message.indexOf("{ $") === -1, "Portuguese attachment failure is localized: " + notices[0].message);
  check(notices[0].options && typeof notices[0].options.retry === "function",
    "attachment failure toast offers Retry");
  check(typeof notices[0].options.retryLabel === "string" &&
    notices[0].options.retryLabel.length > 0, "retry label is localized");
  return Promise.resolve(notices[0].options.retry()).then(function (ok) {
    check(ok === true && retried === 1, "Retry re-invokes the failed attachment operation");
  });
})().then(function () {
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  locales.forEach(function (locale) {
    var strings = parseFtl(locale, "chat-ask");
    check(strings["chat-ask-attachment-failed"] &&
      strings["chat-ask-attachment-failed"].indexOf("{ $reason }") !== -1,
      locale + " chat-ask.ftl has attachment failure variable");
    check(strings["chat-ask-attachment-title"] && strings["chat-ask-context-incomplete"],
      locale + " chat-ask.ftl has attachment titles and context retry text");
  });
  check(fs.readFileSync(path.join(SUITE, "chat/chat-send_a.js"), "utf8")
    .indexOf("gbChatAskContextHasIdentity") !== -1,
    "send path validates the context attachment identity");
  check(fs.readFileSync(path.join(SUITE, "chat/modules/vm_attachments/06_hydrate.js"), "utf8")
    .indexOf("vmNotifyError(err, run)") !== -1,
    "hydrate failures pass a retry callback");
});

Promise.resolve().then(function () {
  return new Promise(function (resolve) { setTimeout(resolve, 0); });
}).then(function () {
  console.log("issue 4343 handoff/send/retry: PASS (" + passed + " checks)");
});
