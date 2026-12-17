pub const HARNESS_JS: &str = r####"
globalThis.window = globalThis;
globalThis.console = { log: function () {}, warn: function () {}, error: function () {} };

function FakeClassList(el) { this.el = el; }
FakeClassList.prototype._list = function () {
  return String(this.el.className || "").split(/\s+/).filter(Boolean);
};
FakeClassList.prototype.add = function (name) {
  var list = this._list();
  if (list.indexOf(name) === -1) { list.push(name); this.el.className = list.join(" "); }
};
FakeClassList.prototype.remove = function (name) {
  this.el.className = this._list().filter(function (item) { return item !== name; }).join(" ");
};
FakeClassList.prototype.toggle = function (name, force) {
  var on = force === undefined ? !this.contains(name) : !!force;
  if (on) this.add(name); else this.remove(name);
  return on;
};
FakeClassList.prototype.contains = function (name) { return this._list().indexOf(name) !== -1; };

function FakeElement(tag, id) {
  this.tagName = String(tag || "div").toUpperCase();
  this.id = id || "";
  this.className = "";
  this._text = "";
  this._html = "";
  this.value = "";
  this.checked = false;
  this.hidden = false;
  this.disabled = false;
  this.type = "";
  this.rows = 2;
  this.dataset = {};
  this.style = {};
  this.attributes = {};
  this.children = [];
  this.parentNode = null;
  this.isConnected = true;
  this.listeners = {};
  this.classList = new FakeClassList(this);
  this.offsetParent = {};
  this.scrollTop = 0;
  this.scrollHeight = 0;
  this.clientHeight = 0;
}
Object.defineProperty(FakeElement.prototype, "textContent", {
  get: function () { return this._text; },
  set: function (value) { this._text = String(value == null ? "" : value); this.children = []; this._html = this._text; }
});
Object.defineProperty(FakeElement.prototype, "innerHTML", {
  get: function () { return this._html; },
  set: function (value) { this._html = String(value == null ? "" : value); this.children = []; }
});
FakeElement.prototype.setAttribute = function (name, value) {
  this.attributes[name] = String(value);
  if (name === "id") this.id = String(value);
  if (name === "class") this.className = String(value);
};
FakeElement.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
};
FakeElement.prototype.hasAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name);
};
FakeElement.prototype.removeAttribute = function (name) { delete this.attributes[name]; };
FakeElement.prototype.appendChild = function (child) {
  if (!child) return child;
  if (child.parentNode && child.parentNode.removeChild) child.parentNode.removeChild(child);
  child.parentNode = this;
  this.children.push(child);
  return child;
};
FakeElement.prototype.append = function () {
  for (var i = 0; i < arguments.length; i += 1) this.appendChild(arguments[i]);
};
FakeElement.prototype.insertBefore = function (child, ref) {
  if (child.parentNode && child.parentNode.removeChild) child.parentNode.removeChild(child);
  child.parentNode = this;
  var index = this.children.indexOf(ref);
  if (index === -1) this.children.push(child); else this.children.splice(index, 0, child);
  return child;
};
FakeElement.prototype.removeChild = function (child) {
  var index = this.children.indexOf(child);
  if (index !== -1) this.children.splice(index, 1);
  child.parentNode = null;
  return child;
};
FakeElement.prototype.remove = function () {
  if (this.parentNode && this.parentNode.removeChild) this.parentNode.removeChild(this);
};
FakeElement.prototype.addEventListener = function (type, fn) {
  (this.listeners[type] = this.listeners[type] || []).push(fn);
};
FakeElement.prototype.removeEventListener = function (type, fn) {
  var list = this.listeners[type] || [];
  var index = list.indexOf(fn);
  if (index !== -1) list.splice(index, 1);
};
FakeElement.prototype.dispatchEvent = function (event) {
  var target = this;
  event.target = event.target || target;
  event.currentTarget = target;
  var list = (this.listeners[event.type] || []).slice();
  list.forEach(function (fn) { fn.call(target, event); });
  return true;
};
FakeElement.prototype.click = function () {
  if (this.disabled) return;
  this.dispatchEvent({ type: "click", preventDefault: function () {}, stopPropagation: function () {} });
};
FakeElement.prototype.focus = function () { if (globalThis.document) globalThis.document.activeElement = this; };
FakeElement.prototype.blur = function () {};
FakeElement.prototype.contains = function (node) {
  if (node === this) return true;
  return this.children.some(function (child) { return child.contains && child.contains(node); });
};
FakeElement.prototype.closest = function (selector) {
  var node = this;
  while (node) {
    if (matchesSelector(node, selector)) return node;
    node = node.parentNode;
  }
  return null;
};
FakeElement.prototype.getBoundingClientRect = function () {
  return { left: 0, top: 0, right: 300, bottom: 40, width: 300, height: 40 };
};
FakeElement.prototype.setSelectionRange = function () {};
FakeElement.prototype.scrollIntoView = function () {};
FakeElement.prototype.select = function () {};

