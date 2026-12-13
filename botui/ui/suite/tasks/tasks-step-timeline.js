"use strict";
/*
 * #3488 — blocked steps and decisions in the task timeline.
 *
 * The list stays visible; this module renders the inspector in the existing
 * detail pane. Completed steps fold into a summary, the first blocked step is
 * pinned with its reason and dependencies, and approve/retry always shows a
 * preview first. A stale preview is refused and the step is reloaded, so the
 * same decision can never be applied twice. The selection (task + step) is
 * persisted so a refresh returns to the same step.
 */
(function (window, document) {
  var SELECTION_KEY = "gb-tasks-selection";
  var STATE = {
    taskId: "",
    stepId: "",
    task: null,
    manifest: null,
    preview: null,
    notice: "",
    inFlight: {},
    loading: false
  };

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function headers() {
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      return window.GBShared.auth.headers({ "Content-Type": "application/json" });
    }
    var out = { "Content-Type": "application/json" };
    try {
      var token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token");
      if (token) out.Authorization = "Bearer " + token;
    } catch (error) { /* cookie-only session */ }
    return out;
  }

  function currentTaskId() {
    return (window.TasksState && window.TasksState.selectedTaskId) || STATE.taskId;
  }

  function detailHost() {
    return document.getElementById("task-detail-content");
  }

  function ensureVisible() {
    var empty = document.getElementById("detail-empty");
    var content = detailHost();
    if (empty) empty.style.display = "none";
    if (content) content.style.display = "block";
    return content;
  }

  function request(url, options) {
    return fetch(url, Object.assign({ credentials: "same-origin", headers: headers() }, options || {}))
      .then(function (response) {
        return response.json().catch(function () { return {}; }).then(function (body) {
          if (!response.ok) throw new Error(body.error || t("tasks-step-unavailable", "This task is no longer available."));
          return body;
        });
      });
  }

  function fetchTask(taskId) {
    return request("/api/tasks/" + encodeURIComponent(taskId)).then(function (body) { return body.task || body; });
  }

  function fetchManifest(taskId) {
    return request("/api/tasks/" + encodeURIComponent(taskId) + "/manifest")
      .then(function (body) { return body.manifest || null; })
      .catch(function () { return null; });
  }

  function stepStatus(step) {
    return String((step && (step.status || step.state)) || "pending").toLowerCase();
  }

  function isDone(status) {
    return status === "completed" || status === "complete" || status === "done" ||
      status === "ok" || status === "success" || status === "resolved";
  }

  function isBlocked(status) {
    return status === "blocked" || status === "failed" || status === "error" ||
      status === "awaiting" || status === "waiting" || status === "pending_approval";
  }

  function collectSteps(manifest) {
    var out = [];
    if (!manifest) return out;
    if (Array.isArray(manifest.items)) {
      manifest.items.forEach(function (item) {
        var steps = Array.isArray(item.steps) ? item.steps : [];
        steps.forEach(function (step, index) {
          out.push({
            id: String(item.name || "item") + "::" + String(step.name || index),
            group: item.name || "",
            name: step.name || t("tasks-step", "Step"),
            status: stepStatus(step),
            detail: step.detail || step.reason || "",
            deps: step.depends_on || step.dependencies || [],
            duration: step.duration_seconds,
            decision: step.decision
          });
        });
        if (!steps.length) {
          out.push({
            id: String(item.name || "item"),
            group: "",
            name: item.name || t("tasks-step", "Step"),
            status: stepStatus(item),
            detail: item.detail || "",
            deps: item.depends_on || [],
            duration: item.duration_seconds,
            decision: item.decision
          });
        }
      });
    }
    (manifest.sections || []).forEach(function (section) {
      var groups = [section].concat(section.children || []);
      groups.forEach(function (group) {
        (group.item_groups || []).concat(group.items || []).forEach(function (item, index) {
          out.push({
            id: String(group.id || group.name || "section") + "::" + String(item.id || item.name || index),
            group: group.name || section.name || "",
            name: item.name || item.display_name || t("tasks-step", "Step"),
            status: stepStatus(item),
            detail: item.detail || item.reason || "",
            deps: item.depends_on || [],
            duration: item.duration_seconds,
            decision: item.decision
          });
        });
      });
    });
    return out;
  }

  function firstBlocked(steps, task) {
    for (var i = 0; i < steps.length; i++) {
      if (isBlocked(steps[i].status)) return steps[i];
    }
    if (task && isBlocked(String(task.status || "").toLowerCase())) {
      var current = (STATE.manifest && STATE.manifest.current_status) || {};
      return {
        id: "current",
        group: "",
        name: current.title || task.title || t("tasks-step-blocked-title", "Blocked step"),
        status: "blocked",
        detail: current.detail || task.description || "",
        deps: task.dependencies || [],
        duration: null,
        decision: null
      };
    }
    return null;
  }

  function duration(seconds) {
    if (seconds == null || isNaN(Number(seconds))) return "";
    var s = Math.max(0, Number(seconds));
    if (s < 60) return Math.round(s) + "s";
    var m = Math.floor(s / 60);
    return m + "m " + Math.round(s % 60) + "s";
  }

  function snapshot(manifest, blocked) {
    return [
      (manifest && manifest.status) || "",
      (manifest && manifest.completed_steps) || 0,
      blocked ? blocked.id : "",
      blocked ? blocked.detail : ""
    ].join("|");
  }

  function decisionList(steps) {
    return steps.filter(function (step) {
      return step.decision || (step.status === "awaiting" || step.status === "blocked") && step.detail;
    }).slice(0, 6);
  }

  function stepRow(step, pinned) {
    var status = step.status;
    var cls = isDone(status) ? "done" : (isBlocked(status) ? "blocked" : (status === "running" || status === "active" ? "active" : "pending"));
    var label = t("tasks-step-" + (cls === "done" ? "completed" : cls), cls);
    var detail = step.detail ? '<p class="gb-step-reason">' + esc(step.detail) + "</p>" : "";
    var dur = step.duration ? '<span class="gb-step-duration">' + esc(duration(step.duration)) + "</span>" : "";
    return '<li class="gb-step ' + cls + (pinned ? " pinned" : "") + '" data-step-id="' + esc(step.id) + '" tabindex="0">' +
      '<span class="gb-step-dot" aria-hidden="true"></span>' +
      '<div class="gb-step-body"><div class="gb-step-head">' +
      '<span class="gb-step-name">' + esc(step.name) + "</span>" +
      '<span class="gb-step-status">' + esc(label) + "</span>" + dur +
      "</div>" + detail + "</div></li>";
  }

  function renderPreview(blocked) {
    if (!STATE.preview || STATE.preview.stepId !== blocked.id) return "";
    return '<div class="gb-step-preview" role="status" aria-live="polite">' +
      '<p class="gb-step-preview-title">' + esc(t("tasks-step-preview-change", "Preview change")) + "</p>" +
      '<p class="gb-step-preview-effect">' + esc(t("tasks-step-preview-effect", "This re-runs the task from its current step. Completed steps are kept; the blocked step runs again.")) + "</p>" +
      '<p class="gb-step-preview-hint">' + esc(t("tasks-step-targeted-unsupported", "A single-step retry is not available for this task.")) + "</p>" +
      '<div class="gb-step-preview-actions">' +
      '<button type="button" class="gb-step-btn primary" data-gb-step-confirm="1">' +
      esc(t("tasks-step-confirm", "Confirm")) + "</button>" +
      '<button type="button" class="gb-step-btn" data-gb-step-cancel="1">' +
      esc(t("action-cancel", "Cancel")) + "</button>" +
      "</div>" +
      '<p class="gb-step-preview-error" role="alert"></p>' +
      "</div>";
  }

  function render(task, manifest) {
    var host = ensureVisible();
    if (!host) return;
    var steps = collectSteps(manifest);
    var blocked = firstBlocked(steps, task);
    var done = steps.filter(function (step) { return isDone(step.status); });
    var active = steps.filter(function (step) { return !isDone(step.status) && (!blocked || step.id !== blocked.id); });
    var decisions = decisionList(steps);
    var title = (task && task.title) || t("tasks-detail-untitled-goal", "Untitled Goal");

    var html = '<section class="gb-task-inspector" aria-label="' + esc(t("tasks-step-timeline", "Step timeline")) + '">';
    html += '<header class="gb-task-inspector-head">' +
      '<div class="gb-task-inspector-heading"><h3 class="gb-task-inspector-title">' + esc(title) + "</h3>" +
      '<span class="gb-task-inspector-status">' + esc((task && task.status) || "") + "</span></div>" +
      '<button type="button" class="gb-step-btn ghost" data-gb-step-close="1" aria-label="' +
      esc(t("tasks-step-close", "Close inspector")) + '">&times;</button></header>';
    if (task && task.description) {
      html += '<p class="gb-task-inspector-desc">' + esc(task.description) + "</p>";
    }
    html += '<p class="gb-task-inspector-label">' + esc(t("tasks-step-timeline", "Step timeline")) + "</p>";
    if (STATE.notice) {
      html += '<p class="gb-step-notice" role="alert">' + esc(STATE.notice) + "</p>";
    }
    if (blocked) {
      var reason = blocked.detail || t("tasks-step-no-reason", "No reason was recorded.");
      var deps = (blocked.deps || []).map(String).filter(Boolean).join(", ") ||
        t("tasks-step-no-dependencies", "None");
      html += '<article class="gb-step-blocked-card" role="status">' +
        '<p class="gb-step-kicker">' + esc(t("tasks-step-blocked-title", "Blocked step")) + "</p>" +
        '<h4 class="gb-step-blocked-name">' + esc(blocked.name || title) + "</h4>" +
        '<p><strong>' + esc(t("tasks-step-reason", "Reason")) + ":</strong> " + esc(reason) + "</p>" +
        '<p><strong>' + esc(t("tasks-step-dependencies", "Dependencies")) + ":</strong> " + esc(deps) + "</p>" +
        '<p><strong>' + esc(t("tasks-step-next-action", "Next allowed action")) + ":</strong> " +
        esc(t(isDone(blocked.status) ? "tasks-step-open" : "tasks-step-approve-or-retry", "Approve or retry after reviewing the preview")) + "</p>" +
        '<div class="gb-step-blocked-actions">' +
        '<button type="button" class="gb-step-btn primary" data-gb-step-preview="' + esc(blocked.id) + '">' +
        esc(t("tasks-step-preview-change", "Preview change")) + "</button>" +
        '<button type="button" class="gb-step-btn" data-gb-step-ask="' + esc(blocked.id) + '">' +
        esc(t("tasks-step-ask-blocking", "What is blocking this step?")) + "</button>" +
        "</div>" + renderPreview(blocked) + "</article>";
    } else {
      html += '<p class="gb-step-empty">' + esc(t("tasks-step-empty", "No steps recorded yet.")) + "</p>";
    }
    if (done.length) {
      html += '<details class="gb-step-done"><summary>' +
        esc(t("tasks-step-completed-summary", "Completed steps ({count})", { count: done.length })) +
        '</summary><ul class="gb-step-list">' + done.map(function (step) { return stepRow(step, false); }).join("") +
        "</ul></details>";
    }
    if (active.length) {
      html += '<ul class="gb-step-list gb-step-list-active">' +
        active.map(function (step) { return stepRow(step, false); }).join("") + "</ul>";
    }
    if (decisions.length) {
      html += '<section class="gb-step-decisions"><h4>' + esc(t("tasks-step-decision-history", "Decisions")) + "</h4><ul>" +
        decisions.map(function (step) {
          return '<li><span class="gb-step-name">' + esc(step.name) + "</span> " +
            '<span class="gb-step-status">' + esc(step.status) + "</span>" +
            (step.detail ? '<p class="gb-step-reason">' + esc(step.detail) + "</p>" : "") + "</li>";
        }).join("") + "</ul></section>";
    }
    html += "</section>";
    host.innerHTML = html;

    STATE.manifest = manifest;
    STATE.task = task;
    markSelectedStep();
  }

  function markSelectedStep() {
    var host = detailHost();
    if (!host) return;
    host.querySelectorAll(".gb-step").forEach(function (row) {
      row.classList.toggle("selected", row.getAttribute("data-step-id") === STATE.stepId);
    });
    var selected = STATE.stepId ? host.querySelector('[data-step-id="' + cssEscape(STATE.stepId) + '"]') : null;
    if (selected) {
      var details = selected.closest("details");
      if (details) details.open = true;
      selected.scrollIntoView({ block: "nearest" });
    }
  }

  function cssEscape(value) {
    if (window.CSS && typeof window.CSS.escape === "function") return window.CSS.escape(value);
    return String(value).replace(/["\\]/g, "\\$&");
  }

  function persist() {
    try {
      sessionStorage.setItem(SELECTION_KEY, JSON.stringify({
        taskId: currentTaskId() || STATE.taskId,
        stepId: STATE.stepId || ""
      }));
    } catch (error) { /* private mode */ }
  }

  function load(taskId) {
    if (!taskId) return Promise.resolve();
    STATE.taskId = String(taskId);
    STATE.loading = true;
    STATE.preview = null;
    return Promise.all([fetchTask(taskId), fetchManifest(taskId)])
      .then(function (result) {
        render(result[0], result[1]);
        if (!STATE.stepId) {
          var blocked = firstBlocked(collectSteps(result[1]), result[0]);
          STATE.stepId = blocked ? blocked.id : "";
        }
        markSelectedStep();
        persist();
      })
      .catch(function (error) {
        var host = ensureVisible();
        if (host) {
          host.innerHTML = '<div class="gb-step-unavailable" role="status" aria-live="polite">' +
            esc(error.message || t("tasks-step-unavailable", "This task is no longer available.")) + "</div>";
        }
      })
      .then(function () { STATE.loading = false; });
  }

  function openPreview(stepId) {
    var steps = collectSteps(STATE.manifest);
    var blocked = steps.filter(function (step) { return step.id === stepId; })[0] || firstBlocked(steps, STATE.task);
    if (!blocked) return;
    STATE.stepId = blocked.id;
    STATE.notice = "";
    STATE.preview = { stepId: blocked.id, snapshot: snapshot(STATE.manifest, blocked) };
    persist();
    render(STATE.task, STATE.manifest);
  }

  function stale() {
    STATE.preview = null;
    STATE.notice = t("tasks-step-stale", "This step changed since you opened it. Reload to see the current step.");
    if (STATE.taskId) load(STATE.taskId);
  }

  function confirmStep() {
    if (!STATE.preview) return;
    var taskId = currentTaskId() || STATE.taskId;
    if (!taskId) return;
    if (STATE.inFlight[taskId]) {
      STATE.notice = t("tasks-step-duplicate", "A retry is already running for this step.");
      render(STATE.task, STATE.manifest);
      return;
    }
    STATE.inFlight[taskId] = true;
    var btn = detailHost() && detailHost().querySelector("[data-gb-step-confirm]");
    if (btn) { btn.disabled = true; btn.setAttribute("aria-busy", "true"); }
    var stepId = STATE.preview.stepId;
    var expected = STATE.preview.snapshot;
    fetchManifest(taskId).then(function (fresh) {
      var blockedNow = firstBlocked(collectSteps(fresh), STATE.task);
      if (snapshot(fresh, blockedNow) !== expected) {
        STATE.inFlight[taskId] = false;
        stale();
        return null;
      }
      return request("/api/tasks/" + encodeURIComponent(taskId) + "/execute", { method: "POST", body: "{}" })
        .then(function () {
          STATE.preview = null;
          STATE.stepId = stepId;
          return load(taskId);
        });
    }).catch(function (error) {
      STATE.notice = error.message || t("tasks-step-unavailable", "This step is no longer available.");
      render(STATE.task, STATE.manifest);
    }).then(function () {
      STATE.inFlight[taskId] = false;
    });
  }

  function askBlocking(stepId) {
    var taskId = currentTaskId() || STATE.taskId;
    if (!taskId || !window.GBEntityChat) return;
    var context = t("tasks-step-ask-context", "Task {task}, step {step}", { task: taskId, step: stepId || "—" });
    try {
      sessionStorage.setItem("gb-chat-return-context", JSON.stringify({
        app: "tasks", params: { task: taskId, step: stepId || "" }, label: context
      }));
    } catch (error) { /* private mode */ }
    var result = window.GBEntityChat.handoff("tasks", context, t("tasks-step-ask-blocking", "What is blocking this step?"), {
      checkAccess: function () { return Boolean(currentTaskId()); }
    });
    if (result && !result.ok && window.gbT) {
      window.GBEntityChat.setStatus && window.GBEntityChat.setStatus(result.reason || "");
    }
  }

  function onClick(event) {
    var target = event.target.closest ? event.target.closest("[data-gb-step-preview],[data-gb-step-confirm],[data-gb-step-cancel],[data-gb-step-ask],[data-gb-step-close],[data-step-id]") : null;
    if (!target) return;
    if (target.hasAttribute("data-gb-step-close")) {
      var content = detailHost();
      if (content) content.innerHTML = "";
      var empty = document.getElementById("detail-empty");
      if (empty) empty.style.display = "";
      STATE.stepId = "";
      persist();
      return;
    }
    if (target.hasAttribute("data-gb-step-preview")) { openPreview(target.getAttribute("data-gb-step-preview")); return; }
    if (target.hasAttribute("data-gb-step-confirm")) { confirmStep(); return; }
    if (target.hasAttribute("data-gb-step-cancel")) {
      STATE.preview = null;
      render(STATE.task, STATE.manifest);
      return;
    }
    if (target.hasAttribute("data-gb-step-ask")) { askBlocking(target.getAttribute("data-gb-step-ask")); return; }
    if (target.hasAttribute("data-step-id")) {
      STATE.stepId = target.getAttribute("data-step-id");
      STATE.preview = null;
      markSelectedStep();
      persist();
    }
  }

  function restoreSelection() {
    var saved = null;
    try { saved = JSON.parse(sessionStorage.getItem(SELECTION_KEY) || "null"); } catch (error) { saved = null; }
    if (!saved || !saved.taskId) return;
    STATE.stepId = saved.stepId || "";
    var tries = 0;
    var timer = window.setInterval(function () {
      var card = document.querySelector('.task-card[data-task-id="' + cssEscape(saved.taskId) + '"]');
      if (card || ++tries > 40) {
        window.clearInterval(timer);
        if (card && typeof window.selectTask === "function") window.selectTask(saved.taskId);
        else load(saved.taskId);
      }
    }, 250);
  }

  function onDeepLink(event) {
    var detail = event && event.detail ? event.detail : {};
    if (String(detail.appId || "").indexOf("tasks") !== 0) return;
    var params = detail.params || {};
    var taskId = params.task || params.id;
    if (!taskId) return;
    STATE.stepId = params.step || "";
    window.setTimeout(function () {
      if (typeof window.selectTask === "function") window.selectTask(taskId);
      else load(taskId);
    }, 80);
  }

  function boot() {
    var host = detailHost();
    if (!host) return false;
    if (!host.dataset.gbTimelineBound) {
      host.dataset.gbTimelineBound = "1";
      host.addEventListener("click", onClick);
      host.addEventListener("keydown", function (event) {
        if (event.key === "Enter" || event.key === " ") {
          var row = event.target.closest ? event.target.closest("[data-step-id]") : null;
          if (row) { event.preventDefault(); onClick({ target: row }); }
        }
      });
    }
    if (!window.__gbTaskTimelineHooked) {
      window.__gbTaskTimelineHooked = true;
      window.loadTaskDetails = load;
    }
    if (!host.querySelector(".gb-task-inspector")) restoreSelection();
    return true;
  }

  window.GBTaskTimeline = {
    load: load,
    boot: boot,
    openPreview: openPreview,
    render: render,
    restoreSelection: restoreSelection
  };

  document.addEventListener("gb:deep-link", onDeepLink);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 40) window.clearInterval(retry);
  }, 120);
})(window, document);
