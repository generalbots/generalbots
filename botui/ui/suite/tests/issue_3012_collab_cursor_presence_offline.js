"use strict";
/* #3012 / #3050 / #3055 / #3716 — shared realtime cursor/presence contracts. */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;

function timers() {
  var queue = [];
  return {
    setTimeout: function (fn, ms) { queue.push({ fn: fn, ms: ms }); return queue.length; },
    clearTimeout: function (id) { if (queue[id - 1]) queue[id - 1].cancelled = true; },
    setInterval: function (fn, ms) { queue.push({ fn: fn, ms: ms }); return queue.length; },
    clearInterval: function (id) { if (queue[id - 1]) queue[id - 1].cancelled = true; },
    flush: function () {
      var list = queue.splice(0);
      list.forEach(function (item) { if (!item.cancelled) item.fn(); });
    }
  };
}

function fakeClock() {
  var now = 1700000000000;
  var nextId = 1;
  var tasks = new Map();
  function schedule(fn, ms, repeat) {
    var id = nextId++;
    var delay = Math.max(0, Number(ms) || 0);
    tasks.set(id, { id: id, fn: fn, at: now + delay, every: repeat ? Math.max(1, delay) : 0 });
    return id;
  }
  function FakeDate() { return new Date(now); }
  FakeDate.now = function () { return now; };
  FakeDate.parse = Date.parse;
  FakeDate.UTC = Date.UTC;
  return {
    Date: FakeDate,
    setTimeout: function (fn, ms) { return schedule(fn, ms, false); },
    clearTimeout: function (id) { tasks.delete(id); },
    setInterval: function (fn, ms) { return schedule(fn, ms, true); },
    clearInterval: function (id) { tasks.delete(id); },
    now: function () { return now; },
    pending: function () { return tasks.size; },
    intervalCount: function () {
      var count = 0;
      tasks.forEach(function (task) { if (task.every) count += 1; });
      return count;
    },
    advance: function (ms) {
      var target = now + ms;
      var guard = 0;
      while (guard++ < 20000) {
        var due = null;
        tasks.forEach(function (task) {
          if (task.at > target) return;
          if (!due || task.at < due.at || (task.at === due.at && task.id < due.id)) due = task;
        });
        if (!due) break;
        now = due.at;
        if (due.every) {
          due.at = now + due.every;
          due.fn();
        } else {
          tasks.delete(due.id);
          due.fn();
        }
      }
      now = target;
    }
  };
}

function gbT(key, fallback, params) {
  var map = { "collab-typing-one": "{name} digitando…" };
  var text = map[key] || fallback || key;
  Object.keys(params || {}).forEach(function (name) {
    text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
  });
  return text;
}

function newWin(doc, opts) {
  opts = opts || {};
  var clock = opts.timers || timers();
  var storage = {
    _v: { "gb-user-data": JSON.stringify({ id: "u1", name: "Alice", color: "#FF6B6B" }) },
    getItem: function (k) { return this._v[k] === undefined ? null : this._v[k]; },
    setItem: function (k, v) { this._v[k] = String(v); },
    removeItem: function (k) { delete this._v[k]; }
  };
  var win = {
    document: doc, location: { protocol: "http:", host: "suite.test" }, Date: opts.Date || Date,
    localStorage: storage, sessionStorage: storage,
    setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout,
    setInterval: clock.setInterval, clearInterval: clock.clearInterval,
    addEventListener: function () {}, innerHeight: 800, innerWidth: 1200,
    gbT: opts.gbT || gbT, _clock: clock
  };
  win.window = win;
  return win;
}

function load(win, doc, rel, extras) {
  var names = ["window", "document", "localStorage", "sessionStorage", "setTimeout", "clearTimeout",
    "setInterval", "clearInterval", "Date", "requestAnimationFrame", "NodeFilter", "WebSocket"].concat((extras || {}).names || []);
  var values = [win, doc, win.localStorage, win.sessionStorage, win.setTimeout, win.clearTimeout,
    win.setInterval, win.clearInterval, win.Date,
    function (fn) { fn(); }, { SHOW_TEXT: 4 }, win.WebSocket].concat((extras || {}).values || []);
  return new Function(names.join(","), h.src(rel) + "\nreturn typeof initCollab === 'function' ? { initCollab: initCollab } : null;")
    .apply(null, values);
}

test("collab.js coalesces cursor and selection bursts and preserves edits", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  var sockets = [];
  win.WebSocket = function (url) {
    this.url = url; this.readyState = 0; this.sent = []; this.listeners = {};
    var self = this;
    this.addEventListener = function (t, fn) { (self.listeners[t] = self.listeners[t] || []).push(fn); };
    this.send = function (data) { self.sent.push(JSON.parse(data)); };
    this.close = function () { self.readyState = 3; };
    sockets.push(this);
  };
  load(win, doc, "js/collab-socket.js");
  load(win, doc, "js/collab.js");
  var gb = win.GBCollab;
  var resyncs = [];
  gb.connect({ app: "docs", docId: "doc-1", url: "ws://suite.test/ws/docs/doc-1", onResync: function (info) { resyncs.push(info); } });
  var ws = sockets[0];
  ws.readyState = 1;
  (ws.listeners.open || []).forEach(function (fn) { fn(); });
  assert(ws.sent.length === 1 && ws.sent[0].msg_type === "hello", "hello is sent on open");
  for (var i = 1; i <= 12; i += 1) gb.sendCursor(i);
  gb.sendSelection(2, 5);
  gb.sendSelection(3, 9);
  assert(ws.sent.length === 1, "ephemeral bursts are not sent synchronously");
  assert(gb._ephemeral.size() === 2, "one pending frame per ephemeral kind");
  gb.sendEdit({ position: 1, content: "x", length: 1, removeLength: 0 });
  assert(ws.sent.length === 2 && ws.sent[1].msg_type === "edit", "edits are never coalesced behind cursors");
  gb._ephemeral.flush();
  var cursors = ws.sent.filter(function (m) { return m.msg_type === "cursor"; });
  var selections = ws.sent.filter(function (m) { return m.msg_type === "selection"; });
  assert(cursors.length === 1 && cursors[0].position === 12, "only the newest cursor survives");
  assert(selections.length === 1 && JSON.parse(selections[0].content).start === 3, "only the newest selection survives");
  ws.readyState = 1;
  (ws.listeners.message || []).forEach(function (fn) {
    fn({ data: JSON.stringify({ msg_type: "resync", content: JSON.stringify({ reason: "lagged", skipped: 7 }) }) });
  });
  assert(resyncs.length === 1 && resyncs[0].skipped === 7 && gb.getResyncState().reason === "lagged",
    "resync frame reaches explicit state and callback");
  gb.sendCursor(1);
  gb.disconnect();
  assert(!gb.isConnected(), "disconnect resets the local connected flag immediately");
  gb._ephemeral.flush();
  assert(ws.sent.filter(function (m) { return m.msg_type === "cursor"; }).length === 1,
    "disconnect drops stale queued cursors");
  assert(win.GBCollabRender !== undefined, "shared renderer stays available");
});

