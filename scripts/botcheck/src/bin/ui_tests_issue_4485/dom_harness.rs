pub const HARNESS: &str = r####"
var __lsMap = new Map();
var __ssMap = new Map();
var __storageWrites = [];
function __makeStorage(map) {
  return {
    getItem: function (key) { key = String(key); return map.has(key) ? map.get(key) : null; },
    setItem: function (key, value) {
      key = String(key); value = String(value);
      if (map === __lsMap) __storageWrites.push({ key: key, value: value });
      map.set(key, value);
    },
    removeItem: function (key) { map.delete(String(key)); },
    clear: function () { map.clear(); }
  };
}
var localStorage = __makeStorage(__lsMap);
var sessionStorage = __makeStorage(__ssMap);
var __winListeners = {};
var __online = true;
var __fetchCalls = [];
var __collabConnects = 0;
var __collabDisconnects = 0;
function __winAdd(type, fn) {
  (__winListeners[type] = __winListeners[type] || []).push(fn);
}
function __winRemove(type, fn) {
  var list = __winListeners[type] || [];
  var index = list.indexOf(fn);
  if (index >= 0) list.splice(index, 1);
}
function __winDispatch(event) {
  if (!event) return true;
  var list = (__winListeners[event.type] || []).slice();
  for (var i = 0; i < list.length; i++) list[i].call(window, event);
  return true;
}
function __winListenerCount(type) {
  if (type) return (__winListeners[type] || []).length;
  var total = 0;
  Object.keys(__winListeners).forEach(function (name) { total += __winListeners[name].length; });
  return total;
}
var window = globalThis;
window.window = window;
window.addEventListener = __winAdd;
window.removeEventListener = __winRemove;
window.dispatchEvent = __winDispatch;
window.localStorage = localStorage;
window.sessionStorage = sessionStorage;
var console = { log: function () {}, warn: function () {}, error: function () {}, info: function () {}, debug: function () {} };
window.console = console;
var setTimeout = function () { return 0; };
var clearTimeout = function () {};
var setInterval = function () { return 0; };
var clearInterval = function () {};
window.setTimeout = setTimeout;
window.clearTimeout = clearTimeout;
function Blob(parts, options) { this.parts = parts; this.options = options; }
var URL = { createObjectURL: function () { return "blob:plan"; }, revokeObjectURL: function () {} };
window.Blob = Blob;
window.URL = URL;

function documentStub() { return createDocument(); }
var document = documentStub();
window.document = document;

function fetch(url, init) {
  var target = String(url);
  var method = init && init.method ? String(init.method) : "GET";
  var body = null;
  if (init && init.body) {
    try { body = JSON.parse(String(init.body)); } catch (_) { body = String(init.body); }
  }
  __fetchCalls.push({ url: target, method: method, body: body });
  if (!__online) return Promise.reject(new Error("offline"));
  if (target === "/api/plan") {
    return Promise.resolve({
      ok: true, status: 200,
      json: function () { return Promise.resolve({ ok: true, plan: { id: SERVER_ID } }); }
    });
  }
  if (target === "/api/plan/task") {
    return Promise.resolve({
      ok: true, status: 200,
      json: function () { return Promise.resolve({ ok: true, task: { id: "t_created", title: "Created" } }); }
    });
  }
  if (target === "/api/plan/task/update") {
    return Promise.resolve({
      ok: true, status: 200,
      json: function () { return Promise.resolve({ ok: true, task: { id: "t_updated" } }); }
    });
  }
  if (target.indexOf("/api/plan/") === 0) {
    return Promise.resolve({
      ok: true, status: 200,
      json: function () { return Promise.resolve({ ok: true, plan: { id: SERVER_ID } }); }
    });
  }
  return Promise.resolve({ ok: true, status: 200, json: function () { return Promise.resolve({ ok: true }); } });
}
window.fetch = fetch;
window.gbT = function (key, fallback) { return fallback || key; };
window.gbFormatDate = function () { return "date"; };
window.gbLogError = function () {};
window.GBModal = {
  alert: function () { return Promise.resolve(); },
  confirm: function (message, second) {
    if (typeof second === "function") { second(); return true; }
    return Promise.resolve(true);
  },
  prompt: function () { return "add QA steps"; }
};
window.GBCollab = {
  connect: function (opts) { __collabConnects += 1; this.opts = opts; },
  disconnect: function () { __collabDisconnects += 1; },
  isConnected: function () { return false; },
  send: function () {}
};
window.GBIcons = { html: function () { return ""; } };

var SERVER_ID = "12345678-1234-1234-1234-123456789012";
var CACHE_KEY = "gb-plan-data:default:anonymous";

function __resetEnv() {
  if (window.__gbPlanRuntime && window.__gbPlanRuntime.instances) {
    window.__gbPlanRuntime.instances.slice().forEach(function (inst) {
      try { if (inst && inst.dispose) inst.dispose(); } catch (_) { /* dispose best effort */ }
    });
  }
  window.__gbPlanRuntime = null;
  window.__gbPlan = null;
  window.PlanStore = null;
  window.PlanView = null;
  window.PlanMove = null;
  document = documentStub();
  window.document = document;
  document.readyState = "complete";
  __winListeners = {};
  __lsMap.clear();
  __ssMap.clear();
  __storageWrites.length = 0;
  __fetchCalls.length = 0;
  __online = true;
  __collabConnects = 0;
  __collabDisconnects = 0;
}

function mountWindow(id, options) {
  var opts = options || {};
  document.readyState = opts.readyState || "complete";
  var win = document.createElement("div");
  win.className = "window-element-glass";
  win.id = "window-" + id;
  document.body.appendChild(win);
  var body = document.createElement("div");
  body.className = "window-body-glass";
  body.id = "window-body-" + id;
  win.appendChild(body);
  var content = document.createElement("div");
  content.className = "gb-window-content";
  body.appendChild(content);
  content.innerHTML = __PLAN_HTML__;
  var root = content.querySelector("#plan-app") || content.querySelector('[data-gb-app="plan"]');
  var script = document.createElement("script");
  content.appendChild(script);
  document.currentScript = script;
  if (opts.beforeModules) opts.beforeModules(root);
  for (var i = 0; i < __PLAN_MODULES__.length; i++) {
    (0, eval)(__PLAN_MODULES__[i]);
  }
  document.currentScript = null;
  var app = window.__gbPlanRuntime && window.__gbPlanRuntime.roots
    ? window.__gbPlanRuntime.roots.get(root) : null;
  return { id: id, win: win, body: body, content: content, root: root, script: script, app: app };
}

async function __flush(turns) {
  var count = turns || 8;
  for (var i = 0; i < count; i++) await Promise.resolve();
}
"####;