function matchesSelector(el, selector) {
  selector = String(selector || "").trim();
  if (!el || !selector || selector.indexOf(" ") !== -1 || selector.indexOf(",") !== -1 || selector.indexOf("[") !== -1) return false;
  if (selector.charAt(0) === ".") {
    return selector.slice(1).split(".").every(function (name) {
      return (" " + el.className + " ").indexOf(" " + name + " ") !== -1;
    });
  }
  if (selector.charAt(0) === "#") return el.id === selector.slice(1);
  return String(el.tagName || "").toLowerCase() === selector.toLowerCase();
}
function descendants(root, out) {
  out = out || [];
  (root.children || []).forEach(function (child) {
    out.push(child);
    descendants(child, out);
  });
  return out;
}
FakeElement.prototype.querySelector = function (selector) {
  var all = descendants(this);
  for (var i = 0; i < all.length; i += 1) if (matchesSelector(all[i], selector)) return all[i];
  return null;
};
FakeElement.prototype.querySelectorAll = function (selector) {
  return descendants(this).filter(function (node) { return matchesSelector(node, selector); });
};

var __docListeners = {};
var __winListeners = {};
var __timers = [];
var __sent = [], __bubbles = [], __notices = [], __statuses = [], __queued = [], __turns = [];
var __storage = {};
var __current = { project: "Alpha", id: "proj-A", branch: "main", file: "index.html" };