test("ephemeral queue flushes a newer cursor after an older selection", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  load(win, doc, "js/collab-socket.js");
  var sent = [];
  var queue = win.GBCollabSocket.createEphemeralQueue(33, function (message) { sent.push(message); });
  queue.push({ msg_type: "cursor", row: 1, col: 1 });
  queue.push({ msg_type: "selection", value: "old-range" });
  queue.push({ msg_type: "cursor", row: 3, col: 3 });
  queue.flush();
  assert(sent.length === 2 && sent[0].msg_type === "selection" && sent[0].value === "old-range" &&
    sent[1].msg_type === "cursor" && sent[1].row === 3 && sent[1].col === 3,
    "coalesced frames preserve the latest cursor/selection ordering");
});

test("presence avatars and follow panel expose keyboard/accessible state", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  var announces = [];
  win.GBCollabA11y = { announce: function (text) { announces.push(text); }, flush: function () {} };
  doc.querySelector = function (sel) {
    return sel === "#gb-follow-panel" ? doc.getElementById("gb-follow-panel") : null;
  };
  load(win, doc, "js/collab-socket.js");
  load(win, doc, "js/collab-follow.js");
  load(win, doc, "js/collab-a11y.js");
  var box = doc.createElement("div");
  win.GBCollabRender.renderAvatars(box, [{ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4" }]);
  assert(box.children[0].getAttribute("role") === "img", "avatar is labeled as an image");
  assert(box.children[0].getAttribute("aria-label") === "Bob", "avatar exposes the peer name");
  var followed = null;
  var presence = {
    list: function () { return [{ user_id: "u2", user_name: "Bob" }]; },
    follow: function (id) { followed = id; }
  };
  var button = doc.createElement("button");
  button.getBoundingClientRect = function () { return { bottom: 40, right: 220 }; };
  doc.body.appendChild(button);
  win.GBCollabFollow.toggle(button, function () { return presence; });
  var panel = doc.getElementById("gb-follow-panel");
  assert(panel && panel.style.display === "block", "follow panel opens with stable id");
  assert(panel.getAttribute("role") === "menu" && /follow/i.test(panel.getAttribute("aria-label")), "follow panel has menu semantics");
  var row = panel.children.filter(function (c) { return c.getAttribute("role") === "menuitem"; })[0];
  assert(row && row.getAttribute("tabindex") === "0", "follow row is keyboard reachable");
  assert(doc.activeElement === row, "opening moves focus to the first peer");
  row._listeners.keydown[0]({ key: "Enter", preventDefault: function () {} });
  assert(followed === "u2" && panel.style.display === "none", "Enter follows and closes");
  assert(doc.activeElement === button, "closing returns focus to the trigger");
  win.GBCollabFollow.toggle(button, function () { return presence; });
  (doc._listeners.keydown || []).forEach(function (fn) {
    fn({ key: "Escape", defaultPrevented: false, stopPropagation: function () {} });
  });
  assert(panel.style.display === "none", "Escape closes the follow panel");
});

function docsFixture() {
  var doc = h.makeDocument();
  var baseCreate = doc.createElement;
  doc.createElement = function (tag) {
    var el = baseCreate(tag);
    if (String(tag).toLowerCase() === "div") {
      Object.defineProperty(el, "innerHTML", {
        get: function () { return el._html || ""; },
        set: function (value) {
          el._html = String(value);
          if (el._html === "") { el.children = []; el._map = {}; }
        }
      });
    }
    return el;
  };
  var win = newWin(doc);
  win.GBCollabAudience = { current: function () { return { cursor: true, selection: true }; }, cursorAllowed: function () { return true; },
    selectionAllowed: function () { return true; }, followAllowed: function () { return true; }, typingAllowed: function () { return true; },
    visibleUsers: function (p, users) { return users || []; } };
  win.GBCollabA11y = { announce: function (text) { win.__announced = text; } };
  var article = doc.createElement("article");
  article.setAttribute("contenteditable", "true");
  var textNode = { nodeType: 3, nodeValue: "Hello world", parentNode: article };
  doc.querySelector = function (sel) { return sel === "article[contenteditable]" ? article : null; };
  doc.createTreeWalker = function () {
    var done = false;
    return { nextNode: function () { if (done) return null; done = true; return textNode; } };
  };
  var rect = { left: 10, top: 20, width: 40, height: 18 };
  doc.createRange = function () {
    return {
      startContainer: textNode, setStart: function () {}, setEnd: function () {},
      getBoundingClientRect: function () { return rect; }, getClientRects: function () { return [rect]; }
    };
  };
  load(win, doc, "js/collab-audience.js");
  load(win, doc, "docs/modules/07_presence.js");
  return { doc: doc, win: win, article: article };
}

test("docs presence renders accessible caret/selection and clears departed peers", function () {
  var f = docsFixture();
  f.win.DocsPresence.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", position: 2 });
  var overlay = f.doc.body.children[0];
  assert(overlay.getAttribute("aria-hidden") === "true", "presence overlay is decorative to AT");
  var caret = overlay.children[0];
  assert(caret.className === "docs-presence-caret" && caret.dataset.userId === "u2", "caret is anchored and attributed");
  assert(caret.children[0].textContent === "Bob" && caret.getAttribute("aria-hidden") === "true", "caret tag is named and hidden");
  f.win.DocsPresence.selection({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", content: JSON.stringify({ start: 1, end: 5 }) });
  assert(overlay.children.every(function (c) { return c.className === "docs-presence-selection"; }), "selection replaces the caret");
  assert(overlay.children[0].dataset.userId === "u2" && overlay.children[0].getAttribute("aria-hidden") === "true", "selection highlight is attributed");
  f.win.DocsPresence.sync([{ user_id: "u2", user_name: "Bob" }]);
  f.win.DocsPresence.sync([]);
  assert(overlay.children.length === 0, "sync removes a departed peer overlay");
  f.win.DocsPresence.cursor({ user_id: "u2", user_name: "Bob", position: 2 });
  f.win.GBCollabAudience.setContext({ classification: "restricted" });
  f.win.DocsPresence.cursor({ user_id: "u2", user_name: "Bob", position: 3 });
  assert(overlay.children.length === 0, "restricted audience suppresses cursors");
});

test("docs typing indicator clears when a peer leaves or disconnects", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  var article = doc.createElement("article");
  article.dataset.docId = "doc-1";
  var typingEl = doc.createElement("span");
  var rendered = [];
  var captured = null;
  doc.getElementById = function (id) { return id === "typing-indicator" ? typingEl : null; };
  doc.querySelector = function (sel) { return sel === "article[contenteditable]" ? article : null; };
  doc.addEventListener = function () {};
  win.GBCollab = {
    opts: {}, isConnected: function () { return true; },
    connect: function (opts) { captured = opts; win.GBCollab.opts = opts; },
    helpers: { renderTypingIndicator: function (node, list) { rendered = list.slice(); } }
  };
  win.DocsConflictGuard = { markRemote: function (id) { win.__remote = id; } };
  win.DocsNav = { markEditorStale: function (why) { win.__stale = why; } };
  win.GBCollabA11y = { announce: function (text) { win.__announced = text; } };
  var api = load(win, doc, "docs/modules/05_collab.js");
  api.initCollab();
  assert(captured && typeof captured.onTyping === "function", "docs init captures collab callbacks");
  captured.onTyping({ msg_type: "typing_start", user_id: "u2", user_name: "Bob", timestamp: Date.now() });
  assert(rendered.length === 1 && rendered[0].user_id === "u2", "typing start renders one peer");
  captured.onPresence([{ user_id: "u9", user_name: "Other" }]);
  assert(rendered.length === 0, "presence sync removes a departed typist");
  captured.onTyping({ msg_type: "typing_start", user_id: "u2", user_name: "Bob", timestamp: Date.now() });
  captured.onDisconnect();
  assert(rendered.length === 0, "disconnect clears stale typing");
  captured.onTyping({ msg_type: "typing_start", user_id: "u3", user_name: "Cara", timestamp: Date.now() });
  captured.onResync({ reason: "lagged", skipped: 4 });
  assert(win.__gbLastResync.skipped === 4 && win.__remote === "doc-1" && win.__stale === "remote-resync",
    "resync marks the editor stale and remote");
  assert(/syncing/i.test(win.__announced), "resync is announced");
  captured.onTyping({ msg_type: "typing_stop", user_id: "u3" });
  assert(rendered.length === 0, "typing stop clears the indicator");
});

test("sheet presence renders cursors/selection, localizes typing and supports follow", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  var sent = [];
  win.GBCollab = { isConnected: function () { return true; }, send: function (type, payload) { sent.push({ type: type, payload: payload }); } };
  win.GBCollabAudience = { current: function () { return {}; }, visibleUsers: function (p, u) { return u || []; },
    cursorAllowed: function () { return true; }, selectionAllowed: function () { return true; }, typingAllowed: function () { return true; }, followAllowed: function () { return true; } };
  var layerHost = doc.createElement("div");
  layerHost.querySelector = function () { return { style: { height: "24px" } }; };
  var followed = null;
  win.SheetVirtualGrid = {
    bodyInner: layerHost, totalCols: 30, totalRows: 100,
    colXOf: function (c) { return 48 + c * 96; }, colWidthOf: function () { return 96; },
    ensureVisible: function (r, c) { followed = [r, c]; }
  };
  win.SheetDefaults = { getActiveSheetInstance: function () { return { worksheetIndex: 0 }; } };
  load(win, doc, "sheet/js/modules-sheet-advanced/21_presence.js");
  var p = win.SheetPresence;
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 2, col: 1, worksheet_index: 0 });
  var layer = layerHost.children[0];
  var cursor = layer.children.filter(function (n) { return /ss-remote-cursor/.test(n.className); })[0];
  assert(cursor && cursor.dataset.userId === "u2" && cursor.children[0].textContent === "Bob", "cell cursor is named and attributed");
  assert(cursor.getAttribute("aria-hidden") === "true", "cell cursor is hidden from screen readers");
  p.typing({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 2, col: 1, worksheet_index: 0 });
  var pill = layer.children.filter(function (n) { return /ss-remote-typing/.test(n.className); })[0];
  assert(pill.textContent === "Bob digitando…", "typing pill uses the catalog translation");
  p.selection({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", worksheet_index: 0,
    value: JSON.stringify({ start_row: 1, start_col: 1, end_row: 2, end_col: 2, worksheet_index: 0 }) });
  var box = layer.children.filter(function (n) { return /ss-remote-selection/.test(n.className); })[0];
  assert(box && box.children[0].textContent === "Bob", "range selection is highlighted with the peer name");
  p.sync([{ user_id: "u2", user_name: "Bob" }]);
  assert(p.list().length === 1, "list exposes the visible roster");
  p.follow("u2");
  assert(followed[0] === 1 && followed[1] === 1, "follow scrolls to the peer selection or cell");
  p.sync([]);
  assert(layer.children.length === 0 && p.list().length === 0, "sync clears departed cell overlays");
  var listeners = doc._listeners || {};
  p.cursor({ user_id: "u2", user_name: "Bob", row: 1, col: 1, worksheet_index: 0 });
  listeners["gb-sheet-selection"][0]({ detail: { startRow: 1, startCol: 1, endRow: 2, endCol: 2 } });
  assert(sent.length === 1 && sent[0].type === "selection" && JSON.parse(sent[0].payload.value).worksheet_index === 0,
    "range selection travels on the throttled selection channel");
  sent.length = 0;
  listeners["gb-sheet-selection"][0]({ detail: { startRow: 3, startCol: 3, endRow: 3, endCol: 3 } });
  assert(sent.length === 1 && sent[0].type === "cursor" && sent[0].payload.row === 3 &&
    sent[0].payload.worksheet_index === 0, "single cell selection stays a cursor frame");
  p.clearAll();
});

