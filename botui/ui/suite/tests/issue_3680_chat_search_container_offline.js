"use strict";
/* #3680 — Chat conversation search in the stable title bar header, container
 * queries for a 360px app window, and jumpBack context preservation.
 * Run: node botui/ui/suite/tests/issue_3680_chat_search_container_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

(async function () {
  const headerSource = read("botui/ui/suite/chat/chat-conversation-header.js");
  assert(/chatConversationSearchInput/.test(headerSource), "header search input exists");
  assert(/chatConversationSearchResults/.test(headerSource), "header search results list exists");
  assert(/\/api\/chat\/history\/sessions\?limit=200/.test(headerSource), "search loads sessions");
  assert(/GBSidebarConvos\.openConversation/.test(headerSource), "result opens the conversation");
  assert(/chat-conversation-search-label/.test(headerSource), "search label localized");

  // Behavioral: search filters sessions and opens the clicked result.
  function El(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.id = "";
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
    this.isConnected = true;
    this.classList = { add() {}, remove() {}, toggle() {}, contains() { return false; } };
  }
  const doc = { _ids: {}, _listeners: {}, readyState: "complete", activeElement: null };
  Object.defineProperty(El.prototype, "id", {
    get() { return this._id || ""; },
    set(v) { this._id = String(v); doc._ids[this._id] = this; }
  });
  Object.defineProperty(El.prototype, "innerHTML", { get() { return this._html; }, set(v) { this._html = String(v); } });
  El.prototype.setAttribute = function (n, v) { this._attrs[n] = String(v); if (n === "id") this.id = v; };
  El.prototype.getAttribute = function (n) { return this._attrs[n] == null ? null : this._attrs[n]; };
  El.prototype.addEventListener = function (t, fn) { (this._listeners[t] = this._listeners[t] || []).push(fn); };
  El.prototype.appendChild = function (c) { c.parentNode = this; this.children.push(c); if (c.id) doc._ids[c.id] = c; return c; };
  El.prototype.insertBefore = function (c, anchor) { c.parentNode = this; this.children.unshift(c); if (c.id) doc._ids[c.id] = c; return c; };
  El.prototype.contains = function (n) { return n === this || this.children.indexOf(n) !== -1; };
  El.prototype.focus = function () { doc.activeElement = this; };
  El.prototype.blur = function () {};
  El.prototype.select = function () {};
  El.prototype.click = function () { (this._listeners.click || []).forEach(fn => fn({ target: this, stopPropagation() {}, preventDefault() {} })); };
  El.prototype.closest = function () { return null; };
  El.prototype.remove = function () {};
  El.prototype.querySelector = function () { return null; };
  El.prototype.querySelectorAll = function () { return []; };
  doc.createElement = (tag) => new El(tag);
  doc.getElementById = (id) => doc._ids[id] || null;
  doc.querySelector = () => null;
  doc.addEventListener = (t, fn) => { (doc._listeners[t] = doc._listeners[t] || []).push(fn); };
  doc.removeEventListener = () => {};
  doc.querySelectorAll = () => [];
  doc.body = new El("body");
  doc.head = new El("head");
  doc.documentElement = new El("html");

  const wrapper = doc.createElement("div"); wrapper.id = "chatContentWrapper";
  const header = doc.createElement("div"); header.id = "chatConversationHeader"; header.className = "gb-chat-conversation-header";
  const title = doc.createElement("input"); title.id = "chatConversationTitleInput";
  const menuWrap = doc.createElement("div");
  const menuBtn = doc.createElement("button"); menuBtn.id = "chatConversationMenuBtn";
  const menu = doc.createElement("div"); menu.id = "chatConversationMenu"; menu.hidden = true;
  const searchWrap = doc.createElement("div"); searchWrap.id = "chatConversationSearch";
  const searchBtn = doc.createElement("button"); searchBtn.id = "chatConversationSearchBtn";
  const searchInput = doc.createElement("input"); searchInput.id = "chatConversationSearchInput";
  const searchResults = doc.createElement("div"); searchResults.id = "chatConversationSearchResults"; searchResults.hidden = true;
  [wrapper, header, title, menuWrap, menuBtn, menu, searchWrap, searchBtn, searchInput, searchResults]
    .forEach(el => doc.body.appendChild(el));

  const opened = [];
  const win = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    setInterval: () => 1, clearInterval: () => {},
    document: doc,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    addEventListener: () => {},
    gbIdle: (fn) => fn(),
    gbT: (key, fallback, params) => {
      let text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(k => { text = text.split("{" + k + "}").join(String(params[k])); });
      return text;
    },
    ChatState: { currentSessionId: "s-current", currentBotName: "bot" },
    GBSidebarConvos: { openConversation: (id) => opened.push(id) },
    fetch: async (url) => {
      assert(/history\/sessions/.test(url), "search hits the sessions endpoint");
      return { ok: true, json: async () => ({ sessions: [
        { session_id: "s-1", title: "Budget review" },
        { session_id: "s-2", title: "Roadmap" },
        { session_id: "s-3", title: "Budget follow-up" }
      ] }) };
    }
  };
  win.window = win; win.globalThis = win;
  vm.createContext(win);
  vm.runInContext(headerSource, win, { filename: "chat-conversation-header.js" });
  assert(win.GBConversationHeaderSearch, "header search API exposed");
  searchInput.value = "budget";
  await win.GBConversationHeaderSearch.run();
  assert(searchResults.hidden === false && searchResults.getAttribute("data-state") === "ready",
    "search results rendered");
  assert(searchResults.children.length === 2, "only matching conversations shown");
  assert(searchResults.children[0].getAttribute("data-session-id") === "s-1", "first match carries session id");
  searchResults.children[1].click();
  assert(opened.length === 1 && opened[0] === "s-3", "clicking a result opens that conversation");

  // CSS follows the Chat app container, not only the viewport.
  const css = read("botui/ui/suite/chat/chat-narrow-container.css");
  const partial = read("botui/ui/suite/partials/chat.html");
  assert(/chat-narrow-container\.css/.test(partial), "compact container stylesheet is imported");
  assert(/container:\s*chat-app\s*\/\s*inline-size/.test(css), "Chat app is a named container");
  assert(/@container chat-app \(max-width: 480px\)/.test(css), "360px app width uses container query");
  assert(/@container chat-app[\s\S]*?\.gb-chat-conversation-header/.test(css), "header responds to container");
  assert(/@container chat-app[\s\S]*?footer/.test(css) && /@container chat-app[\s\S]*?form\.input-container/.test(css),
    "composer responds to container");
  assert(/@container chat-app[\s\S]*?gb-parity-model-dock/.test(css), "model dock responds to container");
  assert(/@container chat-app[\s\S]*?gb-chat-source-chip/.test(css), "source chip responds to container");
  assert(/@container chat-app[\s\S]*?gb-parity-workshop/.test(css), "workshop responds to container");

  // jumpBack with no return target keeps quote/source and typed draft intact.
  const askSource = read("botui/ui/suite/chat/chat-ask-about.js");
  function makeAskDoc() {
    const d = { _ids: {}, _listeners: {}, readyState: "complete", activeElement: null };
    function N(tag) {
      this.tagName = String(tag || "div").toUpperCase();
      this.id = ""; this.className = ""; this.dataset = {}; this.children = []; this.parentNode = null;
      this.value = ""; this.hidden = false; this.textContent = ""; this._html = ""; this._attrs = {};
      this._listeners = {}; this.isConnected = true;
      this.classList = { add() {}, remove() {}, toggle() {}, contains() { return false; } };
    }
    Object.defineProperty(N.prototype, "id", { get() { return this._id || ""; }, set(v) { this._id = String(v); d._ids[this._id] = this; } });
    Object.defineProperty(N.prototype, "innerHTML", { get() { return this._html; }, set(v) { this._html = String(v); } });
    N.prototype.setAttribute = function (n, v) { this._attrs[n] = String(v); if (n === "id") this.id = v; };
    N.prototype.getAttribute = function (n) { return this._attrs[n] == null ? null : this._attrs[n]; };
    N.prototype.addEventListener = function (t, fn) { (this._listeners[t] = this._listeners[t] || []).push(fn); };
    N.prototype.appendChild = function (c) { c.parentNode = this; this.children.push(c); if (c.id) d._ids[c.id] = c; return c; };
    N.prototype.insertBefore = function (c, a) { c.parentNode = this; this.children.unshift(c); if (c.id) d._ids[c.id] = c; return c; };
    N.prototype.removeChild = function (c) {};
    N.prototype.contains = function (n) { return n === this; };
    N.prototype.closest = function () { return null; };
    N.prototype.querySelector = function (sel) {
      if (!this._q) this._q = {};
      if (!this._q[sel]) {
        const el = new N("span");
        el.setAttribute("class", String(sel).replace(/^\./, ""));
        this._q[sel] = el;
      }
      return this._q[sel];
    };
    N.prototype.querySelectorAll = function () { return []; };
    N.prototype.focus = function () { d.activeElement = this; };
    N.prototype.select = function () {};
    N.prototype.remove = function () { this.isConnected = false; };
    d.createElement = (tag) => new N(tag);
    d.getElementById = (id) => d._ids[id] || null;
    d.querySelector = (sel) => sel === "#window-body-chat #messageInput" ? d._ids.messageInput : null;
    d.addEventListener = (t, fn) => { (d._listeners[t] = d._listeners[t] || []).push(fn); };
    d.removeEventListener = () => {};
    d.dispatchEvent = () => {};
    d.body = new N("body"); d.head = new N("head"); d.documentElement = new N("html");
    const root = new N("div"); root.id = "window-body-chat";
    const app = new N("div"); app.id = "chat-app";
    const form = new N("form"); form.id = "chatForm";
    const input = new N("textarea"); input.id = "messageInput"; input.value = "My draft should stay";
    root.appendChild(app); app.appendChild(form); form.appendChild(input);
    return { d, N, root, app, form, input };
  }
  const askDom = makeAskDoc();
  const askWin = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    document: askDom.d,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    setInterval: () => 1, clearInterval: () => {},
    addEventListener: () => {},
    dispatchEvent: () => {},
    gbT: (key, fallback, params) => fallback == null ? key : String(fallback),
    Event: function (name) { this.type = name; },
    CustomEvent: function (name, init) { this.type = name; this.detail = init && init.detail; }
  };
  askWin.window = askWin; askWin.globalThis = askWin;
  vm.createContext(askWin);
  vm.runInContext(askSource, askWin, { filename: "chat-ask-about.js" });
  askDom.root.dataset.gbChatAskReady = "1";
  askDom.root.dataset.gbChatSessionReady = "1";
  const about = askWin.GBChatAskAbout;
  about.acceptHandoff({ context: "Mail: Budget thread", question: "Draft a reply" });
  const beforeReview = about.review();
  const draftBefore = askDom.input.value;
  about.jumpBack();
  assert(askDom.input.value === draftBefore, "jumpBack without return target keeps the typed draft");
  const afterReview = about.review();
  assert(afterReview && afterReview.context === beforeReview.context && afterReview.question === beforeReview.question,
    "jumpBack without return target preserves quote context");

  console.log("issue 3680 chat search/container/jumpBack: PASS");
})();
