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
  var D = window.GBTasksTimelineData;
  var SELECTION_KEY = "gb-tasks-selection";
  var STATE = {
    taskId: "",
    stepId: "",
    task: null,
    manifest: null,
    preview: null,
    notice: "",
    inFlight: {},
    restoring: false
  };

  function t(key, fallback, params) { return D.t(key, fallback, params); }

  function icon(name) {
    if (window.GBIcons && typeof window.GBIcons.html === "function") {
      return '<span class="gb-step-icon" aria-hidden="true">' + window.GBIcons.html(name, 13) + "</span> ";
    }
    return "";
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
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

  function stepRow(step, pinned) {
    var status = step.status;
    var cls = D.isDone(status) ? "done" : (D.isBlocked(status) ? "blocked" :
      (status === "skipped" ? "skipped" : (status === "running" || status === "active" ? "active" : "pending")));
    var labelKey = "tasks-step-" + (cls === "done" ? "completed" : cls);
    var label = t(labelKey, cls);
    var detail = step.detail ? '<p class="gb-step-reason">' + esc(step.detail) + "</p>" : "";
    var dur = step.duration ? '<span class="gb-step-duration">' + esc(D.duration(step.duration)) + "</span>" : "";
    return '<li class="gb-step ' + cls + (pinned ? " pinned" : "") + '" data-step-id="' + esc(step.id) + '" tabindex="0">' +
      '<span class="gb-step-dot" aria-hidden="true"></span>' +
      '<div class="gb-step-body"><div class="gb-step-head">' +
      '<span class="gb-step-name">' + esc(step.name) + "</span>" +
      '<span class="gb-step-status">' + esc(label) + "</span>" + dur +
      "</div>" + detail + "</div></li>";
  }

  function renderPreview(blocked) {
    if (!STATE.preview || STATE.preview.stepId !== blocked.id) return "";
    var confirmLabel = (blocked.status === "failed" || blocked.status === "error")
      ? t("action-retry", "Retry")
      : t("action-approve", "Approve");
    return '<div class="gb-step-preview" role="status" aria-live="polite">' +
      '<p class="gb-step-preview-title">' + esc(t("tasks-step-preview-change", "Preview change")) + "</p>" +
      '<p class="gb-step-preview-effect">' + esc(t("tasks-step-preview-effect", "This re-runs the task. Completed steps keep their status; the blocked step runs again.")) + "</p>" +
      '<p class="gb-step-preview-hint">' + esc(t("tasks-step-targeted-unsupported", "A single-step retry is not available for this task.")) + "</p>" +
      '<div class="gb-step-preview-actions">' +
      '<button type="button" class="gb-step-btn primary" data-gb-step-confirm="1">' +
      esc(confirmLabel) + "</button>" +
      '<button type="button" class="gb-step-btn" data-gb-step-cancel="1">' +
      esc(t("action-cancel", "Cancel")) + "</button>" +
      "</div><p class=\"gb-step-preview-error\" role=\"alert\"></p></div>";
  }

  function decisionHtml(decisions) {
    if (!decisions.length) return "";
    return '<section class="gb-step-decisions"><h4>' + esc(t("tasks-step-decision-history", "Decisions")) + "</h4><ul>" +
      decisions.map(function (step) {
        return '<li><span class="gb-step-name">' + esc(step.name) + "</span> " +
          '<span class="gb-step-status">' + esc(step.status) + "</span>" +
          (step.detail ? '<p class="gb-step-reason">' + esc(step.detail) + "</p>" : "") + "</li>";
      }).join("") + "</ul></section>";
  }

  function render(task, manifest) {
    var host = ensureVisible();
    if (!host) return;
    var steps = D.collectSteps(manifest);
    var blocked = D.firstBlocked(steps, task, manifest);
    var done = steps.filter(function (step) { return D.isDone(step.status); });
    var active = steps.filter(function (step) { return !D.isDone(step.status) && (!blocked || step.id !== blocked.id); });
    var decisions = D.decisionList(steps);
    var title = (task && task.title) || t("tasks-detail-untitled-goal", "Untitled Goal");

    var html = '<section class="gb-task-inspector" aria-label="' + esc(t("tasks-step-timeline", "Step timeline")) +
      '" data-task-id="' + esc(task && task.id ? task.id : "") + '">';
    html += '<header class="gb-task-inspector-head"><div class="gb-task-inspector-heading">' +
      '<h3 class="gb-task-inspector-title">' + esc(title) + "</h3>" +
      '<span class="gb-task-inspector-status">' + esc((task && task.status) || "") + "</span></div>" +
      '<button type="button" class="gb-step-btn ghost" data-gb-step-close="1" aria-label="' +
      esc(t("tasks-step-close", "Close inspector")) + '">&times;</button></header>';
    if (task && task.description) html += '<p class="gb-task-inspector-desc">' + esc(task.description) + "</p>";
    html += '<p class="gb-task-inspector-label">' + esc(t("tasks-step-timeline", "Step timeline")) + "</p>";
    if (STATE.notice) html += '<p class="gb-step-notice" role="alert">' + esc(STATE.notice) + "</p>";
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
        esc(t("tasks-step-approve-or-retry", "Approve or retry after reviewing the preview")) + "</p>" +
        '<div class="gb-step-blocked-actions">' +
        '<button type="button" class="gb-step-btn primary" data-gb-step-preview="' + esc(blocked.id) + '">' +
        icon("eye") + esc(t("tasks-step-preview-change", "Preview change")) + "</button>" +
        '<button type="button" class="gb-step-btn" data-gb-step-ask="' + esc(blocked.id) + '">' +
        icon("message") + esc(t("tasks-step-ask-blocking", "What is blocking this step?")) + "</button></div>" +
        renderPreview(blocked) + "</article>";
    } else {
      html += '<p class="gb-step-empty">' + esc(t("tasks-step-empty", "No steps recorded yet.")) + "</p>";
    }
    // #4110 — the dependency editor lives with the inspector: upstream and
    // downstream links, a searchable "Blocked by" picker and a cycle preview.
    html += '<div id="gb-task-dependencies" class="gb-task-deps-host"></div>';
    // #4532 — the worker can start, switch or stop task hours from the inspector.
    html += '<div id="gb-task-allocation" class="gb-task-allocation" data-task-id="' +
      esc(task && task.id ? task.id : "") + '"></div>';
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
    html += decisionHtml(decisions) + "</section>";
    host.innerHTML = html;
    STATE.manifest = manifest;
    STATE.task = task;
    markSelectedStep();
    if (window.GBTasksDependencies && typeof window.GBTasksDependencies.render === "function") {
      window.GBTasksDependencies.render(task);
    }
    if (window.GBTasksReminders && typeof window.GBTasksReminders.render === "function") {
      window.GBTasksReminders.render(task);
    }
    if (window.GBTasksAllocation && typeof window.GBTasksAllocation.render === "function") {
      window.GBTasksAllocation.render(task);
    }
  }

  function cssEscape(value) {
    if (window.CSS && typeof window.CSS.escape === "function") return window.CSS.escape(String(value || ""));
    return String(value || "").replace(/["\\]/g, "\\$&");
  }

  function markSelectedStep() {
    var host = detailHost();
    if (!host) return;
    host.querySelectorAll(".gb-step").forEach(function (row) {
      row.classList.toggle("selected", row.getAttribute("data-step-id") === STATE.stepId);
    });
    var selected = STATE.stepId ? host.querySelector('[data-step-id="' + cssEscape(STATE.stepId) + '"]') : null;
    if (!selected) return;
    var details = selected.closest("details");
    if (details) details.open = true;
    selected.scrollIntoView({ block: "nearest" });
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
    // #4304 — this module replaces the global loadTaskDetails; keep loading the
    // deadline follow-up section outside the swapped detail fragment so reply,
    // ETA, blocker and escalation controls stay reachable for the selected task.
    if (window.GBTasksDeadlineResponse) window.GBTasksDeadlineResponse.load(taskId);
    if (STATE.taskId && STATE.taskId !== String(taskId)) {
      STATE.stepId = "";
      STATE.notice = "";
    }
    STATE.taskId = String(taskId);
    STATE.preview = null;
    return Promise.all([D.fetchTask(taskId), D.fetchManifest(taskId)])
      .then(function (result) {
        render(result[0], result[1]);
        if (!STATE.stepId) {
          var blocked = D.firstBlocked(D.collectSteps(result[1]), result[0], result[1]);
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
      });
  }

  function openPreview(stepId) {
    var steps = D.collectSteps(STATE.manifest);
    var blocked = steps.filter(function (step) { return step.id === stepId; })[0] ||
      D.firstBlocked(steps, STATE.task, STATE.manifest);
    if (!blocked) return;
    STATE.stepId = blocked.id;
    STATE.notice = "";
    STATE.preview = { stepId: blocked.id, snapshot: D.snapshot(STATE.manifest, blocked) };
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
    D.fetchManifest(taskId).then(function (fresh) {
      var blockedNow = D.firstBlocked(D.collectSteps(fresh), STATE.task, fresh);
      if (D.snapshot(fresh, blockedNow) !== expected) {
        STATE.inFlight[taskId] = false;
        stale();
        return null;
      }
      return D.request("/api/tasks/" + encodeURIComponent(taskId) + "/execute", { method: "POST", body: "{}" })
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
    var context = t("tasks-step-ask-context", "Task {task}, step {step}", { task: taskId, step: stepId || "\u2014" });
    try {
      sessionStorage.setItem("gb-chat-return-context", JSON.stringify({
        app: "tasks", params: { task: taskId, step: stepId || "" }, label: context
      }));
    } catch (error) { /* private mode */ }
    window.GBEntityChat.handoff("tasks", context,
      t("tasks-step-ask-blocking", "What is blocking this step?"), {
        checkAccess: function () { return Boolean(currentTaskId()); }
      });
  }

  function onClick(event) {
    var target = event.target.closest ? event.target.closest(
      "[data-gb-step-preview],[data-gb-step-confirm],[data-gb-step-cancel],[data-gb-step-ask],[data-gb-step-close],[data-step-id]"
    ) : null;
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
    if (!saved || !saved.taskId || STATE.restoring) return;
    STATE.restoring = true;
    STATE.stepId = saved.stepId || "";
    var tries = 0;
    var timer = window.setInterval(function () {
      var card = document.querySelector('.task-card[data-task-id="' + cssEscape(saved.taskId) + '"]');
      if (card || ++tries > 40) {
        window.clearInterval(timer);
        STATE.restoring = false;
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

  window.GBTaskTimeline = { load: load, boot: boot, openPreview: openPreview, render: render, restoreSelection: restoreSelection };

  document.addEventListener("gb:deep-link", onDeepLink);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 40) window.clearInterval(retry);
  }, 120);
})(window, document);