test("sheet cursor presence is gated by worksheet and restored on tab switch", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  win.GBCollab = { isConnected: function () { return true; }, send: function () {} };
  win.GBCollabAudience = { current: function () { return {}; }, visibleUsers: function (p, u) { return u || []; },
    cursorAllowed: function () { return true; }, selectionAllowed: function () { return true; },
    typingAllowed: function () { return true; }, followAllowed: function () { return true; } };
  var layerHost = doc.createElement("div");
  layerHost.querySelector = function () { return { style: { height: "24px" } }; };
  var active = { worksheetIndex: 0 };
  win.SheetVirtualGrid = {
    bodyInner: layerHost, totalCols: 30, totalRows: 100,
    colXOf: function (c) { return 48 + c * 96; }, colWidthOf: function () { return 96; },
    rowTop: function (r) { return r * 24; }, rowHeight: function () { return 24; },
    ensureVisible: function () {}
  };
  win.SheetDefaults = { getActiveSheetInstance: function () { return active; } };
  load(win, doc, "sheet/js/modules-sheet-advanced/21_presence.js");
  var p = win.SheetPresence;
  function overlays() { return layerHost.children[0] ? layerHost.children[0].children : []; }
  function count(className) {
    return overlays().filter(function (n) { return n.className.indexOf(className) >= 0; }).length;
  }
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 1, col: 1, worksheet_index: 1 });
  assert(count("ss-remote-cursor") === 0, "an off-tab cursor does not paint on the active worksheet");
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 2, col: 2, worksheet_index: 0 });
  assert(count("ss-remote-cursor") === 1, "an on-tab cursor paints on the active worksheet");
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 3, col: 3, worksheet_index: 1 });
  assert(count("ss-remote-cursor") === 0, "a cursor moving to another worksheet is removed from the active tab");
  active.worksheetIndex = 1;
  var tabListeners = doc._listeners["gb-sheet-tab"] || [];
  tabListeners.forEach(function (fn) { fn({ detail: { index: 1 } }); });
  assert(count("ss-remote-cursor") === 1, "switching to the peer worksheet restores its cursor");
  var cursor = overlays().filter(function (n) { return /ss-remote-cursor/.test(n.className); })[0];
  assert(cursor && cursor.dataset.worksheetIndex === "1" && cursor.style.left === "336px" && cursor.style.top === "72px",
    "the restored cursor carries its worksheet and grid position");
  active.worksheetIndex = 0;
  tabListeners.forEach(function (fn) { fn({ detail: { index: 0 } }); });
  assert(count("ss-remote-cursor") === 0, "switching back does not paint a peer from the other worksheet");
  p.selection({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", worksheet_index: 1,
    value: JSON.stringify({ start_row: 1, start_col: 1, end_row: 2, end_col: 2, worksheet_index: 1 }) });
  assert(count("ss-remote-selection") === 0, "an off-tab selection does not paint on the active worksheet");
  active.worksheetIndex = 1;
  tabListeners.forEach(function (fn) { fn({ detail: { index: 1 } }); });
  assert(count("ss-remote-selection") === 1, "tab switch reconciles a remembered peer selection");
});