function make(tag, id, parent, className) {
  var el = new FakeElement(tag, id || "");
  if (className) el.className = className;
  if (parent) parent.appendChild(el);
  return el;
}
var __body = make("body", "", null, "");
var __chatApp = make("div", "chat-app", __body);
var __footer = make("footer", "", __chatApp);
var __form = make("form", "chatForm", __footer);
var __input = make("textarea", "messageInput", __form);
var __fileInput = make("input", "messageFile", __form);
__fileInput.files = [];
var __fileChip = make("span", "fileChip", __form);
var __messages = make("div", "messages", __chatApp);
var __chip = make("div", "gbChatAskAbout", __footer, "gb-chat-ask");
__chip.hidden = true;
var __askText = make("span", "", __chip, "gb-chat-ask-text");
var __askAudience = make("span", "", __chip, "gb-chat-ask-audience");
var __askJump = make("button", "", __chip, "gb-chat-ask-jump");
var __askInsert = make("button", "", __chip, "gb-chat-ask-insert");
__askInsert.hidden = true;
var __askRemove = make("button", "", __chip, "gb-chat-ask-remove");
var __askStatus = make("span", "", __chip, "gb-chat-ask-status");
var __reviewHost = make("div", "", __body, "");
["vibeReviewStatus", "vibeReviewBefore", "vibeReviewAfter", "vibeReviewEmpty",
  "vibeReviewFile", "vibeReviewSnippet", "vibeReviewAsk", "vibeReviewChangeCount"].forEach(function (id) {
  var tag = id === "vibeReviewSnippet" ? "input" : (id === "vibeReviewAsk" ? "button" : "div");
  make(tag, id, __reviewHost);
});
var document = {
  body: __body,
  documentElement: make("html", "", null, ""),
  head: make("head", "head", null, ""),
  readyState: "complete",
  activeElement: null,
  _ids: {},
  getElementById: function (id) {
    if (id === "chat-app") return __chatApp;
    var all = [__body].concat(descendants(__body));
    for (var i = 0; i < all.length; i += 1) if (all[i].id === id) return all[i];
    return null;
  },
  createElement: function (tag) { return new FakeElement(tag); },
  createTextNode: function (text) { var node = new FakeElement("text"); node._text = String(text); return node; },
  querySelector: function (selector) {
    var all = descendants(__body);
    for (var i = 0; i < all.length; i += 1) if (matchesSelector(all[i], selector)) return all[i];
    return null;
  },
  querySelectorAll: function (selector) {
    return descendants(__body).filter(function (node) { return matchesSelector(node, selector); });
  },
  addEventListener: function (type, fn) { (__docListeners[type] = __docListeners[type] || []).push(fn); },
  removeEventListener: function (type, fn) {
    var list = __docListeners[type] || [];
    var index = list.indexOf(fn);
    if (index !== -1) list.splice(index, 1);
  },
  dispatchEvent: function (event) {
    event.target = event.target || document;
    (__docListeners[event.type] || []).slice().forEach(function (fn) { fn(event); });
    return true;
  },
  contains: function (node) { return !!node; }
};
globalThis.document = document;
globalThis.window = globalThis;
globalThis.addEventListener = function (type, fn) { (__winListeners[type] = __winListeners[type] || []).push(fn); };
globalThis.removeEventListener = function (type, fn) {
  var list = __winListeners[type] || [];
  var index = list.indexOf(fn);
  if (index !== -1) list.splice(index, 1);
};
globalThis.dispatchEvent = function (event) {
  event.target = event.target || globalThis;
  (__winListeners[event.type] || []).slice().forEach(function (fn) { fn(event); });
  return true;
};
globalThis.Event = function Event(type) { this.type = type; };
globalThis.CustomEvent = function CustomEvent(type, init) {
  this.type = type;
  this.detail = init && init.detail;
};
globalThis.setTimeout = function (fn) { __timers.push(fn); return __timers.length; };
globalThis.clearTimeout = function () {};
globalThis.setInterval = function () { return 0; };
globalThis.clearInterval = function () {};
globalThis.localStorage = {
  getItem: function (key) { return Object.prototype.hasOwnProperty.call(__storage, "l:" + key) ? __storage["l:" + key] : null; },
  setItem: function (key, value) { __storage["l:" + key] = String(value); },
  removeItem: function (key) { delete __storage["l:" + key]; }
};
globalThis.sessionStorage = {
  getItem: function (key) { return Object.prototype.hasOwnProperty.call(__storage, "s:" + key) ? __storage["s:" + key] : null; },
  setItem: function (key, value) { __storage["s:" + key] = String(value); },
  removeItem: function (key) { delete __storage["s:" + key]; }
};
globalThis.navigator = { language: "pt-BR" };
globalThis.location = { href: "http://localhost:3000/suite/desktop.html", origin: "http://localhost:3000", host: "localhost:3000", hostname: "localhost", protocol: "http:" };
globalThis.WebSocket = { OPEN: 1, CONNECTING: 0, CLOSING: 2, CLOSED: 3 };
globalThis.MessageType = { USER: 1 };
globalThis.ChatState = {
  selectedMentions: [], activeSwitchers: [], offlineQueue: [], currentBotId: "bot-1",
  currentUserId: "user-1", currentSessionId: "session-1", clientId: "client-1",
  botAccess: "allowed", isStreaming: false, streamingMessageId: null,
  pendingResponseAt: null, pendingText: "", pendingSend: null,
  reconnectAttempts: 0, maxReconnectAttempts: 5, projectCatalog: [],
  ws: { readyState: 1, send: function (raw) { __sent.push(JSON.parse(raw)); } }
};
globalThis.GBTurn = {
  SLOW_AFTER_MS: 12000,
  start: function (text) { __turns.push(text); },
  forceHide: function () {}
};
globalThis.notify = function (message, kind) { __notices.push({ message: String(message || ""), kind: kind || "" }); };
globalThis.addMessage = function (sender, text) { __bubbles.push({ sender: sender, text: text }); };
globalThis.setChatStatus = function (text) { __statuses.push(String(text || "")); };
globalThis.hideMentionDropdown = function () {};
globalThis.scrollToBottom = function () {};
globalThis.showThinkingIndicator = function () {};
globalThis.queueOfflineMessage = function (payload) { __queued.push(payload); };
globalThis.GBToasts = { show: function () {} };
globalThis.WindowManager = {
  openWindows: [],
  focus: function () {},
  toggleMinimize: function () {},
  openDeepLink: function () {}
};
globalThis.__getState = function () {
  return { sent: __sent, bubbles: __bubbles, notices: __notices, statuses: __statuses,
    queued: __queued, turns: __turns, input: __input, fileInput: __fileInput, fileChip: __fileChip };
};
globalThis.__resetConversation = function () {
  __sent.length = 0;
  __bubbles.length = 0;
  __notices.length = 0;
  __statuses.length = 0;
  __queued.length = 0;
  __turns.length = 0;
  __input.value = "";
  __fileInput.files = [];
  __fileInput.value = "";
  __fileChip.textContent = "";
  __fileChip.style.display = "";
};
globalThis.__setProject = function (name, id, branch) {
  __current.project = name;
  __current.id = id;
  __current.branch = branch;
  globalThis.currentProject = name;
  globalThis.currentProjectId = id;
};
globalThis.__flush = function (rounds) {
  var promise = Promise.resolve();
  for (var i = 0; i < (rounds || 10); i += 1) promise = promise.then(function () {});
  return promise;
};
globalThis.__current = __current;
globalThis.__setProject("Alpha", "proj-A", "main");
globalThis.currentProjectKind = "website";
globalThis.VibeRunContext = {
  projectName: function () { return __current.project; },
  projectId: function () { return __current.id; },
  branchName: function () { return __current.branch; },
  activeFile: function () { return "src/other.js"; }
};
globalThis.vibeApi = function (path) {
  if (String(path).indexOf("/api/git/status") === 0) {
    return Promise.resolve({ success: true, files: [{ file: "index.html" }, { file: "docs/a.txt" }] });
  }
  return Promise.resolve({
    success: true,
    diff: "@@ -1 +1 @@\n-const oldCode = \"<old>\";\n+const newCode = \"<new>\";\n"
  });
};
globalThis.GBIcons = { html: function () { return ""; } };
globalThis.GBOpen = { popup: function () { return { document: { body: {} }, location: {}, close: function () {} }; }, external: function () {} };
globalThis.FileReader = function FileReader() {
  this.result = null;
  this.error = null;
  this.onload = null;
  this.onerror = null;
};
globalThis.FileReader.prototype.readAsDataURL = function (file) {
  var self = this;
  return Promise.resolve().then(function () {
    if (file && file.unreadable) {
      self.error = new Error("NotReadableError");
      if (typeof self.onerror === "function") self.onerror();
      return;
    }
    self.result = "data:text/plain;base64," + (file && file.base64 ? file.base64 : "aGk=");
    if (typeof self.onload === "function") self.onload();
  });
};

var __lex = globalThis.__LEX_DATA__ || {};
var __fallback = globalThis.__FALLBACK_DATA__ || {};
function applyParams(text, params) {
  if (!params || typeof params !== "object") return String(text == null ? "" : text);
  return Object.keys(params).reduce(function (out, name) {
    var escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    var pattern = new RegExp("\\{\\s*\\$?\\s*" + escaped + "\\s*\\}", "g");
    return out.replace(pattern, function () { return String(params[name] == null ? "" : params[name]); });
  }, String(text == null ? "" : text));
}
globalThis.gbT = function (key, fallback, params) {
  var text;
  if (Object.prototype.hasOwnProperty.call(__lex, key)) text = __lex[key];
  else if (Object.prototype.hasOwnProperty.call(__fallback, key)) text = __fallback[key];
  else text = fallback == null ? key : fallback;
  if (text == null) text = fallback == null ? key : fallback;
  return applyParams(text, params);
};
globalThis.gbLogError = function () {};
"####;
