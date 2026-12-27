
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
  function tr(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }
  function readStored(key) {
    try { return localStorage.getItem(key) || ""; } catch (_) { return ""; }
  }
  function authToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        const token = window.GBSecurity.getToken();
        if (token) return token;
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        const token = window.GBSession.token();
        if (token) return token;
      }
    } catch (_) { /* shared session unavailable */ }
    return readStored("gb-access-token");
  }
  function cookieValue(name) {
    let cookie = "";
    try { cookie = String(document.cookie || ""); } catch (_) { return ""; }
    const parts = cookie.split(";");
    for (let i = 0; i < parts.length; i += 1) {
      const item = parts[i].trim();
      if (item.indexOf(name + "=") === 0) {
        try { return decodeURIComponent(item.slice(name.length + 1)); }
        catch (_) { return item.slice(name.length + 1); }
      }
    }
    return "";
  }
  function csrfToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
        const value = window.GBSecurity.getCsrfToken();
        if (value) return value;
      }
    } catch (_) { /* shared session unavailable */ }
    return cookieValue("csrf_token");
  }
  function hasHeader(headers, lowerName) {
    return Object.keys(headers).some(function (key) { return key.toLowerCase() === lowerName; });
  }
  function authHeaders(extra) {
    const headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      try {
        const built = window.GBSecurity.buildAuthHeaders(headers) || headers;
        // Several suite routes require the double-submit CSRF header for
        // cookie-authenticated writes. Keep it even when the shared helper is
        // unavailable or returns an incomplete header set.
        if (!hasHeader(built, "x-csrf-token")) {
          const csrf = csrfToken();
          if (csrf) built["X-CSRF-Token"] = csrf;
        }
        return built;
      } catch (_) { /* fall back to the local header builder */ }
    }
    const token = authToken();
    if (token && !hasHeader(headers, "authorization")) headers.Authorization = "Bearer " + token;
    const csrf = csrfToken();
    if (csrf && !hasHeader(headers, "x-csrf-token")) headers["X-CSRF-Token"] = csrf;
    return headers;
  }
  // getters keep labels in the current locale even when gbT loads late.
  const STATUSES = [
    { id: "todo", key: "plan-status-todo", fallback: "To do", color: "#64748b" },
    { id: "inprogress", key: "plan-status-inprogress", fallback: "In progress", color: "#3b82f6" },
    { id: "review", key: "plan-status-review", fallback: "In review", color: "#a855f7" },
    { id: "done", key: "plan-status-done", fallback: "Done", color: "#22c55e" }
  ].map(function (status) {
    return {
      id: status.id,
      color: status.color,
      get label() { return tr(status.key, status.fallback); }
    };
  });
  const PRIORITIES = [
    { id: "low", key: "plan-priority-low", fallback: "Low", color: "#94a3b8" },
    { id: "medium", key: "plan-priority-medium", fallback: "Medium", color: "#f59e0b" },
    { id: "high", key: "plan-priority-high", fallback: "High", color: "#f97316" },
    { id: "urgent", key: "plan-priority-urgent", fallback: "Urgent", color: "#ef4444" }
  ].map(function (priority) {
    return {
      id: priority.id,
      color: priority.color,
      get label() { return tr(priority.key, priority.fallback); }
    };
  });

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
    const locale = window.i18n && typeof window.i18n.getLocale === "function" ? window.i18n.getLocale() : undefined;
    return gbFormatDate(date, { locale: locale, day: "2-digit", month: "short", timeZone: "UTC" });
  }
  function clamp(n, lo, hi) { return Math.max(lo, Math.min(hi, n)); }

  function blankPlan() {
    return { id: DEFAULT_PLAN_ID, title: tr("plan-default-title", "My Plan"), tasks: [], members: [], createdAt: Date.now() };
  }

  const Store = {
    data: blankPlan(),
    loadState: "loading",
    serverState: "idle",
    serverErrorStatus: 0,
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
      // Deterministic sample fixture (4 tasks across every status/priority,
      // one overdue and one completed). Stable ids make reruns idempotent.
      this.data.tasks = [
        { id: "sample-4764-planning", title: tr("plan-sample-title-plan", "Initial planning"), status: "done", priority: "high", start: date(-14), end: date(-7), progress: 100, assignee: tr("plan-sample-owner-planner", "Planner"), tags: ["sample"], depends: [] },
        { id: "sample-4764-build", title: tr("plan-sample-title-build", "Build the Rust backend"), status: "inprogress", priority: "urgent", start: date(-10), end: date(-3), progress: 45, assignee: tr("plan-sample-owner-builder", "Builder"), tags: ["sample"], depends: [] },
        { id: "sample-4764-review", title: tr("plan-sample-title-review", "Review the board"), status: "review", priority: "medium", start: now, end: date(5), progress: 75, assignee: tr("plan-sample-owner-reviewer", "Reviewer"), tags: ["sample"], depends: [] },
        { id: "sample-4764-launch", title: tr("plan-sample-title-launch", "Launch checklist"), status: "todo", priority: "low", start: date(2), end: date(9), progress: 0, assignee: tr("plan-sample-owner-owner", "Owner"), tags: ["sample"], depends: [] }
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