test("sheet presence geometry uses grid row/col helpers across header and scroll offsets", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  win.GBCollabAudience = { current: function () { return {}; }, visibleUsers: function (p, u) { return u || []; },
    cursorAllowed: function () { return true; }, selectionAllowed: function () { return true; },
    typingAllowed: function () { return true; }, followAllowed: function () { return true; } };
  var layerHost = doc.createElement("div");
  layerHost.querySelector = function () { return null; };
  var colWidths = [80, 120, 60];
  var rowHeights = [24, 32, 40, 28];
  function colX(c) { var x = 48; for (var i = 0; i < c; i += 1) x += colWidths[i] || 96; return x; }
  function rowTop(r) { var y = 0; for (var i = 0; i < r; i += 1) y += rowHeights[i] || 24; return y; }
  var active = { worksheetIndex: 0 };
  var grid = {
    bodyInner: layerHost, totalCols: 10, totalRows: 20,
    scrollLeft: 128, scrollTop: 36, viewportWidth: 640, viewportHeight: 400,
    scrollArea: { scrollLeft: 128, scrollTop: 36 },
    colWidthOf: function (c) { return colWidths[c] || 96; },
    rowHeightOf: function (r) { return rowHeights[r] || 24; },
    colXOf: colX,
    rowTop: rowTop,
    ensureVisible: function () {}
  };
  win.SheetVirtualGrid = grid;
  win.SheetDefaults = { HEADER_WIDTH: 48, getActiveSheetInstance: function () { return active; } };
  load(win, doc, "sheet/js/modules-sheet-advanced/21_presence.js");
  var p = win.SheetPresence;
  function overlays() { return layerHost.children[0] ? layerHost.children[0].children : []; }
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 2, col: 2, worksheet_index: 0 });
  var cursor = overlays().filter(function (n) { return /ss-remote-cursor/.test(n.className); })[0];
  assert(cursor && cursor.style.left === "248px" && cursor.style.top === "56px",
    "cursor left/top include the row-header width and custom row heights");
  assert(cursor.style.width === "60px" && cursor.style.height === "40px",
    "cursor width/height use custom column and row helpers");
  assert(parseFloat(cursor.style.left) - grid.scrollLeft === colX(2) - grid.scrollLeft &&
    parseFloat(cursor.style.top) - grid.scrollTop === rowTop(2) - grid.scrollTop,
    "content coordinates stay aligned with visible cells across scroll");
  assert(colX(2) - grid.scrollLeft === 120 && rowTop(2) - grid.scrollTop === 20,
    "scrolled viewport position matches the same cell offset");
  p.selection({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", worksheet_index: 0,
    value: JSON.stringify({ start_row: 1, start_col: 1, end_row: 2, end_col: 2, worksheet_index: 0 }) });
  var box = overlays().filter(function (n) { return /ss-remote-selection/.test(n.className); })[0];
  assert(box && box.style.left === "128px" && box.style.top === "24px" &&
    box.style.width === "180px" && box.style.height === "72px",
    "selection spans helper-derived row and column bounds");
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 999, col: 999, worksheet_index: 0 });
  cursor = overlays().filter(function (n) { return /ss-remote-cursor/.test(n.className); })[0];
  assert(cursor && cursor.style.left === "884px" && cursor.style.top === "484px",
    "out-of-bounds remote coordinates clamp to the last grid cell");
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: -4, col: -2, worksheet_index: 0 });
  cursor = overlays().filter(function (n) { return /ss-remote-cursor/.test(n.className); })[0];
  assert(cursor && cursor.style.left === "48px" && cursor.style.top === "0px",
    "negative remote coordinates clamp to the first grid cell");
});

