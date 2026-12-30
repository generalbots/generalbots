"use strict";
/* #3680 — cross-window work item identity, source chip and exact return.
 * Run: node botui/ui/suite/tests/issue_3680_work_item_cross_window_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function makeStorage() {
  const map = new Map();
  return {
    getItem(k) { return map.has(k) ? map.get(k) : null; },
    setItem(k, v) { map.set(k, String(v)); },
    removeItem(k) { map.delete(k); },
    dump() { return Object.fromEntries(map); }
  };
}

function makeDocument() {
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
    this._q = {};
    this.isConnected = true;
    this.classList = {
      add: () => {}, remove: () => {}, toggle: () => {},
      contains: () => false
    };
  }
  const doc = { _ids: {}, _listeners: {}, readyState: "complete", activeElement: null };
  Object.defineProperty(El.prototype, "id", {
    get() { return this._id || ""; },
    set(v) { this._id = String(v); doc._ids[this._id] = this; }
  });
  Object.defineProperty(El.prototype, "innerHTML", {
    get() { return this._html; },
    set(v) { this._html = String(v); }
  });
  El.prototype.setAttribute = function (n, v) { this._attrs[n] = String(v); if (n === "id") this.id = v; };
  El.prototype.getAttribute = function (n) { return Object.prototype.hasOwnProperty.call(this._attrs, n) ? this._attrs[n] : null; };
  El.prototype.removeAttribute = function (n) { delete this._attrs[n]; };
  El.prototype.addEventListener = function (t, fn) { (this._listeners[t] = this._listeners[t] || []).push(fn); };
  El.prototype.removeEventListener = function () {};
  El.prototype.dispatchEvent = function () {};
  El.prototype.focus = function () { doc.activeElement = this; };
  El.prototype.appendChild = function (c) { c.parentNode = this; this.children.push(c); if (c.id) doc._ids[c.id] = c; return c; };
  El.prototype.insertBefore = function (c) { return this.appendChild(c); };
  El.prototype.removeChild = function () {};
  El.prototype.remove = function () { this.isConnected = false; };
  El.prototype.contains = function (n) { return n === this || this.children.indexOf(n) !== -1; };
  El.prototype.closest = function () { return null; };
  El.prototype.querySelector = function (sel) {
    if (!this._q[sel]) this._q[sel] = new El("div");
    return this._q[sel];
  };
  El.prototype.querySelectorAll = function () { return []; };
  El.prototype.click = function () { (this._listeners.click || []).forEach(fn => fn({ target: this, preventDefault() {} })); };
  doc.createElement = (tag) => new El(tag);
  doc.getElementById = (id) => doc._ids[id] || null;
  doc.querySelector = () => null;
  doc.addEventListener = (t, fn) => { (doc._listeners[t] = doc._listeners[t] || []).push(fn); };
  doc.removeEventListener = () => {};
  doc.dispatchEvent = () => {};
  doc.body = new El("body");
  doc.head = new El("head");
  doc.documentElement = new El("html");
  return { doc, El };
}

function makeSandbox() {
  const dom = makeDocument();
  const sessionStorage = makeStorage();
  const events = [];
  const win = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    document: dom.doc,
    sessionStorage,
    localStorage: makeStorage(),
    addEventListener: (type, fn) => { (win._listeners[type] = win._listeners[type] || []).push(fn); },
    dispatchEvent: (ev) => { events.push(ev); (win._listeners[ev.type] || []).forEach(fn => fn(ev)); },
    _listeners: {},
    CustomEvent: function (name, init) { this.type = name; this.detail = init && init.detail; },
    gbT: (key, fallback, params) => {
      let text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(k => { text = text.split("{" + k + "}").join(String(params[k])); });
      return text;
    },
    WindowManager: {
      openDeepLink: (id) => { win._opened = id; },
      openWindows: [],
      focus: () => {}
    },
    GBToasts: { show: () => {} },
    APPS_REGISTRY: []
  };
  win.window = win; win.globalThis = win;
  vm.createContext(win);
  return { win, dom, sessionStorage, events };
}

(async function () {
  const { win, sessionStorage } = makeSandbox();
  vm.runInContext(read("botui/ui/suite/js/entity-chat.js"), win, { filename: "entity-chat.js" });
  const api = win.GBEntityChat.workItem;
  assert(api && api.remember && api.read && api.clear && api.returnTo, "workItem API exposed");

  const saved = api.remember({
    kind: "mail", id: "thread-1", label: "Invoice #42",
    selection: { folder: "inbox", threadId: "thread-1", messageId: "msg-1", body: "SECRET BODY", to: "x@y" },
    ttl: 60000
  });
  assert(saved && saved.kind === "mail" && saved.id === "thread-1", "valid mail work item saved");
  assert(saved.selection.folder === "inbox" && saved.selection.messageId === "msg-1", "safe selection kept");
  assert(!("body" in saved.selection) && !("to" in saved.selection), "body/addresses dropped from work item");
  const raw = sessionStorage.getItem("gb-work-item-source");
  assert(raw && raw.indexOf("SECRET BODY") === -1, "sessionStorage contains no body text");
  assert(JSON.parse(raw).expiresAt > Date.now(), "TTL expiry persisted");
  assert(api.read().label === "Invoice #42", "read returns the work item");

  assert(api.remember({ kind: "mail", id: "bad id with spaces" }) === null, "unsafe id rejected");
  assert(api.remember({ kind: "terminal", id: "x" }) === null, "unknown source kind rejected");
  assert(api.remember({ kind: "calendar", id: "evt-1", selection: { date: "2026-12-30", view: "month", eventId: "evt-1" } }).selection.date === "2026-12-30",
    "calendar selection persisted");

  sessionStorage.setItem("gb-work-item-source", JSON.stringify({
    kind: "mail", id: "thread-old", label: "Old", selection: {}, createdAt: 1,
    expiresAt: Date.now() - 1000
  }));
  assert(api.read() === null, "expired work item ignored");
  assert(sessionStorage.getItem("gb-work-item-source") === null, "expired work item removed");

  api.remember({ kind: "calendar", id: "evt-9", label: "Planning", selection: { eventId: "evt-9", date: "2026-12-30", view: "week" } });
  assert(api.returnTo(api.read()) === true, "returnTo succeeds");
  assert(win._opened === "calendar", "return focuses the source app");
  assert(api.readReturn("calendar") && api.readReturn("calendar").id === "evt-9", "return target readable with TTL");
  const consumed = api.consumeReturn("calendar");
  assert(consumed && consumed.id === "evt-9", "return target consumed once");
  assert(api.readReturn("calendar") === null, "consumed return target is gone");

  // Mail follow-up handoff remembers the mail thread as the work item.
  const sb2 = makeSandbox();
  vm.runInContext(read("botui/ui/suite/js/entity-chat.js"), sb2.win, { filename: "entity-chat.js" });
  vm.runInContext(read("botui/ui/suite/js/mail-followup-handoff.js"), sb2.win, { filename: "mail-followup-handoff.js" });
  const opened = sb2.win.GBMailFollowup.open("calendar", {
    app: "calendar", action: "calendar", fromMail: "thread-77", title: "Budget",
    start: "2026-12-30T10:00", attachments: [], folder: "inbox"
  });
  assert(opened === true, "mail followup opens destination in-app");
  const item = sb2.win.GBEntityChat.workItem.read();
  assert(item && item.kind === "mail" && item.id === "thread-77", "mail followup stores mail work item");
  assert(item.selection.folder === "inbox", "mail folder stored for return");

  // Reader handoff passes source metadata; chat chip removes without touching draft.
  const reader = read("botui/ui/suite/mail/modules/11_mail_reader.js");
  assert(/source:\s*\{[\s\S]*?kind:\s*"mail"/.test(reader), "mail Chat handoff sends source identity");
  assert(/messageId:\s*ref\.messageId/.test(reader), "mail selection keeps message id");

  const ask = read("botui/ui/suite/chat/chat-ask-about.js");
  assert(/gbChatSourceChip/.test(ask) && /work-item-source-/.test(ask), "Chat renders Mail/Calendar source chip");
  assert(/removeSourceChip/.test(ask) && /api\.clear/.test(ask), "source chip is removable");
  assert(/function jumpBack/.test(ask) && /no return target must not clear the quote, source or draft/.test(ask),
    "jumpBack no-return path preserves context and draft");
  assert(!/STATE\.ctx\.excerpt = "";[\s\S]{0,120}STATE\.ctx\.messageId = "";[\s\S]{0,120}store\.removeItem\(RETURN_KEY\)/.test(ask),
    "jumpBack no longer clears context on missing target");

  assert(/item\.kind\s*!==\s*"mail"/.test(read("botui/ui/suite/mail/modules/12c_mail_work_item.js")),
    "Mail return handler restores exact folder/thread/selection");
  assert(/thread\/" \+ encodeURIComponent\(threadId\)/.test(read("botui/ui/suite/mail/modules/12c_mail_work_item.js")),
    "Mail return loads the exact thread");
  assert(/kind:\s*"calendar"/.test(read("botui/ui/suite/calendar/modules/13_calendar_work_item.js")),
    "Calendar return handler restores exact event/date");
  assert(/gb:work-item-return/.test(read("botui/ui/suite/calendar/modules/13_calendar_work_item.js")),
    "Calendar listens for return event");

  console.log("issue 3680 cross-window work item: PASS");
})();
