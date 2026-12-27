// #4301 — make the direct Tasks route usable without the desktop shell.
// The desktop shell already loads htmx + the window wrapper; when tasks.html is
// opened directly, install those pieces and render the task list from the
// JSON API/store even if htmx is missing, slow or blocked.
(function (window, document) {
  "use strict";
  if (window.__gbTasksStandaloneBoot) return;
  window.__gbTasksStandaloneBoot = true;

  var HTMX_SRC = "/suite/js/vendor/htmx.min.js";
  var HTMX_AUTH_SRC = "/suite/js/htmx-auth.js?v=2";
  var FALLBACK_DELAY = 250;
  var apiSeq = 0;
  var fallbackTimer = null;

  function later(fn, ms) {
    if (typeof window.setTimeout === "function") return window.setTimeout(fn, ms);
    if (typeof setTimeout === "function") return setTimeout(fn, ms);
    return 0;
  }

  function warn(message, error) {
    var log = typeof window.gbLog === "object" && window.gbLog ? window.gbLog : null;
    if (log && typeof log.warn === "function") {
      try { log.warn(message, error || ""); return; } catch (_error) { /* fall through */ }
    }
    if (window.console && typeof console.warn === "function") console.warn(message, error || "");
  }

  function ensureRoot() {
    if (document.getElementById && !document.getElementById("window-tasks")) {
      var app = document.querySelector ? document.querySelector('[data-gb-app="tasks"]') : null;
      if (app) app.id = "window-tasks";
    }
    if (typeof window.gbLog !== "function") {
      window.gbLog = { debug: function () {}, info: function () {}, warn: function () {}, error: function () {} };
    }
    var states = document.querySelectorAll ? document.querySelectorAll("body > .gb-state") : [];
    Array.prototype.forEach.call(states || [], function (node) {
      if (!node) return;
      if (node.style) node.style.display = "none";
      if (typeof node.setAttribute === "function") node.setAttribute("aria-hidden", "true");
    });
  }

  function getList() {
    var list = document.getElementById ? document.getElementById("task-list") : null;
    if (!list && document.querySelector) list = document.querySelector("#task-list");
    return list;
  }

  function translate() {
    if (typeof window.gbT === "function") {
      return function (key, fallback) {
        try { return window.gbT(key, fallback); } catch (_error) { return fallback; }
      };
    }
    return function (_key, fallback) { return fallback; };
  }

  function escapeHtml(value) {
    var shared = window.GBShared && window.GBShared.html;
    if (shared && typeof shared.escape === "function") {
      try { return shared.escape(value); } catch (_error) { /* fall through */ }
    }
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function requestHeaders(extra) {
    var base = Object.assign({}, extra || {});
    if (typeof window.authHeaders === "function") {
      try { return window.authHeaders(base); } catch (_error) { /* fall through */ }
    }
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      try { base = window.GBShared.auth.headers(base); } catch (_error) { /* keep base */ }
    }
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      try { base = window.GBSecurity.buildAuthHeaders(base); } catch (_error) { /* keep base */ }
    } else {
      var token = window.GBSession && typeof window.GBSession.token === "string"
        ? window.GBSession.token : "";
      if (token && !base.Authorization) base.Authorization = "Bearer " + token;
    }
    var hasCsrf = Object.keys(base).some(function (key) { return key.toLowerCase() === "x-csrf-token"; });
    if (!hasCsrf) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) {
        try { base["X-CSRF-Token"] = decodeURIComponent(match[1]); } catch (_error) { base["X-CSRF-Token"] = match[1]; }
      }
    }
    return base;
  }

  function isHtmxReady() {
    return !!(window.htmx && typeof window.htmx.process === "function");
  }

  function stateStore() {
    if (!window.TasksState || typeof window.TasksState !== "object") {
      window.TasksState = {
        selectedTaskId: null,
        currentFilter: "complete",
        tasks: [],
        wsConnection: null,
        agentLogPaused: false,
        selectedItemType: "task",
        loadingTaskId: null,
        editingTaskId: null,
      };
    }
    if (!Array.isArray(window.TasksState.tasks)) window.TasksState.tasks = [];
    return window.TasksState;
  }

  function extractTasks(payload) {
    if (Array.isArray(payload)) return payload;
    if (payload && Array.isArray(payload.tasks)) return payload.tasks;
    if (payload && payload.data) return extractTasks(payload.data);
    return [];
  }

  function statusClass(status) {
    switch (String(status || "").toLowerCase()) {
      case "in_progress":
      case "in-progress":
      case "active":
      case "running":
        return "in-progress";
      case "done":
      case "complete":
      case "completed":
      case "resolved":
        return "complete";
      case "paused":
      case "on_hold":
        return "paused";
      case "blocked":
      case "awaiting":
      case "pending_approval":
        return "blocked";
      default:
        return "todo";
    }
  }

  function isDoneStatus(status) {
    return ["done", "complete", "completed", "resolved"].indexOf(String(status || "").toLowerCase()) !== -1;
  }

  function dueState(task) {
    var status = String(task && task.status || "").toLowerCase();
    if (["done", "complete", "completed", "resolved", "cancelled", "canceled"].indexOf(status) !== -1) return "";
    var due = task && task.due_date ? new Date(task.due_date) : null;
    if (!due || isNaN(due.getTime())) return "";
    var diff = due.getTime() - Date.now();
    if (diff < 0) return "overdue";
    if (diff <= 24 * 60 * 60 * 1000) return "due-soon";
    return "";
  }

  function taskCardMarkup(task) {
    var id = escapeHtml(task && task.id != null ? task.id : "");
    var status = String(task && task.status ? task.status : "todo");
    var cls = statusClass(status);
    var title = escapeHtml(task && task.title ? task.title : "Untitled task");
    var priority = escapeHtml(task && task.priority ? task.priority : "");
    var progress = Number(task && task.progress != null ? task.progress : 0);
    if (!isFinite(progress)) progress = 0;
    progress = Math.max(0, Math.min(100, Math.round(progress)));
    var due = dueState(task);
    var cardClass = "task-card " + cls;
    if (task && task.parent_id) cardClass += " task-card-subtask";
    if (due) cardClass += " " + due;
    var parentAttr = task && task.parent_id
      ? ' data-parent-id="' + escapeHtml(task.parent_id) + '"' : "";
    var t = translate();
    var dueBadge = due === "overdue"
      ? '<span class="task-due-badge overdue">' + escapeHtml(t("billing-overdue", "Overdue")) + '</span>'
      : due === "due-soon"
        ? '<span class="task-due-badge due-soon">' + escapeHtml(t("tasks-due-soon", "Due soon")) + '</span>'
        : "";
    var completeAction = isDoneStatus(status)
      ? '<button class="task-action-btn" title="Reopen" onclick="event.stopPropagation(); reopenTask(\'' + id + '\')">↩</button>'
      : '<button class="task-action-btn" title="Complete" onclick="event.stopPropagation(); completeTask(\'' + id + '\')">✓</button>';
    var desc = task && task.description
      ? '<div class="task-card-subtitle" style="padding:0 12px 8px;color:var(--text-secondary);font-size:12px">' + escapeHtml(task.description) + '</div>'
      : "";
    return '<div class="' + cardClass + '" data-task-id="' + id + '"' + parentAttr + ' onclick="selectTask(\'' + id + '\')">' +
      '<div class="task-card-header"><span class="task-card-icon">📋</span><span class="task-card-title">' + title + '</span></div>' +
      '<div class="task-card-meta"><span class="task-card-status ' + cls + '">' + escapeHtml(status) + '</span>' +
      '<span class="task-card-priority">' + priority + '</span>' + dueBadge + '</div>' +
      '<div class="task-card-progress"><div class="task-progress-bar"><div class="task-progress-fill" style="width:' + progress + '%"></div></div>' +
      '<span class="task-progress-percent">' + progress + '%</span></div>' +
      '<div class="task-card-actions"><button class="task-action-btn" title="Edit" onclick="event.stopPropagation(); editTask(\'' + id + '\')">✏️</button>' +
      completeAction + '<button class="task-action-btn" title="Delete" onclick="event.stopPropagation(); deleteTask(\'' + id + '\')">🗑</button></div>' +
      '</div>' + desc;
  }

  function renderEmpty(list) {
    if (!list) return;
    var t = translate();
    list.innerHTML = '<div class="empty-state task-list-empty" data-gb-task-state="empty" data-gb-states-block="empty" role="status" aria-live="polite">' +
      '<p class="empty-state-title">' + escapeHtml(t("tasks-state-empty-title", "No tasks yet")) + '</p>' +
      '<p class="empty-state-message">' + escapeHtml(t("tasks-state-empty-desc", "Describe what you need done in the box above and the assistant turns it into a task.")) + '</p>' +
      '</div>';
    if (list.setAttribute) list.setAttribute("aria-busy", "false");
  }

  function renderError(list, status) {
    if (!list) return;
    var t = translate();
    var message = status === 401 || status === 403
      ? t("tasks-sign-in-to-load", "Sign in to load tasks.")
      : t("tasks-load-error", "Could not load tasks.");
    if (status && status !== 401 && status !== 403) message += " (" + status + ")";
    list.innerHTML = '<div class="loading-state task-list-error" data-gb-task-state="error" role="alert" aria-live="assertive">' +
      '<p>' + escapeHtml(message) + '</p>' +
      '<button type="button" class="btn-secondary" data-gb-tasks-retry>' + escapeHtml(t("gb-state-retry", "Try again")) + '</button>' +
      '</div>';
    if (list.setAttribute) list.setAttribute("aria-busy", "false");
  }

  function highlightSelected(list) {
    var store = stateStore();
    var selectedId = store.selectedTaskId ? String(store.selectedTaskId).toLowerCase() : "";
    if (!selectedId || !list || typeof list.querySelectorAll !== "function") return;
    Array.prototype.forEach.call(list.querySelectorAll(".task-card"), function (card) {
      var id = card && typeof card.getAttribute === "function" ? card.getAttribute("data-task-id") : "";
      if (String(id || "").toLowerCase() === selectedId && card.classList) card.classList.add("selected");
    });
  }

  function renderTasks(tasks) {
    var items = extractTasks(tasks);
    stateStore().tasks = items.slice();
    var list = getList();
    if (!list) return items;
    if (list.setAttribute) list.setAttribute("aria-busy", "false");
    if (!items.length) {
      renderEmpty(list);
    } else {
      list.innerHTML = items.map(taskCardMarkup).join("");
      highlightSelected(list);
    }
    return items;
  }

  function renderFromStore() {
    var store = stateStore();
    if (!store.tasks.length) return false;
    renderTasks(store.tasks);
    return true;
  }

  function hasSettledList(list) {
    if (!list) return false;
    if (typeof list.querySelector === "function") {
      try {
        if (list.querySelector(".task-card") || list.querySelector("[data-gb-task-state]") ||
            list.querySelector(".tw-task-list-empty") || list.querySelector("[data-gb-states-block]")) {
          return true;
        }
      } catch (_error) { /* fall through to string check */ }
    }
    var html = typeof list.innerHTML === "string" ? list.innerHTML : "";
    return html.indexOf("task-card") !== -1 || html.indexOf("data-gb-task-state") !== -1 ||
      html.indexOf("tw-task-list-empty") !== -1 || html.indexOf("data-gb-states-block") !== -1;
  }

  function loadTasksFromApi() {
    var list = getList();
    var seq = ++apiSeq;
    var PromiseCtor = window.Promise || (typeof Promise !== "undefined" ? Promise : null);
    var fetchFn = window.fetch || (typeof fetch === "function" ? fetch : null);
    if (!PromiseCtor) {
      renderError(list, 0);
      return null;
    }
    if (!fetchFn) {
      renderError(list, 0);
      return PromiseCtor.resolve([]);
    }
    if (list && list.setAttribute && !hasSettledList(list)) list.setAttribute("aria-busy", "true");
    return PromiseCtor.resolve(fetchFn("/api/tasks", {
      method: "GET",
      credentials: "same-origin",
      headers: requestHeaders({ Accept: "application/json", "X-Requested-With": "XMLHttpRequest" }),
    })).then(function (response) {
      if (!response || !response.ok) {
        var error = new Error("HTTP " + (response && response.status ? response.status : 0));
        error.status = response && response.status ? response.status : 0;
        throw error;
      }
      return response.json();
    }).then(function (payload) {
      if (seq !== apiSeq) return [];
      var tasks = extractTasks(payload);
      renderTasks(tasks);
      return tasks;
    }).catch(function (error) {
      if (seq !== apiSeq) return [];
      var status = error && error.status ? error.status : 0;
      var current = getList();
      if (current) renderError(current, status);
      warn("Tasks standalone API fallback failed:", error);
      return [];
    });
  }

  function bindRetry() {
    var list = getList();
    if (!list || list.__gbTasksRetryBound || typeof list.addEventListener !== "function") return;
    list.__gbTasksRetryBound = true;
    list.addEventListener("click", function (event) {
      var node = event && event.target;
      while (node && node !== list) {
        if (node.getAttribute && node.getAttribute("data-gb-tasks-retry") !== null) {
          if (event.preventDefault) event.preventDefault();
          loadTasksFromApi();
          return;
        }
        node = node.parentNode;
      }
    });
  }

  function loadScript(src, timeoutMs) {
    var PromiseCtor = window.Promise || (typeof Promise !== "undefined" ? Promise : null);
    if (!PromiseCtor) return PromiseCtor;
    return new PromiseCtor(function (resolve) {
      var settled = false;
      function done() {
        if (settled) return;
        settled = true;
        resolve();
      }
      var existing = document.querySelector ? document.querySelector('script[src="' + src + '"]') : null;
      if (existing) {
        if (existing.getAttribute && existing.getAttribute("data-gb-loaded") === "1") { done(); return; }
        if (typeof existing.addEventListener === "function") {
          existing.addEventListener("load", done, { once: true });
          existing.addEventListener("error", done, { once: true });
        }
        later(done, timeoutMs || 2500);
        return;
      }
      var host = document.head || document.documentElement;
      if (!host || typeof document.createElement !== "function" || typeof host.appendChild !== "function") {
        done();
        return;
      }
      var script = document.createElement("script");
      script.src = src;
      script.async = true;
      script.onload = function () {
        try { if (typeof script.setAttribute === "function") script.setAttribute("data-gb-loaded", "1"); } catch (_error) { /* ignore */ }
        done();
      };
      script.onerror = function () {
        warn("Tasks standalone could not load " + src);
        done();
      };
      later(done, timeoutMs || 2500);
      try { host.appendChild(script); } catch (_error) { done(); }
    });
  }

  function ensureHtmx() {
    var PromiseCtor = window.Promise || (typeof Promise !== "undefined" ? Promise : null);
    if (isHtmxReady()) return PromiseCtor ? PromiseCtor.resolve(true) : null;
    if (!PromiseCtor) return null;
    return loadScript(HTMX_SRC, 2500).then(function () {
      if (!isHtmxReady()) return false;
      return loadScript(HTMX_AUTH_SRC, 1500).then(function () { return isHtmxReady(); });
    }).catch(function () { return isHtmxReady(); });
  }

  function processPage() {
    ensureRoot();
    if (isHtmxReady()) {
      try { window.htmx.process(document.body); } catch (error) { /* list fallback still runs */ }
    }
    var list = getList();
    if (!list || !hasSettledList(list)) {
      if (typeof window.syncTaskFilters === "function") {
        try { window.syncTaskFilters(); } catch (error) { /* list fallback still runs */ }
      }
    }
  }

  function boot() {
    ensureRoot();
    bindRetry();
    if (!renderFromStore()) {
      var list = getList();
      if (list && !hasSettledList(list)) {
        if (typeof window.syncTaskFilters === "function") {
          try { window.syncTaskFilters(); } catch (error) { /* JSON fallback below */ }
          if (fallbackTimer && typeof window.clearTimeout === "function") window.clearTimeout(fallbackTimer);
          fallbackTimer = later(function () {
            fallbackTimer = null;
            var current = getList();
            if (current && !hasSettledList(current)) loadTasksFromApi();
          }, FALLBACK_DELAY);
        } else {
          loadTasksFromApi();
        }
      }
    }
    if (isHtmxReady()) {
      later(processPage, 0);
      return;
    }
    var pending = ensureHtmx();
    if (pending && typeof pending.then === "function") {
      pending.then(function (ready) { if (ready) processPage(); });
    }
  }

  window.GBTasksStandalone = {
    boot: boot,
    processPage: processPage,
    renderTasks: renderTasks,
    renderFromStore: renderFromStore,
    loadTasks: loadTasksFromApi,
    renderEmpty: renderEmpty,
    renderError: renderError,
    getState: stateStore,
    ensureHtmx: ensureHtmx,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window, document);