test("sheet follow switches worksheets, reveals the peer, and stops without stale jumps", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  win.GBCollab = { isConnected: function () { return true; }, send: function () {} };
  win.GBCollabAudience = { current: function () { return {}; }, visibleUsers: function (p, u) { return u || []; },
    cursorAllowed: function () { return true; }, selectionAllowed: function () { return true; },
    typingAllowed: function () { return true; }, followAllowed: function () { return true; } };
  var layerHost = doc.createElement("div");
  layerHost.querySelector = function () { return { style: { height: "24px" } }; };
  var active = { worksheetIndex: 0 };
  var switches = [], reveals = [];
  win.SheetVirtualGrid = {
    bodyInner: layerHost, totalCols: 30, totalRows: 100,
    colXOf: function (c) { return 48 + c * 96; }, colWidthOf: function () { return 96; },
    rowTop: function (r) { return r * 24; }, rowHeight: function () { return 24; },
    ensureVisible: function (r, c) { reveals.push([r, c]); }
  };
  win.SheetDefaults = { getActiveSheetInstance: function () { return active; } };
  win.SheetTabs = { switchWorksheet: function (i) { switches.push(i); active.worksheetIndex = i; } };
  load(win, doc, "sheet/js/modules-sheet-advanced/21_presence.js");
  var p = win.SheetPresence;
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 5, col: 3, worksheet_index: 1 });
  assert((layerHost.children[0] ? layerHost.children[0].children.length : 0) === 0,
    "the off-tab peer cursor is remembered without painting");
  p.follow("u2");
  assert(switches.length === 1 && switches[0] === 1, "follow switches to the peer worksheet");
  assert(reveals.length === 1 && reveals[0][0] === 5 && reveals[0][1] === 3,
    "follow reveals the peer cell after switching tabs");
  var painted = layerHost.children[0].children.filter(function (n) { return /ss-remote-cursor/.test(n.className); });
  assert(painted.length === 1 && painted[0].dataset.worksheetIndex === "1" &&
    p.following() === "u2", "follow repaints the peer cursor on the switched tab");
  p.stopFollow();
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 7, col: 4, worksheet_index: 0 });
  assert(switches.length === 1 && reveals.length === 1,
    "stopping follow prevents stale jumps on later peer updates");
  p.selection({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", worksheet_index: 0,
    value: JSON.stringify({ start_row: 2, start_col: 2, end_row: 3, end_col: 4, worksheet_index: 0 }) });
  p.follow("u2");
  assert(switches.length === 2 && switches[1] === 0, "follow switches back for a peer selection");
  assert(reveals.length === 2 && reveals[1][0] === 2 && reveals[1][1] === 2,
    "follow reveals the start of the peer selection");
  p.sync([]);
  assert(p.following() === null, "peer departure stops follow");
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 9, col: 9, worksheet_index: 1 });
  assert(switches.length === 2 && reveals.length === 2, "no stale jump occurs after the followed peer leaves");
});

test("sheet remote range selection survives drag-end cursor and clears on move, blur and leave", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  win.GBCollab = { isConnected: function () { return true; }, send: function () {} };
  win.GBCollabAudience = { current: function () { return {}; }, visibleUsers: function (p, u) { return u || []; },
    cursorAllowed: function () { return true; }, selectionAllowed: function () { return true; }, typingAllowed: function () { return true; }, followAllowed: function () { return true; } };
  var layerHost = doc.createElement("div");
  layerHost.querySelector = function () { return { style: { height: "24px" } }; };
  win.SheetVirtualGrid = {
    bodyInner: layerHost, totalCols: 30, totalRows: 100,
    colXOf: function (c) { return 48 + c * 96; }, colWidthOf: function () { return 96; },
    ensureVisible: function () {}
  };
  win.SheetDefaults = { getActiveSheetInstance: function () { return { worksheetIndex: 0 }; } };
  load(win, doc, "sheet/js/modules-sheet-advanced/21_presence.js");
  var p = win.SheetPresence;
  var range = { user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", worksheet_index: 0,
    value: JSON.stringify({ start_row: 1, start_col: 1, end_row: 2, end_col: 2, worksheet_index: 0 }) };
  function count(className) {
    return layerHost.children[0].children.filter(function (n) { return n.className.indexOf(className) >= 0; }).length;
  }
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 1, col: 1, worksheet_index: 0 });
  p.selection(range);
  assert(count("ss-remote-selection") === 1 && count("ss-remote-cursor") === 0, "range selection replaces the cell cursor");
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 2, col: 2, worksheet_index: 0 });
  assert(count("ss-remote-selection") === 1 && count("ss-remote-cursor") === 0,
    "trailing drag-end cursor at the range end keeps the selection highlight");
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", row: 4, col: 4, worksheet_index: 0 });
  assert(count("ss-remote-selection") === 0 && count("ss-remote-cursor") === 1,
    "a cursor outside the range clears the old selection");
  p.selection(range);
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", worksheet_index: 0 });
  assert(count("ss-remote-selection") === 0 && count("ss-remote-cursor") === 0,
    "blur cursor frame clears both cursor and selection");
  p.selection(range);
  p.sync([]);
  assert(layerHost.children[0].children.length === 0, "peer leave still clears the selection highlight");
});

