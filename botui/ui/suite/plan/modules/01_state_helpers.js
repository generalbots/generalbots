
if (window.GBAppLifecycle) GBAppLifecycle.begin("plan");

(function () {
  "use strict";
  const APP = "plan";
  const DEFAULT_PLAN_ID = "default";
  const STORAGE_PREFIX = "gb-plan-data";
  const SERVER_ID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
  // #4485 — desktop windows fetch plan.html and append its scripts after
  // DOMContentLoaded. Each mounted root gets one instance with its own scoped
  // selectors, subscriptions and teardown hooks so reopening or a second
  // window never duplicates handlers or overwrites the first window's state.
  const runtime = window.__gbPlanRuntime = window.__gbPlanRuntime || {
    instances: [],
    roots: typeof WeakMap === "function" ? new WeakMap() : null,
  };
  function findRoot() {
    const script = document.currentScript;
    if (script && typeof script.closest === "function") {
      const host = script.closest(".window-element, .window-element-glass, .window");
      if (host) {
        if (host.matches && host.matches('[data-gb-app="plan"]')) return host;
        const scoped = host.querySelector("#plan-app, [data-gb-app=\"plan\"]");
        if (scoped) return scoped;
      }
    }
    if (typeof document.querySelectorAll === "function") {
      const roots = document.querySelectorAll(".plan-app[data-gb-app=\"plan\"], #plan-app[data-gb-app=\"plan\"], [data-gb-app=\"plan\"]");
      if (roots && roots.length) return roots[roots.length - 1];
    }
    return null;
  }
  function instanceKey(node) {
    if (!node) return "";
    const host = node.closest && node.closest(".window-element, .window-element-glass, .window");
    if (host && host.id) return String(host.id).replace(/^window-/, "");
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") {
      const id = window.GBAppLifecycle.instanceId(node);
      if (id) return id;
    }
    return node.id || "";
  }
  const root = findRoot();
  const existing = root && runtime.roots && typeof runtime.roots.get === "function" ? runtime.roots.get(root) : null;
  if (existing && existing._modules && existing._modules.state) {
    window.__gbPlan = existing;
    return;
  }
  const key = instanceKey(root);
  if (root && runtime.instances) {
    runtime.instances.slice().forEach(function (inst) {
      if (inst !== existing && (inst.root === root || (key && inst.key === key))) inst.dispose();
    });
  }
  const app = {};
  window.__gbPlan = app;
  app.root = root;
  app.key = key;
  app._modules = app._modules || {};
  app._cleanup = app._cleanup || [];
  app._unsubscribers = app._unsubscribers || [];
  if (root && runtime.roots && typeof runtime.roots.set === "function") runtime.roots.set(root, app);
  if (runtime.instances.indexOf(app) === -1) runtime.instances.push(app);
  app.dispose = function () {
    if (app._disposed) return;
    app._disposed = true;
    app._unsubscribers.forEach(function (fn) { try { fn(); } catch (_) { /* teardown is best effort */ } });
    app._unsubscribers = [];
    app._cleanup.forEach(function (fn) { try { fn(); } catch (_) { /* teardown is best effort */ } });
    app._cleanup = [];
    const index = runtime.instances.indexOf(app);
    if (index >= 0) runtime.instances.splice(index, 1);
    if (root && runtime.roots && typeof runtime.roots.delete === "function") {
      try { runtime.roots.delete(root); } catch (_) { /* already gone */ }
    }
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.offDispose === "function" && key) {
      try { window.GBAppLifecycle.offDispose(key, app._disposeHook); } catch (_) { /* already gone */ }
    }
  };
  if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function" && key) {
    app._disposeHook = function () { app.dispose(); };
    window.GBAppLifecycle.onDispose(key, app._disposeHook);
  }
  // #3362 — the browser cache used to be one global key, so a second user or
  // tenant on the same browser opened the previous plan. Scope it by the
  // signed-in user and the workspace/bot the page was served for.
  function cacheScope() {
    let userId = "";
    try {
      const raw = localStorage.getItem("gb-user-data") || sessionStorage.getItem("gb-user-data");
      const user = raw ? JSON.parse(raw) : null;
      if (user) userId = user.id || user.sub || user.user_id || "";
    } catch (_) { userId = ""; }
    if (!userId && window.__GB_SESSION__) {
      const session = window.__GB_SESSION__;
      userId = session.user_id ||
        (session.user && (session.user.id || session.user.user_id)) || "";
    }
    const tenant = window.__SELECTED_BOT_NAME__ || window.__INITIAL_BOT_NAME__ || "default";
    return String(tenant) + ":" + String(userId || "anonymous");
  }
  function storageKey() { return STORAGE_PREFIX + ":" + cacheScope(); }
  function isServerPlanId(id) { return SERVER_ID_RE.test(String(id || "")); }
  function authToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (_) { /* shared session unavailable */ }
    return "";
  }
  function authHeaders(extra) {
    const headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      return window.GBSecurity.buildAuthHeaders(headers);
    }
    const token = authToken();
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }
  const STATUSES = [
    { id: "todo", label: "A Fazer", color: "#64748b" },
    { id: "inprogress", label: "Em Andamento", color: "#3b82f6" },
    { id: "review", label: "Em Revisão", color: "#a855f7" },
    { id: "done", label: "Concluído", color: "#22c55e" }
  ];
  const PRIORITIES = [
    { id: "low", label: "Baixa", color: "#94a3b8" },
    { id: "medium", label: "Média", color: "#f59e0b" },
    { id: "high", label: "Alta", color: "#f97316" },
    { id: "urgent", label: "Urgente", color: "#ef4444" }
  ];

  const scope = root || document;
  function $(s, r) {
    const node = r || scope;
    return node && typeof node.querySelector === "function" ? node.querySelector(s) : null;
  }
  function $$(s, r) {
    const node = r || scope;
    return node && typeof node.querySelectorAll === "function" ? Array.from(node.querySelectorAll(s)) : [];
  }
  function el(tag, attrs, children) {
    const n = document.createElement(tag);
    if (attrs) for (const k in attrs) {
      if (k === "style" && typeof attrs[k] === "object") Object.assign(n.style, attrs[k]);
      else if (k === "class") n.className = attrs[k];
      else if (k === "data" && typeof attrs[k] === "object") for (const dk in attrs[k]) n.dataset[dk] = attrs[k][dk];
      else if (k.startsWith("on") && typeof attrs[k] === "function") n.addEventListener(k.slice(2), attrs[k]);
      else n.setAttribute(k, attrs[k]);
    }
    if (children != null) {
      const list = Array.isArray(children) ? children : [children];
      // #3992 — a calendar number (and 0 in particular) is not a Node; text
      // children become text nodes and real Nodes are appended untouched.
      list.forEach(function (c) {
        if (c == null) return;
        const isNode = typeof c === "object" && typeof c.nodeType === "number";
        n.appendChild(isNode ? c : document.createTextNode(String(c)));
      });
    }
    return n;
  }
  function uid() { return "t_" + Math.random().toString(36).slice(2, 10); }
  // #4487 — Plan task start/end are civil dates stored as 12:00 UTC. Noon UTC
  // keeps the same calendar day across negative and positive local offsets
  // (UTC-11 through UTC+11), and UTC arithmetic avoids DST 23/25-hour days.
  function pad2(n) { return n < 10 ? "0" + n : String(n); }

  function civilParts(timestamp) {
    if (timestamp == null || timestamp === "") return null;
    const date = new Date(timestamp);
    if (isNaN(date.getTime())) return null;
    return { year: date.getUTCFullYear(), month: date.getUTCMonth(), day: date.getUTCDate() };
  }

  function civilDate(timestamp) {
    const parts = civilParts(timestamp);
    return parts ? Date.UTC(parts.year, parts.month, parts.day, 12, 0, 0, 0) : timestamp;
  }

  function dateInputValue(timestamp) {
    const parts = civilParts(timestamp);
    if (!parts) return "";
    return parts.year + "-" + pad2(parts.month + 1) + "-" + pad2(parts.day);
  }

  function parseDateInput(value, current) {
    const text = String(value == null ? "" : value).trim();
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text);
    if (!match) return current;
    if (current != null && dateInputValue(current) === text) return current;
    const parsed = Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]), 12, 0, 0, 0);
    return isNaN(parsed) ? current : parsed;
  }

  function startOfDay(timestamp) {
    const parts = civilParts(timestamp);
    return parts ? Date.UTC(parts.year, parts.month, parts.day, 12, 0, 0, 0) : timestamp;
  }

  function today() {
    const now = new Date();
    return Date.UTC(now.getFullYear(), now.getMonth(), now.getDate(), 12, 0, 0, 0);
  }

  function addDays(timestamp, count) {
    const parts = civilParts(timestamp);
    if (!parts) return timestamp;
    return Date.UTC(parts.year, parts.month, parts.day + count, 12, 0, 0, 0);
  }

  function dayNumber(timestamp) {
    const parts = civilParts(timestamp);
    if (!parts) return NaN;
    return Math.round(Date.UTC(parts.year, parts.month, parts.day) / 86400000);
  }

  function daysBetween(a, b) { return dayNumber(b) - dayNumber(a); }

  function timelineBounds(tasks, currentDay = today()) {
    let start = currentDay;
    let end = addDays(currentDay, 30);
    for (const task of tasks) {
      const taskStart = task.start ?? currentDay;
      start = Math.min(start, taskStart);
      end = Math.max(end, task.end ?? addDays(taskStart, 1));
    }
    return { start: startOfDay(start), totalDays: Math.max(7, daysBetween(start, end) + 4) };
  }

  function fmtDate(ts) {
    if (!ts) return "—";
    const parts = civilParts(ts);
    if (!parts) return "—";
    const date = new Date(Date.UTC(parts.year, parts.month, parts.day, 12, 0, 0, 0));
    return gbFormatDate(date, { locale: "pt-BR", day: "2-digit", month: "short", timeZone: "UTC" });
  }
  function clamp(n, lo, hi) { return Math.max(lo, Math.min(hi, n)); }

  function blankPlan() {
    return { id: DEFAULT_PLAN_ID, title: "Meu Plano", tasks: [], members: [], createdAt: Date.now() };
  }

  const Store = {
    data: blankPlan(),
    loadState: "loading",
    serverState: "idle",
    firstUse: false,
    listeners: [],
    load: function () {
      this.loadState = "loading";
      this.firstUse = false;
      this.data = blankPlan();
      let raw = null;
      try {
        raw = localStorage.getItem(storageKey());
      } catch (error) {
        this.markUnreadable(error);
        return;
      }
      if (raw === null || raw === undefined) {
        this.loadState = "ready";
        this.firstUse = true;
        return;
      }
      let saved = null;
      try {
        saved = JSON.parse(raw);
      } catch (error) {
        this.markUnreadable(error);
        return;
      }
      if (!saved || typeof saved !== "object" || !Array.isArray(saved.tasks)) {
        this.markUnreadable(new Error("Invalid saved plan"));
        return;
      }
      this.data = saved;
      this.loadState = "ready";
    },
    markUnreadable: function (error) {
      this.loadState = "unreadable";
      if (window.gbLogError) window.gbLogError(error, "plan.load");
      else console.error("plan.load", error);
    },
    save: function () {
      if (this.loadState === "unreadable") return;
      try { localStorage.setItem(storageKey(), JSON.stringify(this.data)); } catch (_) { window.gbLogError ? gbLogError(_, "save") : console.error("save", _); }
    },
    seed: function () {
      if (this.loadState !== "ready" || !Array.isArray(this.data.tasks) || this.data.tasks.length) return false;
      const now = today();
      const date = (offset) => addDays(now, offset);
      this.data.tasks = [
        { id: uid(), title: "Planejamento inicial", status: "done", priority: "high", start: date(-14), end: date(-7), progress: 100, assignee: "Ana", tags: ["planejamento"], depends: [] },
        { id: uid(), title: "Setup do servidor", status: "done", priority: "high", start: date(-7), end: date(-2), progress: 100, assignee: "Bruno", tags: ["infra"], depends: [] },
        { id: uid(), title: "Backend Rust", status: "inprogress", priority: "high", start: date(-2), end: date(10), progress: 45, assignee: "Carla", tags: ["backend", "rust"], depends: [] },
        { id: uid(), title: "Frontend HTMX", status: "inprogress", priority: "medium", start: now, end: date(8), progress: 30, assignee: "Diego", tags: ["frontend"], depends: [] },
        { id: uid(), title: "Integração Zitadel", status: "todo", priority: "high", start: date(3), end: date(12), progress: 0, assignee: "Ana", tags: ["auth"], depends: [] },
        { id: uid(), title: "Testes E2E", status: "todo", priority: "medium", start: date(10), end: date(18), progress: 0, assignee: "Bruno", tags: ["qa"], depends: [] },
        { id: uid(), title: "Deploy produção", status: "review", priority: "urgent", start: date(16), end: date(20), progress: 80, assignee: "Carla", tags: ["deploy"], depends: [] }
      ];
      this.firstUse = false;
      this.notify();
      return true;
    },
    applySample: function () {
      if (this.loadState !== "ready") return false;
      if (!Array.isArray(this.data.tasks) || this.data.tasks.length) return false;
      this.seed();
      return true;
    },
    reset: function () {
      this.data = blankPlan();
      this.loadState = "ready";
      this.firstUse = true;
      this.notify();
    },
    subscribe: function (fn) {
      if (this.listeners.indexOf(fn) === -1) this.listeners.push(fn);
      const self = this;
      return function () { self.listeners = self.listeners.filter(function (l) { return l !== fn; }); };
    },
    notify: function () {
      this.listeners.slice().forEach(function (l) { l(this.data); }.bind(this));
      this.save();
    },
    addTask: function (task) { this.data.tasks.push(task); this.notify(); },
    updateTask: function (id, patch) {
      const t = this.data.tasks.find(function (t) { return t.id === id; });
      if (t) { Object.assign(t, patch); this.notify(); }
    },
    removeTask: function (id) {
      this.data.tasks = this.data.tasks.filter(function (t) { return t.id !== id; });
      this.notify();
    }
  };

  const View = { current: "kanban" };

  app._modules.state = true;
  Object.assign(app, { APP, DEFAULT_PLAN_ID, isServerPlanId, authToken, authHeaders, STATUSES, PRIORITIES, $, $$, el, uid, today, addDays, fmtDate, daysBetween, timelineBounds, clamp, civilDate, dateInputValue, parseDateInput, startOfDay, Store, View });
})();
