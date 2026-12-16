
if (window.GBAppLifecycle) GBAppLifecycle.begin("plan");


(function (app) {
  "use strict";
  const APP = "plan";
  const DEFAULT_PLAN_ID = "default";
  const STORAGE_PREFIX = "gb-plan-data";
  const SERVER_ID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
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

  function $(s, r) { return (r || document).querySelector(s); }
  function $$(s, r) { return Array.from((r || document).querySelectorAll(s)); }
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
  function startOfDay(timestamp) {
    const date = new Date(timestamp);
    date.setHours(0, 0, 0, 0);
    return date.getTime();
  }

  function today() { return startOfDay(Date.now()); }

  // Day offsets are calendar days, never 86 400 000 ms: a local day lasts 23
  // or 25 hours across a daylight-saving transition, so adding milliseconds
  // can leave a due date on the start day.
  function addDays(timestamp, count) {
    const date = new Date(timestamp);
    date.setDate(date.getDate() + count);
    return date.getTime();
  }

  // Compare local civil dates as UTC day numbers before subtracting. Saved
  // timestamps may sit at noon, and local days are not always 24 hours long.
  function dayNumber(timestamp) {
    const date = new Date(timestamp);
    const civil = new Date(0);
    return civil.setUTCFullYear(date.getFullYear(), date.getMonth(), date.getDate()) / 86400000;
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

  function fmtDate(ts) { if (!ts) return "—"; const d = new Date(ts); return gbFormatDate(d, { locale: "pt-BR", day: "2-digit", month: "short" }); }
  function clamp(n, lo, hi) { return Math.max(lo, Math.min(hi, n)); }

  function blankPlan() {
    return { id: DEFAULT_PLAN_ID, title: "Meu Plano", tasks: [], members: [], createdAt: Date.now() };
  }

  const Store = {
    data: blankPlan(),
    loadState: "loading",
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
    subscribe: function (fn) { this.listeners.push(fn); return function () { this.listeners = this.listeners.filter(function (l) { return l !== fn; }); }.bind(this); },
    notify: function () { this.listeners.forEach(function (l) { l(this.data); }.bind(this)); this.save(); },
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

  Object.assign(app, { APP, DEFAULT_PLAN_ID, isServerPlanId, authToken, authHeaders, STATUSES, PRIORITIES, $, $$, el, uid, today, addDays, fmtDate, daysBetween, timelineBounds, clamp, Store, View });
})(window.__gbPlan = window.__gbPlan || {});