function gridEditingFixture() {
  var doc = h.makeDocument();
  doc.querySelector = function () { return null; };
  var win = newWin(doc);
  var sends = [];
  win.GBCollab = { isConnected: function () { return true; },
    send: function (type, payload) { sends.push({ type: type, payload: payload }); },
    sendCursor: function () {}, sendTypingStop: function () {} };
  var bodyInner = doc.createElement("div");
  bodyInner.querySelector = function () { return null; };
  var grid = { bodyInner: bodyInner, cells: new Map(), selectedRow: null, selectedCol: null,
    instance: { worksheetIndex: 0 }, totalRows: 100, totalCols: 30,
    ensureVisible: function () {}, requestRange: function () {},
    colXOf: function (c) { return 48 + c * 96; }, colWidthOf: function () { return 96; } };
  win.SheetDefaults = { COL_WIDTH: 96, HEADER_WIDTH: 48, WORKSHEET_INDEX: 0, GridProto: {},
    colName: function (c) { return String.fromCharCode(65 + c); },
    rTop: function (r) { return r * 24; }, rH: function () { return 24; },
    parseCellRef: function () { return { row: 0, col: 0 }; },
    virtualGrid: grid, getActiveSheetInstance: function () { return grid.instance; } };
  win.SheetVirtualGrid = grid;
  load(win, doc, "sheet/js/constants/04_grid_editing.js", { names: ["Map"], values: [Map] });
  return { doc: doc, win: win, grid: grid, sends: sends };
}

test("sheet range endpoints suppress the trailing collab cursor frame", function () {
  var f = gridEditingFixture();
  f.grid.selectCell(2, 2);
  assert(f.sends.length === 1 && f.sends[0].type === "cursor" && f.sends[0].payload.row === 2,
    "plain selectCell still broadcasts the cursor");
  f.sends.length = 0;
  f.grid.selectCell(2, 2, false, true);
  assert(f.sends.length === 0, "range drag-end selectCell can skip the redundant cursor frame");

  var doc = h.makeDocument();
  doc.querySelector = function () { return null; };
  var win = newWin(doc);
  var EventCtor = function (name, init) { this.type = name; this.detail = init && init.detail; };
  win.SheetCore = { setTabBar: function () {}, renderTabBar: function () {} };
  win.SheetVirtualGrid = { bodyInner: doc.createElement("div"), totalRows: 100, totalCols: 30, cells: new Map(),
    selectCell: function (row, col, preventScroll, suppressCursor) {
      this.calls = this.calls || [];
      this.calls.push({ row: row, col: col, suppress: suppressCursor });
    } };
  win.SheetVirtualGrid.bodyInner.addEventListener = function () {};
  win.SheetVirtualGrid.bodyInner.appendChild = function () {};
  load(win, doc, "sheet/js/modules-sheet-advanced/01_core_a.js", { names: ["CustomEvent", "Map"], values: [EventCtor, Map] });
  win.__SheetCore01.setGrid(win.SheetVirtualGrid);
  load(win, doc, "sheet/js/modules-sheet-advanced/01_core_b.js", { names: ["CustomEvent", "Map"], values: [EventCtor, Map] });
  win.SheetAdvanced.setRange(1, 1, 2, 2);
  var calls = win.SheetVirtualGrid.calls || [];
  assert(calls.length === 1 && calls[0].row === 2 && calls[0].col === 2 && calls[0].suppress === true,
    "SheetAdvanced.setRange selects the end cell without sending a trailing cursor");
});

