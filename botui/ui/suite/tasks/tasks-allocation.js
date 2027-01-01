"use strict";
/*
 * #4532 — let the signed-in worker start, switch or stop task allocation from
 * the existing Tasks inspector, showing today's assigned and unassigned
 * minutes from the reconciled Timeclock workday. Late responses only apply to
 * the task and employee they were requested for; a retried action reuses its
 * source event id so a lost reply cannot create a second allocation.
 */
(function (window, document) {
  "use strict";

  var STATE = {
    taskId: null,
    task: null,
    view: null,
    error: null,
    notice: null,
    pending: null,
    seq: 0,
    loading: false,
    timer: null,
    bound: false
  };

  function t(key, fallback, params) {
    var text = fallback == null ? key : fallback;
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, text, params || {}); } catch (error) { /* fallback */ }
    }
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
        text = String(text).split("{ $" + name + " }").join(String(params[name]));
      });
    }
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function headers(extra) {
    var base = Object.assign({}, extra || {});
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      try { base = window.GBShared.auth.headers(base); } catch (error) { /* keep base */ }
    }
    var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) base["X-CSRF-Token"] = decodeURIComponent(match[1]);
    return base;
  }

  function request(url, options) {
    return fetch(url, Object.assign({ credentials: "same-origin", headers: headers() }, options || {}))
      .then(function (response) {
        return response.text().then(function (text) {
          var data = null;
          try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
          return { ok: response.ok, status: response.status, data: data };
        });
      });
  }

  function shortRef(id) {
    return String(id || "").replace(/-/g, "").slice(0, 8);
  }

  function formatMinutes(value) {
    var minutes = Math.max(0, Number(value || 0));
    if (!isFinite(minutes)) minutes = 0;
    return Math.floor(minutes / 60) + "h " + String(Math.floor(minutes % 60)).padStart(2, "0") + "m";
  }

  function newSourceId() {
    try {
      if (window.crypto && typeof window.crypto.randomUUID === "function") return window.crypto.randomUUID();
    } catch (error) { /* fallback */ }
    return "00000000-0000-4000-8000-" + String(Date.now()).slice(-12).padStart(12, "0");
  }

  function selectedTaskId() {
    return window.TasksState && window.TasksState.selectedTaskId
      ? String(window.TasksState.selectedTaskId)
      : STATE.taskId;
  }

  function host() {
    return document.getElementById("gb-task-allocation");
  }

  function broadcast() {
    try {
      window.localStorage.setItem("gb-timeclock-allocation-ping", String(Date.now()) + ":" + Math.random());
    } catch (error) { /* private mode */ }
  }

  function errorText(data, fallback) {
    if (data && data.message_key) return t(data.message_key, (data && data.error) || fallback);
    return (data && (data.error || data.message)) || fallback;
  }

  function renderEmpty(hostEl) {
    hostEl.innerHTML = '<div class="gb-alloc-loading" role="status" aria-live="polite">' +
      esc(t("tasks-allocation-loading", "Loading today's task hours…")) + "</div>";
  }

  function reasonFor(view) {
    if (!view) return "";
    if (!view.can_allocate) {
      return view.allocation_message_key
        ? t(view.allocation_message_key, view.allocation_message || t("timeclock-allocation-unlinked", "Your account is not verified for this employee. Attendance is still available, but task hours cannot be credited."))
        : (view.allocation_message || t("timeclock-allocation-unlinked", "Your account is not verified for this employee. Attendance is still available, but task hours cannot be credited."));
    }
    if (view.on_break) {
      return t("timeclock-allocation-on-break", "You are on a break. After the break, choose a task to resume.");
    }
    if (!view.clocked_in) {
      return t("timeclock-allocation-not-clocked-in", "Clock in to start tracking task hours.");
    }
    return "";
  }

  function taskMinutes(view, taskId) {
    if (!view || !Array.isArray(view.allocations)) return 0;
    var found = view.allocations.filter(function (row) {
      return String(row.task_id) === String(taskId);
    })[0];
    return found ? Number(found.minutes || 0) : 0;
  }

  function statusLabel(view) {
    var status = view && view.status;
    if (status === "break") return t("timeclock-allocation-break", "Break (not counted as work)");
    if (status === "confirmed") return t("timeclock-allocation-confirmed", "Confirmed");
    if (status === "open_shift") return t("timeclock-allocation-open", "Open shift (provisional)");
    return t("timeclock-allocation-unassigned", "Unallocated");
  }

  function disabledReason(view) {
    return STATE.pending && STATE.pending.inFlight
      ? t("timeclock-allocation-saving", "Saving task hours…")
      : reasonFor(view);
  }

  function renderHost() {
    var hostEl = host();
    if (!hostEl) return;
    var taskId = STATE.taskId;
    if (!taskId) { hostEl.innerHTML = ""; return; }
    if (STATE.loading && !STATE.view) { renderEmpty(hostEl); return; }
    var view = STATE.view;
    var task = STATE.task;
    var running = view && view.running_task;
    var isRunning = running && String(running.task_id) === String(taskId);
    var busy = Boolean(STATE.pending && STATE.pending.inFlight);
    var reason = disabledReason(view);
    var canStart = Boolean(view && view.can_allocate && view.clocked_in && !view.on_break && !busy);
    var taskTitle = (task && task.title) || (taskId ? shortRef(taskId) : "");
    var runningTitle = running ? (running.title || shortRef(running.task_id)) : "";
    var html = '<section class="gb-alloc-panel" aria-labelledby="gb-task-allocation-title">' +
      '<header class="gb-alloc-head"><h4 id="gb-task-allocation-title">' +
      esc(t("timeclock-allocation-title", "Task allocations")) + "</h4>" +
      '<button type="button" class="gb-alloc-btn" data-gb-alloc-refresh="1">' +
      esc(t("timeclock-allocation-refresh", "Refresh")) + "</button></header>";

    if (view) {
      html += '<div class="gb-alloc-metrics">' +
        '<span class="gb-alloc-metric"><span class="gb-alloc-label">' +
        esc(t("timeclock-allocation-worked", "Worked today")) + '</span><strong>' + esc(formatMinutes(view.worked_minutes)) + "</strong></span>" +
        '<span class="gb-alloc-metric"><span class="gb-alloc-label">' +
        esc(t("timeclock-allocation-assigned", "Assigned today")) + '</span><strong data-gb-alloc-assigned="1">' +
        esc(formatMinutes(view.assigned_minutes)) + "</strong></span>" +
        '<span class="gb-alloc-metric"><span class="gb-alloc-label">' +
        esc(t("timeclock-allocation-unassigned", "Unallocated")) + '</span><strong data-gb-alloc-unassigned="1">' +
        esc(formatMinutes(view.unassigned_minutes)) + "</strong></span></div>";
      html += '<p class="gb-alloc-state" data-alloc-status="' + esc(view.status || "") + '">' +
        esc(statusLabel(view)) + "</p>";
    }
    if (running) {
      html += '<div class="gb-alloc-running" role="group" aria-label="' +
        esc(t("timeclock-allocation-running", "Running task")) + '">' +
        '<span class="gb-alloc-label">' + esc(t("timeclock-allocation-running", "Running task")) + "</span>" +
        '<strong class="gb-alloc-running-title">' + esc(runningTitle) + "</strong>";
      if (!running.available) {
        html += '<p class="gb-alloc-warning" role="status">' +
          esc(t("timeclock-allocation-task-unavailable", "This task is no longer available. Choose another task; you can still stop the current task.")) + "</p>";
      }
      html += '<button type="button" class="gb-alloc-btn gb-alloc-danger" data-gb-alloc-stop="1"' +
        (busy ? " disabled" : "") + ' aria-busy="' + (busy ? "true" : "false") + '">' +
        esc(t("timeclock-allocation-stop", "Stop task")) + "</button></div>";
    } else if (view && view.can_allocate) {
      html += '<p class="gb-alloc-empty">' +
        esc(t("timeclock-allocation-none", "No task selected; time stays unallocated until you pick a task.")) + "</p>";
    }
    if (view && !view.employee_id && reason) {
      html += '<p class="gb-alloc-reason" role="status" aria-live="polite">' + esc(reason) + "</p>";
    }
    if (view && view.employee_id) {
      var minutes = taskMinutes(view, taskId);
      html += '<div class="gb-alloc-task"><div class="gb-alloc-task-head"><span class="gb-alloc-label">' +
        esc(t("tasks-allocation-selected", "Selected task")) + '</span><strong class="gb-alloc-task-title">' +
        esc(taskTitle) + '</strong><span class="gb-alloc-task-minutes">' +
        esc(t("tasks-allocation-task-today", "{minutes} today", { minutes: formatMinutes(minutes) })) + "</span></div>";
      if (isRunning) {
        html += '<p class="gb-alloc-running-note" role="status" aria-live="polite">' +
          esc(t("tasks-allocation-current", "This task is currently receiving your working time.")) + "</p>";
      } else {
        var label = minutes > 0
          ? t("timeclock-allocation-resume", "Resume task")
          : (running ? t("timeclock-allocation-switch", "Switch task") : t("timeclock-allocation-start", "Start task"));
        html += '<button type="button" class="gb-alloc-btn gb-alloc-primary" data-gb-alloc-start="1"' +
          (canStart ? "" : " disabled") + ' aria-busy="' + (busy ? "true" : "false") + '">' +
          esc(label) + "</button>";
        if (reason) html += '<p class="gb-alloc-reason" role="status" aria-live="polite">' + esc(reason) + "</p>";
      }
      html += "</div>";
    }
    if (view && view.pending) {
      html += '<div class="gb-alloc-pending" role="status" aria-live="polite"><span>' +
        esc(t("timeclock-allocation-pending", "Downstream update pending; retry reconciliation.")) + "</span>" +
        '<button type="button" class="gb-alloc-btn" data-gb-alloc-retry="1">' +
        esc(t("timeclock-allocation-retry", "Retry reconciliation")) + "</button></div>";
    }
    html += '<div class="gb-alloc-notice" id="gb-task-allocation-status" role="status" aria-live="polite" aria-atomic="true">' +
      esc(STATE.notice || STATE.error || "") + "</div>";
    html += "</section>";
    // Keep keyboard focus inside the panel only while the user stays there.
    var active = document.activeElement;
    var restore = active && hostEl.contains(active);
    var refresh = restore && active.hasAttribute("data-gb-alloc-refresh");
    var retry = restore && active.hasAttribute("data-gb-alloc-retry");
    hostEl.innerHTML = html;
    if (restore) {
      var next = refresh ? null : hostEl.querySelector(retry ? "[data-gb-alloc-retry]" :
        (isRunning ? "[data-gb-alloc-stop]" : "[data-gb-alloc-start]"));
      if (busy && !refresh) {
        next = hostEl.querySelector("#gb-task-allocation-title");
        next.tabIndex = -1;
      }
      if (!next || next.disabled) next = hostEl.querySelector("[data-gb-alloc-refresh]");
      next.focus();
    }
  }

  function clearTransient() {
    STATE.error = null;
    STATE.notice = null;
  }

  function load() {
    var taskId = selectedTaskId();
    if (!taskId) return Promise.resolve();
    STATE.taskId = String(taskId);
    if (window.TasksState && Array.isArray(window.TasksState.tasks)) {
      STATE.task = window.TasksState.tasks.filter(function (item) {
        return item && String(item.id) === STATE.taskId;
      })[0] || STATE.task;
    }
    var seq = ++STATE.seq;
    var previousEmployee = STATE.view && STATE.view.employee_id ? String(STATE.view.employee_id) : null;
    STATE.loading = true;
    if (!STATE.view) renderHost();
    return request("/api/timeclock/workday", { method: "GET" }).then(function (result) {
      if (seq !== STATE.seq || selectedTaskId() !== STATE.taskId) return;
      if (!result.ok || !result.data) {
        STATE.error = errorText(result.data, t("timeclock-allocation-error", "Could not update task hours. Try again."));
        STATE.loading = false;
        renderHost();
        return;
      }
      var view = result.data;
      // The sequence token already rejects late responses for an older pane.
      // A current response for a different signed-in employee is authoritative;
      // reset any pending action from the previous employee instead of looping.
      if (previousEmployee && view.employee_id && String(view.employee_id) !== previousEmployee) {
        STATE.pending = null;
        clearTransient();
      }
      STATE.view = view;
      STATE.loading = false;
      renderHost();
    }).catch(function () {
      if (seq !== STATE.seq) return;
      STATE.loading = false;
      STATE.error = t("timeclock-allocation-error", "Could not update task hours. Try again.");
      renderHost();
    });
  }

  function actionRequest(action) {
    var taskId = STATE.taskId;
    var view = STATE.view;
    if (!taskId || !view) return null;
    var key = action + ":" + taskId + ":" + view.revision;
    if (!STATE.pending || STATE.pending.key !== key) {
      STATE.pending = {
        key: key,
        inFlight: false,
        sourceEventId: newSourceId(),
        revision: view.revision,
        employeeId: view.employee_id
      };
    }
    return STATE.pending;
  }

  function runAction(action) {
    var view = STATE.view;
    if (!view) return;
    if (action === "start" && (!view.can_allocate || !view.clocked_in || view.on_break)) return;
    var pending = actionRequest(action);
    if (!pending || pending.inFlight) return;
    pending.inFlight = true;
    STATE.notice = null;
    STATE.error = null;
    renderHost();
    var body = {
      employee_id: view.employee_id,
      source_event_id: pending.sourceEventId,
      expected_revision: pending.revision
    };
    if (action === "start") body.task_id = STATE.taskId;
    else body.task_id = null;
    var requestedTask = STATE.taskId;
    request("/api/timeclock/workday/task", {
      method: "POST",
      headers: headers({ "Content-Type": "application/json" }),
      body: JSON.stringify(body)
    }).then(function (result) {
      pending.inFlight = false;
      // A newer action or a refreshed pane owns the state now; never apply a
      // late response from an older task or employee to it.
      if (STATE.pending !== pending) return;
      if (result.ok && result.data && result.data.workday) {
        var workday = result.data.workday;
        var currentEmployee = STATE.view && STATE.view.employee_id ? String(STATE.view.employee_id) : null;
        var responseEmployee = workday.employee_id ? String(workday.employee_id) : null;
        var sameEmployee = !currentEmployee || !responseEmployee || currentEmployee === responseEmployee;
        var sameTask = String(requestedTask) === selectedTaskId();
        STATE.pending = null;
        if (!sameTask || !sameEmployee) {
          broadcast();
          if (sameTask) load();
          return;
        }
        // Invalidate any GET that started before this committed response.
        STATE.seq += 1;
        STATE.view = workday;
        STATE.notice = result.data.pending
          ? t("timeclock-allocation-pending", "Downstream update pending; retry reconciliation.")
          : "";
        STATE.error = null;
        broadcast();
        renderHost();
        return;
      }
      var data = result.data || {};
      if (result.status === 409 && data.code === "stale_workday") {
        STATE.pending = null;
        STATE.notice = t(data.message_key || "timeclock-allocation-stale",
          data.error || "This workday changed in another window. Refresh and try again.");
        STATE.seq++;
        load();
        return;
      }
      if (result.status >= 400 && result.status < 500 && result.status !== 408) {
        STATE.pending = null;
        STATE.error = errorText(data, t("timeclock-allocation-error", "Could not update task hours. Try again."));
        renderHost();
        return;
      }
      STATE.error = t("timeclock-allocation-unconfirmed",
        "Delivery could not be confirmed. Try again to retry the same update.");
      renderHost();
    }).catch(function () {
      pending.inFlight = false;
      if (STATE.pending !== pending) return;
      STATE.error = t("timeclock-allocation-unconfirmed",
        "Delivery could not be confirmed. Try again to retry the same update.");
      renderHost();
    });
  }

  function retryReconcile() {
    var view = STATE.view;
    if (!view) return;
    STATE.error = null;
    STATE.notice = null;
    var url = "/api/timeclock/workday/reconcile" +
      (view.employee_id ? "?employee_id=" + encodeURIComponent(view.employee_id) : "");
    request(url, { method: "POST" }).then(function (result) {
      if (result.ok && result.data) {
        STATE.view = result.data;
        STATE.notice = t("timeclock-allocation-reconciled", "Task hours reconciled.");
        broadcast();
      } else {
        STATE.error = errorText(result.data, t("timeclock-allocation-error", "Could not update task hours. Try again."));
      }
      renderHost();
    }).catch(function () {
      STATE.error = t("timeclock-allocation-error", "Could not update task hours. Try again.");
      renderHost();
    });
  }

  function onClick(event) {
    var target = event.target.closest ? event.target.closest(
      "[data-gb-alloc-start],[data-gb-alloc-stop],[data-gb-alloc-refresh],[data-gb-alloc-retry]"
    ) : null;
    if (!target) return;
    if (target.hasAttribute("data-gb-alloc-start")) { runAction("start"); return; }
    if (target.hasAttribute("data-gb-alloc-stop")) { runAction("stop"); return; }
    if (target.hasAttribute("data-gb-alloc-refresh")) { clearTransient(); STATE.seq++; STATE.pending = null; load(); return; }
    if (target.hasAttribute("data-gb-alloc-retry")) { retryReconcile(); }
  }

  function bind() {
    if (STATE.bound) return;
    STATE.bound = true;
    document.addEventListener("click", onClick);
    window.addEventListener("storage", function (event) {
      if (event && event.key === "gb-timeclock-allocation-ping") load();
    });
    document.addEventListener("visibilitychange", function () {
      if (document.visibilityState === "visible" && selectedTaskId()) load();
    });
    STATE.timer = window.setInterval(function () {
      if (document.visibilityState !== "hidden" && selectedTaskId()) load();
    }, 25000);
  }

  function render(task) {
    bind();
    var taskId = task && task.id ? String(task.id) : selectedTaskId();
    if (!taskId) return;
    if (STATE.taskId !== String(taskId)) {
      STATE.taskId = String(taskId);
      STATE.task = task || null;
      STATE.view = null;
      STATE.pending = null;
      STATE.seq++;
      clearTransient();
    } else {
      STATE.task = task || STATE.task;
    }
    var hostEl = host();
    if (!hostEl) return;
    if (hostEl.getAttribute("data-gb-alloc-task") !== String(taskId)) {
      hostEl.setAttribute("data-gb-alloc-task", String(taskId));
    }
    if (!STATE.view) renderEmpty(hostEl);
    else renderHost();
    load();
  }

  window.GBTasksAllocation = { render: render, refresh: load };
})(window, document);
