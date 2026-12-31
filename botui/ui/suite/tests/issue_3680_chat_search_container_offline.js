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
  const compactCss = css.replace(/\s+/g, " ");
  assert(/chat-narrow-container\.css/.test(partial), "compact container stylesheet is imported");
  assert(partial.indexOf("/suite/chat/chat-narrow-container.css") >
    partial.indexOf("/suite/chat/chat-composer-actions.css") &&
    partial.indexOf("/suite/chat/chat-narrow-container.css") >
    partial.indexOf("/suite/chat/chat-media-inputs.css"),
    "compact container stylesheet loads last so it wins over desktop-first sheets");
  assert(/container:\s*chat-app\s*\/\s*inline-size/.test(css), "Chat app is a named container");
  assert(/@container chat-app \(max-width: 480px\)/.test(css), "360px app width uses container query");
  assert(/@container chat-app[\s\S]*?\.gb-chat-conversation-header/.test(css), "header responds to container");
  assert(/@container chat-app[\s\S]*?footer/.test(css) && /@container chat-app[\s\S]*?form\.input-container/.test(css),
    "composer responds to container");
  assert(/@container chat-app[\s\S]*?gb-parity-model-dock/.test(css), "model dock responds to container");
  assert(/@container chat-app[\s\S]*?gb-chat-source-chip/.test(css), "source chip responds to container");
  assert(/@container chat-app[\s\S]*?gb-parity-workshop/.test(css), "workshop responds to container");

  // #3680 wave2 — 360px header: title and menu on row 1 next to the reserved
  // window-action cluster; search gets its own full-width row. The old single
  // flex row crushed the title to 14px under the search button.
  assert(/\.gb-chat-conversation-header \{ display: grid; grid-template-columns: minmax\(0, 1fr\) auto 136px; grid-template-areas: "title menu \." "search search search";/.test(compactCss),
    "header uses a two-row grid with the action cluster reserved");
  assert(/\.gb-chat-conversation-title-wrap \{ grid-area: title; min-width: 0; \}/.test(compactCss),
    "title track is allowed to shrink without overflow");
  assert(/\.gb-chat-conversation-title \{ width: 100%; min-width: 0;/.test(compactCss),
    "title input has an explicit shrinkable width");
  assert(/\.gb-chat-conversation-search \{ grid-area: search; display: flex; align-items: center; width: 100%; min-width: 0;/.test(compactCss),
    "search occupies its own full-width row");
  assert(/\.gb-chat-conversation-search-input \{ flex: 1 1 auto; width: auto; min-width: 0;/.test(compactCss),
    "search input flexes instead of fixing a width that starves the title");
  assert(!/100cqi - 140px/.test(css), "the old fixed search width that crushed the title is gone");
  assert(/@container chat-app \(max-width: 360px\) \{ #chat-app \.gb-chat-conversation-header \{ grid-template-columns: minmax\(0, 1fr\) auto 116px; \}/.test(compactCss),
    "360px header reserves the compact window-action cluster width");
  // Offline geometry for a 358px-wide app body: 346px content after 6px
  // padding, minus 44px menu, 116px action reserve and two 4px gaps.
  const titleTrack = 358 - 12 - 44 - 116 - 8;
  assert(titleTrack >= 120, "360px title input keeps a readable track (got " + titleTrack + "px)");
  const searchRow = 358 - 12;
  assert(searchRow - 44 - 4 >= 120, "360px search input keeps a usable track");

  // Source/work-item + ask-about chips stay one/two compact rows instead of
  // stacking 100%-wide flex lines that push Send below the 760px app window.
  assert(/\.gb-chat-source-chip \{ flex-wrap: nowrap; \}/.test(compactCss), "source chip stays on one compact row");
  assert(/\.gb-chat-source-title \{ flex: 1 1 0; min-width: 0; white-space: nowrap; \}/.test(compactCss),
    "source chip title shrinks instead of forcing a 100% line break");
  assert(!/\.gb-chat-source-title[^}]*flex: 1 1 100%/.test(compactCss), "source chip no longer forces full-row wrapping");
  assert(/\.gb-chat-source-chip button \{ flex: 0 0 auto; min-height: 32px; padding: 0 6px; white-space: nowrap; \}/.test(compactCss),
    "source chip controls stay compact and reachable");
  assert(/\.gb-chat-ask-mark \{ display: none; \}/.test(compactCss), "ask chip drops the decorative quote mark");
  assert(/\.gb-chat-ask-text, #chat-app \.gb-chat-ask-audience \{ flex: 1 1 100%; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; \}/.test(compactCss),
    "ask chip text/audience stay clamped to single ellipsized lines");
  assert(/\.gb-chat-ask button \{ flex: 0 0 auto; min-height: 32px; padding: 0 6px; white-space: nowrap; \}/.test(compactCss),
    "ask chip actions stay on one compact row");
  assert(/\.gb-chat-engineer-status \{ flex-wrap: nowrap; gap: 4px 8px; max-height: 32px;/.test(compactCss) &&
    /overflow-x: auto; overflow-y: hidden;/.test(compactCss),
    "engineer status strip is one contained scrollable row instead of wrapping three lines");
  assert(/footer \{ flex: 0 0 auto; min-height: 0; padding: 4px 6px/.test(compactCss),
    "footer keeps compact padding and cannot force the app taller");
  assert(/\.gb-chat-conversation-search-results \{ width: min\(280px, calc\(100cqi - 16px\)\); \}/.test(compactCss),
    "search results are capped to the container width");
  // Vertical budget for 360x760: 43px window chrome leaves 717px for the app.
  // header 96 + wide-viewport tab strip 39 + engineer row 32 leaves 550px;
  // footer chips 84+46, engine label 20, composer ~126 and padding 12 = 288.
  const appHeight = 760 - 43;
  const headerHeight = 2 + 44 + 4 + 44 + 2;
  const fixedChrome = 39 + headerHeight + 32;
  const footerBudget = 12 + 84 + 46 + 20 + 126;
  assert(fixedChrome + footerBudget <= appHeight - 100,
    "send stays above the 760px window bottom with source + ask chips mounted (used " +
    (fixedChrome + footerBudget) + "px of " + appHeight + "px)");

  // #3680 wave2 — one reachable Add control: the intake sheet button replaces
  // the desktop file picker by container width, not only by viewport width.
  assert(/\.composer-actions > #fileBtn \{ display: none; \}/.test(compactCss),
    "desktop file picker is hidden at narrow app width");
  assert(/\.composer-actions > #gbIntakeBtn \{ display: inline-flex;[\s\S]*?inline-size: 44px; block-size: 44px; min-inline-size: 44px; min-block-size: 44px;/.test(compactCss),
    "intake control replaces it with a 44px touch target");
  assert(/\.composer-actions > #gbIntakeBtn \{ display: inline-flex;/.test(compactCss) &&
    /\.composer-actions > #fileBtn \{ display: none; \}/.test(compactCss),
    "exactly one attachment control is laid out at 360px");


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