test("slides presence highlights every selected element and clears on sync", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  var elements = {};
  ["e1", "e2"].forEach(function (id) {
    var el = doc.createElement("div");
    el.scrolled = 0;
    el.scrollIntoView = function () { el.scrolled += 1; };
    elements[id] = el;
  });
  win.SlideCanvas = { elementById: function (id) { return elements[id] || null; } };
  win.GBCollabAudience = { current: function () { return {}; }, visibleUsers: function (p, u) { return u || []; },
    cursorAllowed: function () { return true; }, selectionAllowed: function () { return true; }, typingAllowed: function () { return true; }, followAllowed: function () { return true; } };
  win.GBCollabA11y = { announce: function (text) { win.__announced = text; } };
  doc.querySelector = function () { return null; };
  load(win, doc, "slides/modules/05_presence.js");
  var p = win.SlidesPresence;
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", element_id: "e1", slide_index: 0 });
  assert(elements.e1.children[0].className === "sl-remote-cursor" && elements.e1.children[0].children[0].textContent === "Bob", "element cursor is tagged");
  assert(elements.e1.children[0].getAttribute("aria-hidden") === "true", "element cursor is decorative to AT");
  p.selection({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", slide_index: 0, data: { slide_index: 0, element_ids: ["e1", "e2"] } });
  assert(elements.e1.children.length === 1 && elements.e2.children.length === 1, "multi-selection outlines every element");
  assert(elements.e1.children[0].children.length === 1 && elements.e2.children[0].children.length === 0, "only the first outline carries the name");
  p.typing({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", element_id: "e1", slide_index: 0 });
  var pill = elements.e1.children.filter(function (n) { return /sl-remote-typing/.test(n.className); })[0];
  assert(pill && pill.textContent === "Bob digitando…", "slides typing uses the catalog translation");
  p.sync([{ user_id: "u2", user_name: "Bob" }]);
  p.follow("u2");
  assert(elements.e1.scrolled >= 1, "follow reveals the peer element");
  p.sync([]);
  assert(elements.e1.children.length === 0 && elements.e2.children.length === 0, "sync clears departed slide overlays");
  p.cursor({ user_id: "u2", user_name: "Bob", element_id: "e1" });
  p.clearAll();
  assert(elements.e1.children.length === 0, "clearAll removes overlays");
});

test("#3055 slides repaints peer overlays immediately after a followed slide switch", function () {
  var doc = h.makeDocument();
  var win = newWin(doc);
  var current = {};
  var peerElement = doc.createElement("div");
  peerElement.scrolled = 0;
  peerElement.scrollIntoView = function () { peerElement.scrolled += 1; };
  var peerSecond = doc.createElement("div");
  var thumb = doc.createElement("div");
  thumb.clicked = 0;
  thumb.click = function () {
    thumb.clicked += 1;
    current = { e2: peerElement, e3: peerSecond };
  };
  doc.querySelector = function (selector) {
    return selector === '.sl-thumb[data-slide="1"]' ? thumb : null;
  };
  win.SlideCanvas = { elementById: function (id) { return current[id] || null; } };
  win.GBCollabAudience = {
    current: function () { return {}; }, visibleUsers: function (p, u) { return u || []; },
    cursorAllowed: function () { return true; }, selectionAllowed: function () { return true; },
    typingAllowed: function () { return true; }, followAllowed: function () { return true; }
  };
  load(win, doc, "slides/modules/05_presence.js");
  var p = win.SlidesPresence;
  var localElement = doc.createElement("div");
  current = { e1: localElement };
  p.sync([{ user_id: "u2", user_name: "Bob" }]);
  p.cursor({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", element_id: "e2", slide_index: 1 });
  assert(localElement.children.length === 0, "an off-slide peer cursor is remembered, not painted on the current slide");
  p.follow("u2");
  assert(thumb.clicked === 1, "follow switches to the peer's slide");
  var outlines = peerElement.children.filter(function (n) { return n.className === "sl-remote-cursor"; });
  assert(outlines.length === 1 && outlines[0].children[0].textContent === "Bob",
    "follow repaints the peer outline immediately without waiting for another peer click");
  assert(peerElement.scrolled === 1, "follow still reveals the repainted peer element");
  p.repaint();
  assert(peerElement.children.filter(function (n) { return n.className === "sl-remote-cursor"; }).length === 1,
    "repeated repaint keeps exactly one outline per peer");
  p.selection({ user_id: "u2", user_name: "Bob", user_color: "#4ECDC4", slide_index: 1,
    data: { slide_index: 1, element_ids: ["e2", "e3"] } });
  var replacement2 = doc.createElement("div");
  var replacement3 = doc.createElement("div");
  current = { e2: replacement2, e3: replacement3 };
  p.repaint();
  assert(replacement2.children.length === 1 && replacement3.children.length === 1,
    "selection outlines repaint onto a replaced slide canvas");
  assert(peerElement.children.length === 0 && peerSecond.children.length === 0,
    "old detached canvas outlines are not left duplicated");
  p.sync([]);
  assert(replacement2.children.length === 0 && replacement3.children.length === 0,
    "sync clears repainted selection overlays");
  assert(h.src("slides/modules/04_events.js").indexOf("SlidesPresence.repaint") >= 0,
    "slides view swaps trigger the presence overlay repaint hook");
});

test("sheet shell ships follow controls and shared accessibility scripts", function () {
  var html = h.src("sheet/sheet.html");
  assert(html.indexOf('id="followBtn"') !== -1, "sheet toolbar has a follow trigger");
  assert(html.indexOf('data-i18n-title="collab-follow-title"') !== -1, "follow trigger is localized");
  assert(html.indexOf('/suite/js/collab-follow.js') !== -1, "sheet loads the follow panel");
  assert(html.indexOf('/suite/js/collab-a11y.js') !== -1, "sheet loads the live-region helper");
  var collab = h.src("js/collab.js");
  assert(collab.replace(/\n$/, "").split("\n").length <= 449, "collab.js stays under the 450-line hard limit");
});

function socketEmit(socket, type, event) {
  (socket.listeners[type] || []).forEach(function (handler) { handler(event || {}); });
}

function reconnectFixture() {
  var doc = h.makeDocument();
  var clock = fakeClock();
  var sockets = [];
  var win = newWin(doc, { timers: clock, Date: clock.Date });
  win.WebSocket = function (url) {
    var self = this;
    this.url = url;
    this.readyState = 0;
    this.sent = [];
    this.listeners = {};
    this.closeCalls = [];
    this.stuckClosing = false;
    this.addEventListener = function (type, handler) {
      (self.listeners[type] = self.listeners[type] || []).push(handler);
    };
    this.send = function (data) { self.sent.push(JSON.parse(data)); };
    this.close = function (code, reason) {
      self.closeCalls.push([code, reason]);
      if (self.readyState === 3) return;
      if (self.stuckClosing) { self.readyState = 2; return; }
      self.readyState = 3;
      socketEmit(self, "close", { code: code || 1000, reason: reason || "" });
    };
    sockets.push(this);
  };
  load(win, doc, "js/collab-socket.js");
  load(win, doc, "js/collab.js");
  return { doc: doc, clock: clock, sockets: sockets, win: win };
}

function openReconnectSocket(fixture, index) {
  var socket = fixture.sockets[index];
  socket.readyState = 1;
  socketEmit(socket, "open", {});
  return socket;
}

function sendJoin(fixture, socket, userId, name) {
  socketEmit(socket, "message", {
    data: JSON.stringify({ msg_type: "join", user_id: userId, user_name: name, user_color: "#111111" })
  });
}

test("#3055 dropped socket close resets state and reconnects with presence resync", function () {
  var f = reconnectFixture();
  var gb = f.win.GBCollab;
  var presenceSeen = [];
  var disconnects = 0;
  gb.connect({
    app: "slides", docId: "deck-1", url: "ws://suite.test/ws/slides/deck-1",
    onPresence: function (users) { presenceSeen.push(users.map(function (u) { return u.user_id; })); },
    onDisconnect: function () { disconnects += 1; }
  });
  var ws0 = openReconnectSocket(f, 0);
  assert(ws0.sent[0].msg_type === "hello", "initial socket announces hello");
  sendJoin(f, ws0, "u2", "Bob");
  socketEmit(ws0, "message", { data: JSON.stringify({ msg_type: "resync", content: JSON.stringify({ reason: "lagged", skipped: 3 }) }) });
  assert(gb.getKnownUsers().length === 1 && gb.getResyncState().skipped === 3, "peer and resync arrive before the drop");
  ws0.close(1000, "uat-reconnect");
  assert(!gb.isConnected() && gb.ws === null, "close event clears connected and stale socket state");
  assert(gb.reconnectAttempts === 1, "close schedules reconnect backoff");
  assert(gb.getKnownUsers().length === 0 && gb.getResyncState() === null && disconnects === 1,
    "close clears stale presence/resync and notifies disconnect once");
  assert(JSON.stringify(presenceSeen[presenceSeen.length - 1]) === "[]", "disconnect publishes an empty presence roster");
  f.clock.advance(1999);
  assert(f.sockets.length === 1, "reconnect waits for the backoff interval");
  f.clock.advance(1);
  assert(f.sockets.length === 2, "backoff opens a fresh socket");
  var ws1 = openReconnectSocket(f, 1);
  assert(gb.isConnected() && ws1.sent[0].msg_type === "hello", "reconnected socket is live and rejoins");
  assert(gb.reconnectAttempts === 0, "successful open resets reconnect attempts");
  sendJoin(f, ws0, "u3", "Stale");
  socketEmit(ws0, "message", { data: JSON.stringify({ msg_type: "resync", content: JSON.stringify({ reason: "lagged", skipped: 99 }) }) });
  assert(gb.getKnownUsers().length === 0 && gb.getResyncState() === null,
    "presence and resync frames from the superseded socket are rejected");
  sendJoin(f, ws1, "u2", "Bob");
  assert(gb.getKnownUsers().length === 1 && gb.getKnownUsers()[0].user_id === "u2", "join roster on the new socket restores presence");
  sendJoin(f, ws1, "u2", "Bob");
  assert(gb.getKnownUsers().length === 1, "duplicate roster joins stay deduped");
  socketEmit(ws1, "message", { data: JSON.stringify({ msg_type: "resync", content: JSON.stringify({ reason: "lagged", skipped: 5 }) }) });
  assert(gb.getResyncState().skipped === 5, "fresh resync on the reconnected socket is accepted");
});

test("#3055 CLOSING socket is force-recycled and reconnects without duplicate timers", function () {
  var f = reconnectFixture();
  var gb = f.win.GBCollab;
  gb.connect({ app: "slides", docId: "deck-1", url: "ws://suite.test/ws/slides/deck-1" });
  var ws0 = openReconnectSocket(f, 0);
  sendJoin(f, ws0, "u2", "Bob");
  assert(f.clock.intervalCount() === 2, "open connection owns one watchdog and one heartbeat timer");
  ws0.stuckClosing = true;
  ws0.close(1000, "uat-reconnect");
  assert(ws0.readyState === 2 && !gb.isConnected(), "manual close in CLOSING reports disconnected immediately");
  f.clock.advance(1000);
  assert(gb.ws === null && !gb.connected && gb.reconnectAttempts === 1,
    "watchdog recycles a stuck CLOSING socket into reconnect backoff");
  assert(gb.getKnownUsers().length === 0, "forced recycle clears stale peer presence");
  assert(f.clock.intervalCount() === 0, "recycled socket timers are stopped");
  socketEmit(ws0, "close", { code: 1000, reason: "late-close" });
  assert(gb.reconnectAttempts === 1, "late close event does not duplicate reconnect scheduling");
  f.clock.advance(2000);
  assert(f.sockets.length === 2, "CLOSING recycle creates a new socket after backoff");
  var ws1 = openReconnectSocket(f, 1);
  sendJoin(f, ws1, "u2", "Bob");
  assert(gb.isConnected() && gb.getKnownUsers().length === 1, "reconnect restores presence after CLOSING recycle");
  assert(f.clock.intervalCount() === 2, "reconnected socket keeps exactly two timers");
  f.clock.advance(1000);
  assert(f.sockets.length === 2, "watchdog does not recycle the fresh open socket");
  gb.disconnect();
  assert(f.clock.intervalCount() === 0 && f.clock.pending() === 0, "disconnect clears all timers without leaks");
});

test("#3055 missed heartbeat pong recycles the socket and restores presence", function () {
  var f = reconnectFixture();
  var gb = f.win.GBCollab;
  gb.connect({ app: "slides", docId: "deck-1", url: "ws://suite.test/ws/slides/deck-1" });
  var ws0 = openReconnectSocket(f, 0);
  sendJoin(f, ws0, "u2", "Bob");
  f.clock.advance(25000);
  assert(ws0.sent.filter(function (m) { return m.msg_type === "ping"; }).length === 1, "heartbeat sends a ping");
  socketEmit(ws0, "message", { data: JSON.stringify({ msg_type: "pong" }) });
  assert(gb.isConnected() && gb.getKnownUsers().length === 1, "pong keeps the connection alive");
  f.clock.advance(25000);
  assert(ws0.sent.filter(function (m) { return m.msg_type === "ping"; }).length === 2, "next heartbeat ping is sent");
  f.clock.advance(10000);
  assert(gb.ws === null && !gb.connected && gb.reconnectAttempts === 1,
    "missed pong recycles the socket into reconnect backoff");
  assert(gb.getKnownUsers().length === 0, "missed pong clears stale presence");
  f.clock.advance(2000);
  assert(f.sockets.length === 2, "missed pong reconnect opens a fresh socket");
  var ws1 = openReconnectSocket(f, 1);
  sendJoin(f, ws1, "u2", "Bob");
  assert(gb.isConnected() && gb.getKnownUsers().length === 1, "presence resync restores the peer after pong timeout");
  sendJoin(f, ws0, "u3", "Stale");
  assert(gb.getKnownUsers().length === 1 && gb.getKnownUsers()[0].user_id === "u2",
    "stale presence from the superseded socket is ignored after pong reconnect");
});

h.finish();
