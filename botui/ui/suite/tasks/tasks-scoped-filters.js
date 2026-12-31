(function () {
  "use strict";

  function root() {
    return document.getElementById("window-tasks") || document;
  }

  function byId(id) {
    return document.getElementById(id);
  }

  var listPollTimer = null;
  var listFallbackTimer = null;
  var listRequestSeq = 0;
  var statsRequestSeq = 0;

  /* #3671 — the list poller and its document listeners belong to the exact
   * window instance, never to the app id shared by sibling windows. */
  function tasksFiltersInstance() {
    var scope = byId("task-list");
    if (scope && typeof scope.closest === "function") {
      scope = scope.closest('[data-gb-app="tasks"]') || scope;
    }
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") {
      return window.GBAppLifecycle.instanceId(scope) || "tasks";
    }
    return "tasks";
  }

  function stopListPolling() {
    if (listPollTimer) {
      window.clearInterval(listPollTimer);
      listPollTimer = null;
    }
    var list = byId("task-list");
    if (list && list.dataset) list.dataset.gbPollBound = "0";
  }

  function escapeText(text) {
    if (typeof escapeHtml === "function") return escapeHtml(String(text == null ? "" : text));
    return String(text == null ? "" : text)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function updateFilterCounts() {
    // #4306 — badge counts follow the same owner/priority/stage facets as the
    // list, and a slow older response must never replace the chosen scope.
    var statsUrl = window.GBTasksFilterState
      ? window.GBTasksFilterState.buildUrl("/api/ui/tasks/stats", false)
      : "/api/ui/tasks/stats";
    var seq = ++statsRequestSeq;
    fetch(statsUrl, { credentials: "include" })
      .then(function (response) {
        if (!response.ok) throw new Error("Failed to fetch stats");
        return response.text();
      })
      .then(function (html) { return parseTaskStatsFragment(html); })
      .then(function (stats) {
        if (seq !== statsRequestSeq) return;
        var mappings = [
          ["count-all", stats.total],
          ["count-complete", stats.completed !== undefined ? stats.completed : stats.complete],
          ["count-active", stats.active],
          ["count-awaiting", stats.awaiting],
          ["count-paused", stats.paused],
          ["count-blocked", stats.blocked],
          ["count-overdue", stats.overdue],
          ["count-due-soon", stats.due_soon],
          ["time-saved-value", stats.time_saved],
        ];
        mappings.forEach(function (pair) {
          if (pair[1] === undefined || pair[1] === null) return;
          var el = byId(pair[0]);
          if (el) el.textContent = pair[1];
        });
      })
      .catch(function (e) {
        if (seq !== statsRequestSeq) return;
        console.warn("Failed to load task stats:", e);
      });
  }

  function showNewIntentModal() {
    var modal = byId("new-intent-modal");
    if (modal) modal.style.display = "flex";
  }

  function closeNewIntentModal() {
    var modal = byId("new-intent-modal");
    if (modal) modal.style.display = "none";
  }

  function showDecisionModal(decision) {
    var questionEl = byId("decision-question");
    if (decision && questionEl) {
      var title = decision.title || "Decision Required";
      var description = decision.description || "";
      questionEl.innerHTML =
        "<h4>" + escapeText(title) + "</h4>" +
        "<p>" + escapeText(description) + "</p>";
    }
    var modal = byId("decision-modal");
    if (modal) modal.style.display = "flex";
  }

  function closeDecisionModal() {
    var modal = byId("decision-modal");
    if (modal) modal.style.display = "none";
  }

  function submitNewIntent() {
    var form = byId("new-intent-form");
    if (!form) return;
    var intentInput = form.querySelector('[name="intent"]');
    if (!intentInput) return;
    var intent = intentInput.value;
    if (!intent || !intent.trim()) return;
    var quickInput = byId("quick-intent-input");
    if (quickInput) quickInput.value = intent;
    var quickBtn = byId("quick-intent-btn");
    if (quickBtn && typeof htmx !== "undefined" && htmx.trigger) {
      htmx.trigger(quickBtn, "click");
    }
    closeNewIntentModal();
  }

  function skipDecision() {
    closeDecisionModal();
  }

  // #3211 — the list re-reads itself every 20s with the URL stored on
  // `#task-list`, so the pill the user picked must become that URL; otherwise
  // the periodic refresh silently reverts the list to "all".
  // #3211 — the list must follow the pill the user picked, both for the
  // immediate click and for the 20 s refresh. `htmx.ajax` silently no-ops for
  // this element (the shell re-parents it), so the fragment is fetched and
  // swapped here; htmx.process() re-binds whatever the fragment carries.
  function applyTaskListSelection() {
    var taskList = byId("task-list");
    if (!taskList) return;
    var emptyState = byId("empty-state");
    if (emptyState) {
      emptyState.style.display = taskList.querySelector(".task-card") ? "none" : "flex";
    }
    // #3211/#4306 — the list refreshes on a timer as well, so the card of the
    // task open in the detail panel must keep its selection highlight.
    if (typeof TasksState !== "undefined" && TasksState.selectedTaskId) {
      var openId = String(TasksState.selectedTaskId).toLowerCase();
      Array.prototype.forEach.call(taskList.querySelectorAll(".task-card"), function (card) {
        if (String(card.getAttribute("data-task-id") || "").toLowerCase() === openId) {
          card.classList.add("selected");
        }
      });
    }
  }

  function loadTaskList(url, options) {
    var list = byId("task-list");
    if (!list || !url) return;
    var opts = options || {};
    var resolved = window.GBTasksFilterState
      ? window.GBTasksFilterState.buildUrl(url, opts.resetOffset !== false)
      : url;
    var seq = ++listRequestSeq;
    list.setAttribute("aria-busy", "true");
    list.setAttribute("data-gb-list-url", resolved);
    list.setAttribute("hx-get", resolved);
    fetch(resolved, { credentials: "include", headers: { "HX-Request": "true" } })
      .then(function (response) {
        if (!response.ok) {
          var failure = new Error("HTTP " + response.status);
          failure.status = response.status;
          throw failure;
        }
        return response.text();
      })
      .then(function (html) {
        // #4306 — a slow older filter/owner/priority/stage response must never
        // replace the filter the user selected later.
        if (seq !== listRequestSeq) return;
        list.innerHTML = html;
        list.setAttribute("aria-busy", "false");
        if (window.htmx && typeof window.htmx.process === "function") window.htmx.process(list);
        applyTaskListSelection();
        if (typeof window.updateFilterCounts === "function") window.updateFilterCounts();
      })
      .catch(function (error) {
        if (seq !== listRequestSeq) return;
        showTaskListError(list, error && error.status ? error.status : 0);
        console.warn("task list refresh failed: " + error.message);
      });
  }

  function syncListQuery(pill) {
    var list = byId("task-list");
    var url = pill && pill.getAttribute ? pill.getAttribute("hx-get") : null;
    if (!list || !url) return;
    loadTaskList(url, { resetOffset: true });
  }

  function syncTaskFilters() {
    var tasksRoot = byId("window-tasks") || root();
    var active = tasksRoot && tasksRoot.querySelector ? tasksRoot.querySelector(".filter-pill.active") : null;
    var owner = byId("task-filter-owner");
    if (active && active.dataset.filter === "assigned-to-me" && owner && owner.value !== "me") {
      active.classList.remove("active");
      active = tasksRoot.querySelector('.filter-pill[data-filter="all"]');
      if (active) active.classList.add("active");
    }
    var url = active && active.getAttribute("hx-get")
      ? active.getAttribute("hx-get")
      : "/api/ui/tasks?filter=all";
    loadTaskList(url, { resetOffset: true });
  }

  function startListPolling() {
    var list = byId("task-list");
    if (!list || list.dataset.gbPollBound === "1") return;
    list.dataset.gbPollBound = "1";
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
      window.GBAppLifecycle.onDispose(tasksFiltersInstance(), stopListPolling);
    }
    listPollTimer = window.setInterval(function () {
      var current = byId("task-list");
      if (!current || !current.isConnected) return;
      var url = current.getAttribute("data-gb-list-url") || current.getAttribute("hx-get");
      if (url) loadTaskList(url, { resetOffset: false });
    }, 20000);
  }

  function initFilterPills() {
    var tasksRoot = byId("window-tasks") || root();
    if (!tasksRoot || !tasksRoot.querySelectorAll) return;
    tasksRoot.querySelectorAll(".filter-pill").forEach(function (pill) {
      if (pill.dataset && pill.dataset.gbFilterBound === "1") return;
      if (pill.dataset) pill.dataset.gbFilterBound = "1";
      pill.addEventListener("click", function () {
        if (!pill.getAttribute("hx-get")) return;
        // The query builder reads the dropdown on every refresh, including polling.
        var owner = byId("task-filter-owner");
        if (owner && pill.dataset.filter === "assigned-to-me") owner.value = "me";
        else if (owner && tasksRoot.querySelector('.filter-pill.active[data-filter="assigned-to-me"]')) owner.value = "";
        tasksRoot.querySelectorAll(".filter-pill").forEach(function (p) {
          p.classList.remove("active");
        });
        pill.classList.add("active");
        syncListQuery(pill);
      });
    });
  }

  function onHtmxAfterRequest(evt) {
    if (!evt || !evt.detail) return;
    if (isTaskListRequest(evt)) {
      var status = evt.detail.xhr && typeof evt.detail.xhr.status === "number" ? evt.detail.xhr.status : 0;
      var failed = evt.detail.successful === false || status >= 400 || status === 0;
      if (failed) {
        showTaskListError(byId("task-list"), status);
        return;
      }
    }

    var pathInfo = evt.detail.pathInfo || {};
    var requestPath = pathInfo.requestPath || "";
    if (requestPath !== "/api/ui/autotask/create" && requestPath !== "/api/autotask/create") return;

    var intentResult = byId("intent-result");
    if (!intentResult) return;
    var xhr = evt.detail.xhr;
    if (!xhr) return;

    if (xhr.status === 202) {
      try {
        var response = JSON.parse(xhr.responseText || "{}");
        if (response.success && response.task_id) {
          intentResult.innerHTML = '<span class="intent-success">✓ Task created - running...</span>';
          intentResult.style.display = "block";
          var quickInput = byId("quick-intent-input");
          if (quickInput) quickInput.value = "";
          if (typeof selectTask === "function") selectTask(response.task_id);
          setTimeout(function () { intentResult.style.display = "none"; }, 2000);
          return;
        }
        var msg = response.message || "Failed to create task";
        intentResult.innerHTML = '<span class="intent-error">✗ ' + escapeText(msg) + "</span>";
        intentResult.style.display = "block";
      } catch (e) {
        intentResult.innerHTML = '<span class="intent-error">✗ Failed to parse response</span>';
        intentResult.style.display = "block";
      }
      return;
    }

    if (xhr.status >= 400) {
      var errorMsg = "Error: " + xhr.status;
      try {
        var errorResponse = JSON.parse(xhr.responseText || "{}");
        errorMsg = errorResponse.error || errorResponse.message || errorMsg;
      } catch (e) { window.gbLogError ? gbLogError(e, "setTimeout") : console.error("setTimeout", e); }
      intentResult.innerHTML = '<span class="intent-error">✗ ' + escapeText(errorMsg) + "</span>";
      intentResult.style.display = "block";
    }
  }

  function taskListErrorMessage(status) {
    var t = (typeof window.gbT === "function") ? window.gbT : function (_k, fallback) { return fallback; };
    if (status === 401 || status === 403) {
      return t("tasks-sign-in-to-load", "Sign in to load tasks.");
    }
    return t("tasks-load-error", "Could not load tasks.");
  }

  function showTaskListError(target, status) {
    if (!target) return;
    var message = taskListErrorMessage(status);
    target.setAttribute("aria-busy", "false");
    target.innerHTML =
      '<div class="loading-state" role="alert" aria-live="assertive">' +
      '<p>' + escapeText(message) + '</p>' +
      '</div>';
  }

  function isTaskListRequest(evt) {
    if (!evt || !evt.detail) return false;
    var target = evt.detail.target || evt.detail.elt;
    var pathInfo = evt.detail.pathInfo || {};
    var requestPath = pathInfo.requestPath || pathInfo.path || "";
    if (target && target.id === "task-list") return true;
    if (target && target.closest && target.closest("#task-list")) return true;
    return requestPath.indexOf("/api/ui/tasks") !== -1;
  }

  function onHtmxAfterSwap(evt) {
    if (!evt || !evt.detail || !evt.detail.target) return;
    if (evt.detail.target.id !== "task-list") return;
    updateFilterCounts();
    applyTaskListSelection();
  }

  function onHtmxResponseError(evt) {
    if (!isTaskListRequest(evt)) return;
    var status = evt.detail.xhr && typeof evt.detail.xhr.status === "number" ? evt.detail.xhr.status : 0;
    showTaskListError(byId("task-list"), status);
  }

  function onHtmxSendError(evt) {
    if (!isTaskListRequest(evt)) return;
    showTaskListError(byId("task-list"), 0);
  }

  function onHtmxTimeout(evt) {
    if (!isTaskListRequest(evt)) return;
    showTaskListError(byId("task-list"), 0);
  }

  function taskListStillLoading() {
    var taskList = byId("task-list");
    if (!taskList) return false;
    return !!taskList.querySelector(".loading-state, .loading-spinner, [data-i18n='tasks-loading-tasks']");
  }

  function stopListFallback() {
    if (listFallbackTimer) {
      window.clearTimeout(listFallbackTimer);
      listFallbackTimer = null;
    }
  }

  function scheduleTaskListFallback() {
    stopListFallback();
    listFallbackTimer = window.setTimeout(function () {
      listFallbackTimer = null;
      if (!taskListStillLoading()) return;
      if (typeof window.syncTaskFilters === "function") {
        window.syncTaskFilters();
      } else {
        loadTaskList("/api/ui/tasks?filter=all", { resetOffset: true });
      }
    }, 3000);
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
      window.GBAppLifecycle.onDispose(tasksFiltersInstance(), stopListFallback);
    }
  }

  window.showNewIntentModal = showNewIntentModal;
  window.closeNewIntentModal = closeNewIntentModal;
  window.showDecisionModal = showDecisionModal;
  window.closeDecisionModal = closeDecisionModal;
  window.submitNewIntent = submitNewIntent;
  window.skipDecision = skipDecision;
  window.updateFilterCounts = updateFilterCounts;
  window.loadTaskStats = updateFilterCounts;
  window.loadTaskList = loadTaskList;
  window.syncTaskFilters = syncTaskFilters;

  document.addEventListener("htmx:afterRequest", onHtmxAfterRequest);
  document.addEventListener("htmx:afterSwap", onHtmxAfterSwap);
  document.addEventListener("htmx:responseError", onHtmxResponseError);
  document.addEventListener("htmx:sendError", onHtmxSendError);
  document.addEventListener("htmx:timeout", onHtmxTimeout);
  document.body.addEventListener("taskCreated", updateFilterCounts);

  function disposeTasksFilters() {
    document.removeEventListener("htmx:afterRequest", onHtmxAfterRequest);
    document.removeEventListener("htmx:afterSwap", onHtmxAfterSwap);
    document.removeEventListener("htmx:responseError", onHtmxResponseError);
    document.removeEventListener("htmx:sendError", onHtmxSendError);
    document.removeEventListener("htmx:timeout", onHtmxTimeout);
    if (document.body && document.body.removeEventListener) {
      document.body.removeEventListener("taskCreated", updateFilterCounts);
    }
    stopListFallback();
    stopListPolling();
  }

  if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
    window.GBAppLifecycle.onDispose(tasksFiltersInstance(), disposeTasksFilters);
  }

  function init() {
    initFilterPills();
    startListPolling();
    if (typeof window.initTasksSplitter === "function") window.initTasksSplitter();
    updateFilterCounts();
    scheduleTaskListFallback();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
