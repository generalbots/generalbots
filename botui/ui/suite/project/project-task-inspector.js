"use strict";

/*
 * #4276 — Task Inspector and scheduling controls. The inspector reads the same
 * GBProjectSchedule calculation the Gantt and status panel use; no second
 * scheduling implementation lives here.
 */
(function (window, document) {
  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    return String(fallback).replace(/\{(\w+)\}/g, function (match, name) {
      return params && params[name] != null ? params[name] : match;
    });
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function tasks() {
    return Array.isArray(window.currentTasks) ? window.currentTasks : [];
  }

  function projectSettings() {
    var project = window.currentProjectData || {};
    return project.settings || {};
  }

  function scheduleOptions() {
    var project = window.currentProjectData || {};
    var settings = projectSettings();
    return {
      working_days: settings.working_days || settings.workingDays,
      holidays: settings.holidays,
      working_windows: settings.working_windows || settings.workingWindows,
      calendar_exceptions: settings.calendar_exceptions || settings.calendarExceptions,
      hours_per_day: settings.hours_per_day || settings.hoursPerDay,
      project_start: settings.project_start || project.start_date || project.startDate,
      project_finish: project.end_date || project.endDate,
      schedule_direction: settings.schedule_direction || settings.scheduleDirection,
    };
  }

  function taskScheduleOptions() {
    return {
      taskMode: "auto",
      constraintType: "as_soon_as_possible",
      constraintDate: "",
      deadline: "",
    };
  }

  var CONSTRAINT_OPTIONS = [
    ["as_soon_as_possible", "project-constraint-asap", "As soon as possible"],
    ["as_late_as_possible", "project-constraint-alap", "As late as possible"],
    ["start_no_earlier_than", "project-constraint-snet", "Start no earlier than"],
    ["start_no_later_than", "project-constraint-snlt", "Start no later than"],
    ["finish_no_earlier_than", "project-constraint-fnet", "Finish no earlier than"],
    ["finish_no_later_than", "project-constraint-fnlt", "Finish no later than"],
    ["must_start_on", "project-constraint-mso", "Must start on"],
    ["must_finish_on", "project-constraint-mfo", "Must finish on"],
  ];

  function normalizeKey(value, fallback) {
    var key = String(value == null ? fallback || "" : value).trim().toLowerCase().replace(/[\s-]+/g, "_");
    return key || fallback;
  }

  function taskModeOf(task) {
    var raw = task && (task.task_mode != null ? task.task_mode : task.taskMode);
    if (raw == null && task && task.meta) raw = task.meta.task_mode != null ? task.meta.task_mode : task.meta.taskMode;
    if (raw != null) return normalizeKey(raw, "auto") === "manual" ? "manual" : "auto";
    return task && (task.is_manual === true || task.isManual === true || task.manual === true) ? "manual" : "auto";
  }

  function constraintTypeOf(task) {
    var raw = task && (task.constraint_type != null ? task.constraint_type : task.constraintType);
    if (raw == null && task && task.meta) raw = task.meta.constraint_type != null ? task.meta.constraint_type : task.meta.constraintType;
    return normalizeKey(raw, "as_soon_as_possible");
  }

  function dateValue(task, key, alt) {
    var value = task && (task[key] != null ? task[key] : (alt ? task[alt] : null));
    if (value == null && task && task.meta) value = task.meta[key] != null ? task.meta[key] : (alt ? task.meta[alt] : null);
    return value ? String(value).slice(0, 10) : "";
  }

  function constraintLabel(value) {
    var wanted = normalizeKey(value, "as_soon_as_possible");
    for (var i = 0; i < CONSTRAINT_OPTIONS.length; i += 1) {
      if (CONSTRAINT_OPTIONS[i][0] === wanted) return t(CONSTRAINT_OPTIONS[i][1], CONSTRAINT_OPTIONS[i][2]);
    }
    return t("project-constraint-asap", "As soon as possible");
  }

  function modeLabel(value) {
    return normalizeKey(value, "auto") === "manual"
      ? t("project-task-mode-manual", "Manual") : t("project-task-mode-auto", "Auto scheduled");
  }

  function dependencyTypeLabel(value) {
    var key = normalizeKey(value, "finish_to_start");
    if (key === "start_to_start") return t("project-link-ss", "Start → Start");
    if (key === "finish_to_finish") return t("project-link-ff", "Finish → Finish");
    if (key === "start_to_finish") return t("project-link-sf", "Start → Finish");
    return t("project-link-fs", "Finish → Start");
  }

  function dependencyStateLabel(state) {
    var key = normalizeKey(state, "upcoming");
    if (key === "satisfied") return t("project-dependency-state-satisfied", "Satisfied");
    if (key === "blocking") return t("project-dependency-state-blocking", "Blocking");
    return t("project-dependency-state-upcoming", "Upcoming");
  }

  function conflictLabel(code) {
    var key = normalizeKey(code, "");
    var labels = {
      dependency_cycle: ["project-conflict-cycle", "Dependency cycle"],
      constraint_conflict: ["project-conflict-constraint", "Constraint conflict"],
      start_no_later_conflict: ["project-conflict-start-no-later", "Start exceeds latest start constraint"],
      finish_no_later_conflict: ["project-conflict-finish-no-later", "Finish exceeds latest finish constraint"],
      deadline_missed: ["project-conflict-deadline", "Deadline missed"],
      negative_float: ["project-conflict-negative-float", "Negative float"],
      constraint_date_missing: ["project-conflict-constraint-date-missing", "Constraint date missing"],
      manual_with_constraint: ["project-conflict-manual-constraint", "Manual task ignores constraint"],
      manual_with_link: ["project-conflict-manual-link", "Manual task ignores link"],
      project_finish_conflict: ["project-conflict-project-finish", "Project finish conflict"],
    };
    var entry = labels[key] || ["project-conflict-generic", "Schedule conflict"];
    return t(entry[0], entry[1]);
  }

  function formatDays(value) {
    if (value == null || !isFinite(Number(value))) return "-";
    return t("project-days-value", "{ $days }d", { days: Math.round(Number(value)) });
  }

  function conflictList(conflicts) {
    if (!conflicts || !conflicts.length) {
      return '<p class="project-inspector-empty">' + esc(t("project-inspector-no-conflicts", "No schedule conflicts.")) + "</p>";
    }
    return '<ul class="project-inspector-list">' + conflicts.map(function (row) {
      var dates = "";
      if (row.required_date || row.limit_date) {
        dates = ' <span class="project-inspector-dates">' + esc(String(row.required_date || "-") + " → " + String(row.limit_date || "-")) + "</span>";
      }
      return "<li data-conflict-code=\"" + esc(row.code || "") + "\"><strong>" + esc(conflictLabel(row.code)) + "</strong>" +
        dates + '<span class="project-inspector-message">' + esc(row.message || row.detail || "") + "</span></li>";
    }).join("") + "</ul>";
  }

  function inspectorMarkup(result) {
    if (!result) return "";
    var driving = result.drivingPredecessor;
    var restriction = result.restriction || {};
    var downstream = result.downstreamMilestones || [];
    var dependencies = result.dependencies || [];
    var drivingText = driving
      ? esc(driving.name) + " · " + esc(dependencyTypeLabel(driving.type)) +
        " · " + esc(dependencyStateLabel(driving.state))
      : esc(t("project-inspector-none", "No driving predecessor"));
    var restrictionText = modeLabel(restriction.taskMode) + " · " + constraintLabel(restriction.constraintType) +
      (restriction.constraintDate ? " · " + restriction.constraintDate : "") +
      (restriction.deadline ? " · " + t("project-task-deadline", "Deadline") + " " + restriction.deadline : "");
    var floatText = formatDays(result.remainingFloat) + (result.negativeFloat
      ? ' <span class="project-inspector-negative">' + esc(t("project-analysis-negative-float", "Negative float")) + "</span>" : "");
    var milestones = downstream.length
      ? '<ul class="project-inspector-list">' + downstream.map(function (item) {
          return "<li>" + esc(item.name) + " · " + esc(item.date || "-") +
            (item.delayedByTask ? ' <span class="project-inspector-impact">' + esc(t("project-inspector-delays", "Delayed by this task")) + "</span>" : "") + "</li>";
        }).join("") + "</ul>"
      : '<p class="project-inspector-empty">' + esc(t("project-inspector-no-milestones", "No downstream milestone.")) + "</p>";
    var depRows = dependencies.length
      ? '<ul class="project-inspector-list">' + dependencies.map(function (item) {
          return "<li>" + esc(item.blockedBy.name || item.blockedBy.title || item.blockedBy.id) +
            " · " + esc(dependencyTypeLabel(item.type)) + " · " + esc(dependencyStateLabel(item.state)) + "</li>";
        }).join("") + "</ul>"
      : '<p class="project-inspector-empty">' + esc(t("project-inspector-none", "No driving predecessor")) + "</p>";
    return '<section class="project-task-inspector" id="project-task-inspector" role="region" aria-live="polite" aria-label="' +
      esc(t("project-task-inspector", "Task Inspector")) + '">' +
      "<h5>" + esc(t("project-task-inspector", "Task Inspector")) + " · " + esc(result.taskName) + "</h5>" +
      '<dl class="project-inspector-grid">' +
      "<dt>" + esc(t("project-inspector-driving-predecessor", "Driving predecessor")) + "</dt><dd>" + drivingText + "</dd>" +
      "<dt>" + esc(t("project-inspector-restriction", "Controlling restriction")) + "</dt><dd>" + esc(restrictionText) + "</dd>" +
      "<dt>" + esc(t("project-inspector-calendar", "Controlling calendar")) + "</dt><dd>" + esc(result.calendarName || result.calendar || "") + "</dd>" +
      "<dt>" + esc(t("project-inspector-remaining-float", "Remaining float")) + "</dt><dd>" + floatText + "</dd>" +
      "<dt>" + esc(t("project-inspector-dates", "Scheduled start / finish")) + "</dt><dd>" +
      esc((result.scheduledStart || "-") + " → " + (result.scheduledFinish || "-")) + "</dd>" +
      "</dl>" +
      '<div class="project-inspector-section"><strong>' + esc(t("project-inspector-conflicts", "Conflicts")) + "</strong>" +
      conflictList(result.conflicts) + "</div>" +
      '<div class="project-inspector-section"><strong>' + esc(t("project-inspector-dependencies", "Dependency states")) + "</strong>" + depRows + "</div>" +
      '<div class="project-inspector-section"><strong>' + esc(t("project-inspector-downstream-milestones", "Downstream milestone impact")) + "</strong>" +
      milestones + "</div>" +
      "</section>";
  }

  function showTaskInspector(taskId) {
    var panel = document.getElementById("task-details");
    if (!panel) return;
    var api = window.ProjectStatusPanel;
    var result = api && typeof api.inspectTask === "function"
      ? api.inspectTask(tasks(), taskId) : null;
    var existing = document.getElementById("project-task-inspector");
    if (!result) {
      if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
      return;
    }
    var host = document.createElement("div");
    host.innerHTML = inspectorMarkup(result);
    var node = host.firstChild;
    if (existing && existing.parentNode) existing.parentNode.replaceChild(node, existing);
    else panel.appendChild(node);
    var details = document.getElementById("details-panel");
    if (details) details.classList.remove("collapsed");
  }

  function showSelectedTaskInspector() {
    var task = window.ProjectTaskSheet && typeof window.ProjectTaskSheet.selectedTask === "function"
      ? window.ProjectTaskSheet.selectedTask() : (tasks()[0] || null);
    if (!task) return;
    if (typeof window.showTaskDetail === "function") window.showTaskDetail(task.id);
    showTaskInspector(task.id);
  }

  function constraintOptionsMarkup(current) {
    return CONSTRAINT_OPTIONS.map(function (entry) {
      return '<option value="' + esc(entry[0]) + '"' +
        (entry[0] === current ? " selected" : "") + ">" + esc(t(entry[1], entry[2])) + "</option>";
    }).join("");
  }

  function taskScheduleMarkup(task) {
    if (!task || !task.id) return "";
    var mode = taskModeOf(task);
    var constraint = constraintTypeOf(task);
    var constraintDate = dateValue(task, "constraint_date", "constraintDate");
    var deadline = dateValue(task, "deadline");
    return '<div class="td-section td-scheduling" data-task-schedule="' + esc(task.id) + '">' +
      '<h5>' + esc(t("project-task-scheduling", "Scheduling")) + "</h5>" +
      '<div class="td-grid project-schedule-form">' +
      '<div><label for="td-task-mode">' + esc(t("project-col-mode", "Task mode")) + "</label>" +
      '<select id="td-task-mode" class="form-input" onchange="previewTaskScheduleRules(\'' + esc(task.id) + '\')">' +
      '<option value="auto"' + (mode === "auto" ? " selected" : "") + ">" + esc(t("project-task-mode-auto", "Auto scheduled")) + "</option>" +
      '<option value="manual"' + (mode === "manual" ? " selected" : "") + ">" + esc(t("project-task-mode-manual", "Manual")) + "</option>" +
      "</select></div>" +
      '<div><label for="td-constraint-type">' + esc(t("project-task-constraint", "Constraint")) + "</label>" +
      '<select id="td-constraint-type" class="form-input" onchange="previewTaskScheduleRules(\'' + esc(task.id) + '\')">' +
      constraintOptionsMarkup(constraint) + "</select></div>" +
      '<div><label for="td-constraint-date">' + esc(t("project-task-constraint-date", "Constraint date")) + "</label>" +
      '<input type="date" id="td-constraint-date" class="form-input" value="' + esc(constraintDate) + '" /></div>' +
      '<div><label for="td-deadline">' + esc(t("project-task-deadline", "Deadline")) + "</label>" +
      '<input type="date" id="td-deadline" class="form-input" value="' + esc(deadline) + '" /></div>' +
      "</div>" +
      '<div id="td-schedule-rules" class="project-schedule-rules" role="status" aria-live="polite"></div>' +
      '<label id="td-schedule-rules-ack-row" class="project-schedule-rules-ack" hidden>' +
      '<input type="checkbox" id="td-schedule-rules-ack" /> ' +
      esc(t("project-schedule-rules-ack", "I understand these scheduling rules")) + "</label>" +
      '<button type="button" class="btn-primary td-schedule-save" onclick="saveTaskScheduling(\'' + esc(task.id) + '\')">' +
      esc(t("project-task-scheduling-save", "Save scheduling")) + "</button>" +
      '<p id="td-schedule-feedback" class="td-progress-feedback" role="status" aria-live="polite"></p>' +
      "</div>";
  }

  function formValues(taskId) {
    var modeEl = document.getElementById("td-task-mode");
    var constraintEl = document.getElementById("td-constraint-type");
    var dateEl = document.getElementById("td-constraint-date");
    var deadlineEl = document.getElementById("td-deadline");
    var current = tasks().find(function (task) { return String(task.id) === String(taskId); });
    var fallback = current ? {
      taskMode: taskModeOf(current),
      constraintType: constraintTypeOf(current),
      constraintDate: dateValue(current, "constraint_date", "constraintDate"),
      deadline: dateValue(current, "deadline"),
    } : taskScheduleOptions();
    return {
      taskMode: modeEl ? modeEl.value : fallback.taskMode,
      constraintType: constraintEl ? constraintEl.value : fallback.constraintType,
      constraintDate: dateEl ? dateEl.value : fallback.constraintDate,
      deadline: deadlineEl ? deadlineEl.value : fallback.deadline,
    };
  }

  function candidateTasks(taskId, values) {
    return tasks().map(function (task) {
      if (String(task.id) !== String(taskId)) return task;
      var copy = JSON.parse(JSON.stringify(task));
      copy.task_mode = values.taskMode;
      copy.taskMode = values.taskMode;
      copy.is_manual = values.taskMode === "manual";
      copy.isManual = values.taskMode === "manual";
      copy.constraint_type = values.constraintType;
      copy.constraintType = values.constraintType;
      copy.constraint_date = values.constraintDate || null;
      copy.constraintDate = values.constraintDate || null;
      copy.deadline = values.deadline || null;
      copy.meta = copy.meta || {};
      copy.meta.task_mode = values.taskMode;
      copy.meta.constraint_type = values.constraintType;
      copy.meta.constraint_date = values.constraintDate || null;
      copy.meta.deadline = values.deadline || null;
      return copy;
    });
  }

  function previewSchedule(taskId, values) {
    if (!window.GBProjectSchedule || typeof window.GBProjectSchedule.schedule !== "function") return null;
    try {
      return window.GBProjectSchedule.schedule(candidateTasks(taskId, values), scheduleOptions());
    } catch (error) {
      return null;
    }
  }

  function previewTaskScheduleRules(taskId) {
    var host = document.getElementById("td-schedule-rules");
    if (!host) return [];
    if (typeof window.ProjectStatusPanel !== "undefined" && window.ProjectStatusPanel &&
        typeof window.ProjectStatusPanel.inspectTask === "function") {
      var oldInspector = document.getElementById("project-task-inspector");
      if (oldInspector && oldInspector.parentNode && oldInspector.parentNode === host.parentNode) {
        oldInspector.parentNode.removeChild(oldInspector);
      }
    }
    var values = formValues(taskId);
    var preview = previewSchedule(taskId, values);
    var notices = preview && Array.isArray(preview.notices) ? preview.notices : [];
    var conflicts = preview && Array.isArray(preview.conflicts) ? preview.conflicts.filter(function (row) {
      return String(row.task_id) === String(taskId) &&
        notices.every(function (notice) { return notice.code !== row.code; });
    }) : [];
    host.innerHTML = "";
    notices.forEach(function (row) {
      var line = document.createElement("p");
      line.setAttribute("data-rule-code", row.code || "");
      line.textContent = conflictLabel(row.code) + ": " + (row.message || row.detail || "");
      host.appendChild(line);
    });
    conflicts.forEach(function (row) {
      var line = document.createElement("p");
      line.setAttribute("data-conflict-code", row.code || "");
      line.textContent = conflictLabel(row.code) + " · " + String(row.required_date || "-") + " → " + String(row.limit_date || "-");
      host.appendChild(line);
    });
    var ackRow = document.getElementById("td-schedule-rules-ack-row");
    if (ackRow) {
      if (notices.length) ackRow.removeAttribute("hidden");
      else ackRow.setAttribute("hidden", "hidden");
    }
    return notices;
  }

  function feedback(taskId, message, tone) {
    var node = document.getElementById("td-schedule-feedback");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }

  function saveTaskScheduling(taskId) {
    var projectId = window.currentProjectId || (window.currentProjectData && window.currentProjectData.id);
    if (!projectId || !taskId) return;
    var values = formValues(taskId);
    var notices = previewTaskScheduleRules(taskId);
    var ack = document.getElementById("td-schedule-rules-ack");
    if (notices.length && (!ack || !ack.checked)) {
      feedback(taskId, t("project-schedule-rules-confirm", "Review and acknowledge the scheduling rules before applying this change."), "error");
      return;
    }
    var payload = {
      task_mode: values.taskMode,
      constraint_type: values.constraintType,
      constraint_date: values.constraintDate || null,
      deadline: values.deadline || null,
    };
    var revision = window.currentProjectData && window.currentProjectData.revision;
    if (revision != null && isFinite(Number(revision))) payload.base_revision = Number(revision);
    feedback(taskId, t("project-task-scheduling-saving", "Saving scheduling…"), "info");
    fetch("/api/projects/" + encodeURIComponent(projectId) + "/tasks/" + encodeURIComponent(taskId), {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(payload),
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: response.ok, status: response.status, data: data };
      });
    }).then(function (result) {
      if (!result.ok) {
        var conflict = typeof window.projectIsConflict === "function"
          ? window.projectIsConflict(result.status, result.data)
          : result.status === 409;
        var reason = conflict && typeof window.projectConflictMessage === "function"
          ? window.projectConflictMessage(result.data)
          : ((result.data && (result.data.error || result.data.message)) || ("HTTP " + result.status));
        feedback(taskId, t("project-task-scheduling-failed", "Could not save scheduling: {error}", { error: reason }), "error");
        return;
      }
      feedback(taskId, t("project-task-scheduling-saved", "Scheduling saved."), "success");
      if (typeof window.loadProjectData === "function") return window.loadProjectData(projectId);
    }).catch(function (error) {
      var reason = error && error.message ? error.message : String(error);
      feedback(taskId, t("project-task-scheduling-failed", "Could not save scheduling: {error}", { error: reason }), "error");
    });
  }

  function syncProjectScheduleDirection() {
    var select = document.getElementById("project-schedule-direction");
    if (!select) return;
    var settings = projectSettings();
    var value = normalizeKey(settings.schedule_direction || settings.scheduleDirection || "forward", "forward");
    select.value = value === "backward" ? "backward" : "forward";
  }

  function updateProjectScheduleDirection(value) {
    var projectId = window.currentProjectId;
    if (!projectId) return;
    var direction = normalizeKey(value, "forward") === "backward" ? "backward" : "forward";
    var payload = { schedule_direction: direction };
    var revision = window.currentProjectData && window.currentProjectData.revision;
    if (revision != null && isFinite(Number(revision))) payload.base_revision = Number(revision);
    fetch("/api/projects/" + encodeURIComponent(projectId), {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(payload),
    }).then(function (response) {
      if (response.ok) return response;
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        throw { status: response.status, data: data };
      });
    }).then(function () {
      if (typeof window.loadProjectData === "function") return window.loadProjectData(projectId);
    }).catch(function (error) {
      syncProjectScheduleDirection();
      if (typeof window.projectAlert === "function") {
        var conflict = typeof window.projectIsConflict === "function"
          ? window.projectIsConflict(error && error.status, error && error.data)
          : !!(error && error.status === 409);
        var reason = conflict && typeof window.projectConflictMessage === "function"
          ? window.projectConflictMessage(error.data)
          : ((error && error.data && (error.data.error || error.data.message)) ||
            (error && error.message) || String(error));
        window.projectAlert(t("project-schedule-direction-failed", "Could not change the scheduling direction: {error}", {
          error: reason,
        }));
      }
    });
  }

  window.showTaskInspector = showTaskInspector;
  window.showSelectedTaskInspector = showSelectedTaskInspector;
  window.taskScheduleMarkup = taskScheduleMarkup;
  window.previewTaskScheduleRules = previewTaskScheduleRules;
  window.saveTaskScheduling = saveTaskScheduling;
  window.syncProjectScheduleDirection = syncProjectScheduleDirection;
  window.updateProjectScheduleDirection = updateProjectScheduleDirection;
  window.ProjectTaskInspector = {
    showTaskInspector: showTaskInspector,
    showSelectedTaskInspector: showSelectedTaskInspector,
    taskScheduleMarkup: taskScheduleMarkup,
    previewTaskScheduleRules: previewTaskScheduleRules,
    saveTaskScheduling: saveTaskScheduling,
    syncProjectScheduleDirection: syncProjectScheduleDirection,
    updateProjectScheduleDirection: updateProjectScheduleDirection,
  };
})(window, document);
