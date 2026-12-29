"use strict";

/*
 * #4278 — status-date actuals entry, time-phased actual work, remaining work
 * and baseline revision comparison for the Project app.
 */
(function (window, document) {
  "use strict";

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (params && typeof params === "object" && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function csrfToken() {
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (error) {
      return "";
    }
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function tasks() { return Array.isArray(window.currentTasks) ? window.currentTasks : []; }
  function project() { return window.currentProjectData || {}; }
  function projectId() { return window.currentProjectId || null; }

  function setStatus(message, tone) {
    var node = document.getElementById("project-tracking-status");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }

  function apiJson(url, method, body) {
    var headers = { "Content-Type": "application/json" };
    var csrf = csrfToken();
    if (csrf) headers["X-CSRF-Token"] = csrf;
    return fetch(url, {
      method: method,
      headers: headers,
      credentials: "same-origin",
      body: body == null ? undefined : JSON.stringify(body)
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: response.ok, status: response.status, data: data };
      });
    });
  }

  function issueText(data, fallback) {
    if (data && Array.isArray(data.issues) && data.issues.length) {
      return data.issues.map(function (issue) { return issue.message || issue.field; }).join("; ");
    }
    return (data && (data.error || data.message)) || fallback;
  }

  function valueOrEmpty(value) {
    return value == null ? "" : String(value);
  }

  function fieldValue(id) {
    var node = document.getElementById(id);
    return node ? String(node.value || "").trim() : "";
  }

  function parseOptionalNumber(id, label, issues) {
    var raw = fieldValue(id);
    if (raw === "") return null;
    var value = Number(raw);
    if (!isFinite(value)) {
      issues.push(t("project-actuals-number-invalid", "{field} must be a number.", { field: label }));
      return null;
    }
    return value;
  }

  function parseActualWork(raw, issues) {
    var entries = [];
    var lines = String(raw || "").split(/\r?\n/);
    for (var index = 0; index < lines.length; index += 1) {
      var line = lines[index].trim();
      if (!line) continue;
      var match = line.match(/^(\d{4}-\d{2}-\d{2})\s*[=:,\s]\s*(\d+(?:\.\d+)?)$/);
      if (!match) {
        issues.push(t("project-actuals-work-invalid", "Actual work line {line} must be formatted as YYYY-MM-DD=hours.", { line: index + 1 }));
        continue;
      }
      entries.push({ date: match[1], hours: Number(match[2]) });
    }
    return entries;
  }

  function sourceEntries(taskId) {
    var task = tasks().find(function (item) { return String(item.id) === String(taskId); });
    return ((task && task.actual_work) || []).filter(function (entry) {
      return !!(entry && entry.source_allocation_id);
    }).map(function (entry) {
      return {
        date: entry.date,
        hours: Number(entry.hours),
        source_allocation_id: entry.source_allocation_id,
        source_task_id: entry.source_task_id,
        source_revision: entry.source_revision
      };
    });
  }

  function actualWorkText(entries) {
    return (entries || []).filter(function (entry) {
      return !(entry && entry.source_allocation_id);
    }).map(function (entry) {
      return valueOrEmpty(entry.date) + "=" + valueOrEmpty(entry.hours);
    }).join("\n");
  }

  function taskOptionList(selectedId) {
    return tasks().map(function (task) {
      var selected = String(task.id) === String(selectedId) ? " selected" : "";
      return '<option value="' + esc(task.id) + '"' + selected + ">" +
        esc((task.wbs ? task.wbs + " · " : "") + (task.name || task.id)) + "</option>";
    }).join("");
  }

  function open(taskId, focusReview) {
    var modal = document.getElementById("project-modal");
    if (!modal || !projectId() || !tasks().length) {
      setStatus(t("project-actuals-select-task", "Select a project with a task first."), "error");
      return;
    }
    var selected = tasks().find(function (task) { return String(task.id) === String(taskId); });
    if (!selected && window.ProjectTaskSheet && typeof window.ProjectTaskSheet.selectedTask === "function") {
      selected = window.ProjectTaskSheet.selectedTask();
    }
    if (!selected) selected = tasks()[0];
    var statusDate = project().status_date || "";
    modal.innerHTML = '<div class="modal" style="display:flex"><div class="modal-backdrop" data-close-modal></div>' +
      '<div class="modal-content project-baseline-dialog project-actuals-dialog" role="dialog" aria-modal="true" aria-labelledby="project-actuals-title">' +
      '<h3 id="project-actuals-title">' + esc(t("project-actuals-title", "Record actuals: {task}", { task: selected.name || selected.id })) + "</h3>" +
      '<p>' + esc(t("project-actuals-hint", "Enter actual progress, remaining work and time-phased actual hours. Inconsistent values are flagged before anything is saved.")) + "</p>" +
      '<label>' + esc(t("project-actuals-task", "Task")) + '<select class="form-input" id="project-actuals-task">' + taskOptionList(selected.id) + "</select></label>" +
      '<label>' + esc(t("project-actuals-status-date", "Status date")) + '<input class="form-input" id="project-actuals-status" type="date" value="' + esc(statusDate) + '" /></label>' +
      '<label>' + esc(t("project-actuals-start", "Actual start")) + '<input class="form-input" id="project-actuals-start" type="date" value="' + esc(valueOrEmpty(selected.actual_start)) + '" /></label>' +
      '<label>' + esc(t("project-actuals-finish", "Actual finish")) + '<input class="form-input" id="project-actuals-finish" type="date" value="' + esc(valueOrEmpty(selected.actual_finish)) + '" /></label>' +
      '<label>' + esc(t("project-actuals-remaining-duration", "Remaining duration (days)")) + '<input class="form-input" id="project-actuals-remaining-duration" type="number" min="0" step="1" value="' + esc(valueOrEmpty(selected.remaining_duration_days)) + '" /></label>' +
      '<label>' + esc(t("project-actuals-remaining-work", "Remaining work (hours)")) + '<input class="form-input" id="project-actuals-remaining-work" type="number" min="0" step="0.1" value="' + esc(valueOrEmpty(selected.remaining_work_hours)) + '" /></label>' +
      '<label>' + esc(t("project-actuals-physical", "Physical percent complete")) + '<input class="form-input" id="project-actuals-physical" type="number" min="0" max="100" step="1" value="' + esc(valueOrEmpty(selected.physical_percent_complete)) + '" /></label>' +
      '<label>' + esc(t("project-actuals-percent-work", "Percent work complete")) + '<input class="form-input" id="project-actuals-percent-work" type="number" min="0" max="100" step="1" value="' + esc(valueOrEmpty(selected.percent_work_complete)) + '" /></label>' +
      '<label>' + esc(t("project-actuals-percent-complete", "Percent complete")) + '<input class="form-input" id="project-actuals-percent-complete" type="number" min="0" max="100" step="1" value="' + esc(valueOrEmpty(selected.percent_complete)) + '" /></label>' +
      '<label>' + esc(t("project-actuals-work", "Time-phased actual work (one per line: YYYY-MM-DD=hours)")) +
      '<textarea class="form-input" id="project-actuals-work" rows="3" placeholder="' + esc(t("project-actuals-work-placeholder", "2026-03-02=8")) + '">' + esc(actualWorkText(selected.actual_work)) + "</textarea></label>" +
      '<div id="project-timeclock-review" class="project-timeclock-review"></div>' +
      '<p id="project-actuals-feedback" class="project-tracking-status" role="status" aria-live="polite" aria-atomic="true"></p>' +
      '<div class="form-actions"><button type="button" class="btn-secondary" data-close-modal>' + esc(t("action-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="btn-primary" id="project-actuals-confirm">' + esc(t("project-actuals-confirm", "Save actuals")) + "</button></div></div></div>";
    modal.querySelectorAll("[data-close-modal]").forEach(function (node) {
      node.addEventListener("click", function () {
        modal.innerHTML = "";
        var trigger = document.getElementById(focusReview ? "project-timeclock-btn" : "project-record-actuals-btn");
        if (trigger) trigger.focus();
      });
    });
    var taskSelect = document.getElementById("project-actuals-task");
    if (taskSelect) {
      taskSelect.addEventListener("change", function () { open(taskSelect.value, focusReview); });
    }
    var confirm = document.getElementById("project-actuals-confirm");
    if (confirm) confirm.addEventListener("click", submit);
    if (window.ProjectTrackingTimeclock && typeof window.ProjectTrackingTimeclock.mount === "function") {
      window.ProjectTrackingTimeclock.mount(selected.id);
      if (focusReview) {
        var panel = document.getElementById("project-timeclock-review");
        panel.tabIndex = -1;
        panel.focus();
        panel.scrollIntoView({ block: "nearest" });
      }
    }
  }

  function feedback(message, tone) {
    var node = document.getElementById("project-actuals-feedback");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }

  function submit() {
    var taskId = fieldValue("project-actuals-task");
    if (!taskId) {
      feedback(t("project-actuals-select-task", "Select a project with a task first."), "error");
      return;
    }
    var issues = [];
    var statusDate = fieldValue("project-actuals-status");
    var actualStart = fieldValue("project-actuals-start");
    var actualFinish = fieldValue("project-actuals-finish");
    var remainingDuration = parseOptionalNumber("project-actuals-remaining-duration", t("project-actuals-remaining-duration", "Remaining duration (days)"), issues);
    var remainingWork = parseOptionalNumber("project-actuals-remaining-work", t("project-actuals-remaining-work", "Remaining work (hours)"), issues);
    var physical = parseOptionalNumber("project-actuals-physical", t("project-actuals-physical", "Physical percent complete"), issues);
    var percentWork = parseOptionalNumber("project-actuals-percent-work", t("project-actuals-percent-work", "Percent work complete"), issues);
    var percentComplete = parseOptionalNumber("project-actuals-percent-complete", t("project-actuals-percent-complete", "Percent complete"), issues);
    var actualWork = parseActualWork(fieldValue("project-actuals-work"), issues);
    if (issues.length) {
      feedback(issues.join("; "), "error");
      return;
    }
    var body = {
      actual_start: actualStart || null,
      actual_finish: actualFinish || null,
      remaining_duration_days: remainingDuration == null ? null : Math.max(0, Math.round(remainingDuration)),
      remaining_work_hours: remainingWork,
      physical_percent_complete: physical == null ? null : Math.max(0, Math.round(physical)),
      percent_work_complete: percentWork == null ? null : Math.max(0, Math.round(percentWork)),
      actual_work: actualWork.concat(sourceEntries(taskId))
    };
    if (statusDate) body.status_date = statusDate;
    if (percentComplete != null) body.percent_complete = Math.max(0, Math.round(percentComplete));
    var revision = project().revision;
    if (revision != null && isFinite(Number(revision))) body.base_revision = Number(revision);
    feedback(t("project-actuals-saving", "Saving actuals…"), "info");
    apiJson("/api/tasks/" + encodeURIComponent(taskId) + "/tracking", "PUT", body).then(function (result) {
      if (!result.ok || !result.data || !result.data.task) {
        var conflict = result.status === 409 ||
          (result.data && result.data.code === "revision_conflict");
        var message = conflict && typeof window.projectConflictMessage === "function"
          ? window.projectConflictMessage(result.data)
          : issueText(result.data, t("project-actuals-failed", "Could not save actuals."));
        feedback(message, "error");
        setStatus(message, "error");
        return;
      }
      var modal = document.getElementById("project-modal");
      if (modal) modal.innerHTML = "";
      setStatus(t("project-actuals-saved", "Actuals saved for {task}.", { task: result.data.task.name || taskId }), "success");
      if (typeof window.loadProjectData === "function") {
        window.loadProjectData(projectId());
      } else if (typeof window.renderGantt === "function") {
        window.renderGantt(tasks(), window.currentZoom || "week");
      }
    }).catch(function (error) {
      feedback((error && error.message) || String(error), "error");
    });
  }

  function revisionComparison(latest, previous) {
    if (!latest || !previous) return "";
    var previousById = {};
    (previous.tasks || []).forEach(function (task) { previousById[String(task.task_id)] = task; });
    var changed = [];
    (latest.tasks || []).forEach(function (task) {
      var old = previousById[String(task.task_id)];
      if (!old) {
        changed.push({ wbs: task.wbs, name: task.name, before: null, after: task });
        delete previousById[String(task.task_id)];
        return;
      }
      delete previousById[String(task.task_id)];
      if (old.start_date !== task.start_date || old.end_date !== task.end_date ||
          Number(old.work_hours) !== Number(task.work_hours) || Number(old.cost) !== Number(task.cost)) {
        changed.push({ wbs: task.wbs, name: task.name, before: old, after: task });
      }
    });
    Object.keys(previousById).forEach(function (id) {
      var old = previousById[id];
      changed.push({ wbs: old.wbs, name: old.name, before: old, after: null });
    });
    var rows = changed.map(function (row) {
      function dates(task) {
        return task ? task.start_date + " → " + task.end_date : "—";
      }
      function work(task) {
        return task ? Number(task.work_hours || 0).toFixed(2) + " h" : "—";
      }
      function cost(task) {
        return task ? Number(task.cost || 0).toFixed(2) : "—";
      }
      return "<tr><td>" + esc(row.wbs) + "</td><td>" + esc(row.name) + "</td><td>" +
        esc(dates(row.before)) + "</td><td>" + esc(dates(row.after)) + "</td><td>" +
        esc(work(row.before)) + " → " + esc(work(row.after)) + "</td><td>" +
        esc(cost(row.before)) + " → " + esc(cost(row.after)) + "</td></tr>";
    }).join("");
    var summary = t("project-baseline-compare-summary", "Previous r{previous} ({previousApprover}) → latest r{latest} ({latestApprover})", {
      previous: previous.revision,
      previousApprover: previous.approval ? previous.approval.approved_by : "",
      latest: latest.revision,
      latestApprover: latest.approval ? latest.approval.approved_by : ""
    });
    return '<section class="project-baseline-compare"><h3>' +
      esc(t("project-baseline-compare-title", "Baseline revision comparison")) + "</h3>" +
      '<p class="project-report-meta">' + esc(summary) + " · " +
      esc(t("project-baseline-compare-changed", "{count} task(s) changed between revisions", { count: changed.length })) + "</p>" +
      (changed.length
        ? '<div class="project-report-table-wrap"><table class="task-list-table"><thead><tr>' +
          "<th>" + esc(t("project-col-wbs", "WBS")) + "</th><th>" + esc(t("project-col-task-name", "Task Name")) + "</th>" +
          "<th>" + esc(t("project-baseline-start", "Baseline start")) + " / " + esc(t("project-baseline-finish", "Baseline finish")) + "</th>" +
          "<th>" + esc(t("project-col-start", "Start")) + " / " + esc(t("project-col-finish", "Finish")) + "</th>" +
          "<th>" + esc(t("project-baseline-compare-work", "Work")) + "</th><th>" + esc(t("project-baseline-compare-cost", "Cost")) + "</th></tr></thead><tbody>" +
          rows + "</tbody></table></div>"
        : '<p class="project-report-meta">' + esc(t("project-baseline-compare-none", "No task values changed between the two revisions.")) + "</p>") +
      "</section>";
  }

  function openTimeclock() {
    open(null, true);
  }

  function init() {
    var button = document.getElementById("project-record-actuals-btn");
    if (button && !button.getAttribute("data-bound")) {
      button.setAttribute("data-bound", "1");
      button.addEventListener("click", function () { open(null); });
    }
    var timeclock = document.getElementById("project-timeclock-btn");
    if (timeclock && !timeclock.getAttribute("data-bound")) {
      timeclock.setAttribute("data-bound", "1");
      timeclock.addEventListener("click", openTimeclock);
    }
  }

  window.ProjectTrackingActuals = {
    open: open,
    revisionComparison: revisionComparison
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})(window, document);
