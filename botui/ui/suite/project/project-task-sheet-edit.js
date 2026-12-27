"use strict";

/*
 * #4281 — task-sheet editing, predecessor expressions, rectangular paste,
 * keyboard commands and undo/redo. All dependencies resolve displayed row IDs
 * to stable task UIDs before committing.
 */
(function (window, document) {
  "use strict";

  var EDITABLE_FIELDS = ["wbs", "name", "duration", "start", "finish", "predecessors", "progress"];
  var FIELD_LABEL_KEYS = {
    wbs: "project-col-wbs",
    name: "project-col-task-name",
    duration: "project-col-duration",
    start: "project-col-start",
    finish: "project-col-finish",
    predecessors: "project-col-predecessors",
    progress: "project-col-progress"
  };

  function sheet() { return window.ProjectTaskSheet; }
  function state() { return sheet().state; }
  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (text == null || text === "") text = fallback == null ? key : fallback;
    return String(text).replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
      return params && Object.prototype.hasOwnProperty.call(params, name)
        ? String(params[name]) : token;
    });
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function tasks() {
    if (Array.isArray(window.currentTasks)) return window.currentTasks;
    if (sheet() && sheet().state && Array.isArray(sheet().state.tasks)) return sheet().state.tasks;
    return [];
  }
  function settings() {
    return (window.currentProjectData && window.currentProjectData.settings) || {};
  }
  function projectLocale() {
    if (sheet() && typeof sheet().projectLocale === "function") return sheet().projectLocale();
    return window.gbLocale || "en-US";
  }
  function currentProjectId() {
    return window.currentProjectId || null;
  }
  function baseRevision() {
    var project = window.currentProjectData;
    if (!project || project.revision == null) return undefined;
    var value = Number(project.revision);
    return isFinite(value) ? value : undefined;
  }
  function bumpRevision() {
    var project = window.currentProjectData;
    if (!project || project.revision == null) return;
    var value = Number(project.revision);
    if (isFinite(value)) project.revision = value + 1;
  }
  function withRevision(payload) {
    var body = Object.assign({}, payload || {});
    if (body.base_revision == null) {
      var revision = baseRevision();
      if (revision != null) body.base_revision = revision;
    }
    return body;
  }
  function isConflict(result) {
    return !!(result && (result.status === 409 ||
      (result.data && result.data.code === "revision_conflict")));
  }
  function conflictText() {
    return t("project-edit-conflict", "The project changed elsewhere. Your draft is kept; reload before saving.");
  }
  function errorStatusText(result, fallback) {
    if (isConflict(result)) return conflictText();
    var data = result && result.data;
    if (data && Array.isArray(data.issues) && data.issues.length) {
      return data.issues.map(function (issue) { return issue.message || issue.field; }).join("; ");
    }
    return (data && (data.error || data.message)) || fallback;
  }

  function snapshot() {
    return JSON.parse(JSON.stringify(tasks()));
  }
  function replaceLocalTasks(list) {
    var current = tasks();
    var clone = JSON.parse(JSON.stringify(list || []));
    current.splice.apply(current, [0, current.length].concat(clone));
  }
  function pushUndo(before, createdTaskIds) {
    var s = state();
    var entry = createdTaskIds && createdTaskIds.length
      ? { tasks: before, createdTaskIds: createdTaskIds.slice() }
      : before;
    s.undo.push(entry);
    if (s.undo.length > 80) s.undo.shift();
    s.redo = [];
  }
  function undoEntryTasks(entry) {
    return Array.isArray(entry) ? entry : (entry && Array.isArray(entry.tasks) ? entry.tasks : []);
  }
  function findTask(taskId) {
    return tasks().find(function (task) { return String(task.id) === String(taskId); });
  }
  function refreshViews() {
    var api = sheet();
    if (!api) return;
    api.render(tasks());
    if (typeof window.renderGantt === "function") window.renderGantt(tasks(), window.currentZoom || "week");
    if (typeof window.renderListView === "function") window.renderListView(tasks());
    if (typeof window.renderTimelineView === "function") window.renderTimelineView(tasks());
    if (typeof window.renderBoardView === "function") window.renderBoardView(tasks());
    if (window.ProjectTrackingUI && typeof window.ProjectTrackingUI.refresh === "function") {
      window.ProjectTrackingUI.refresh();
    }
    var selected = api.selectedTask ? api.selectedTask() : null;
    var panel = document.getElementById("task-details");
    if (selected && panel && panel.getAttribute("data-task-id") === String(selected.id) &&
        typeof window.showTaskDetail === "function") {
      window.showTaskDetail(selected.id);
    }
  }

  function parsePredecessorExpression(expr, list, hoursPerDay) {
    var source = Array.isArray(list) ? list : tasks();
    var perDay = Number(hoursPerDay || settings().hours_per_day || 8) || 8;
    var dayTicks = perDay * 600;
    var text = String(expr == null ? "" : expr).trim();
    var result = { dependencies: [], errors: [], tokens: [] };
    if (!text) return result;
    var parts = text.split(/[;,]/).map(function (part) { return part.trim(); }).filter(Boolean);
    var seen = {};
    parts.forEach(function (part) {
      var match = part.match(/^(\d+)\s*(FS|SS|FF|SF)?\s*([+-])?\s*(\d+(?:\.\d+)?)?\s*(d|h|m|min)?$/i);
      if (!match || (match[3] && match[4] == null)) {
        result.errors.push({ field: "predecessors", message: t("project-predecessor-parse-error", "Use expressions like 7FS+2d or 12SS-4h.") + " (" + part + ")" });
        return;
      }
      var displayId = Number(match[1]);
      var target = source[displayId - 1];
      if (!target) {
        result.errors.push({ field: "predecessors", message: t("project-predecessor-row-missing", "Predecessor row { $id } does not exist.", { id: displayId }) });
        return;
      }
      if (seen[String(target.id)]) {
        result.errors.push({ field: "predecessors", message: t("project-predecessor-duplicate", "Predecessor { $id } is listed more than once.", { id: displayId }) });
        return;
      }
      seen[String(target.id)] = true;
      var code = (match[2] || "FS").toUpperCase();
      var type = code === "SS" ? "start_to_start" : code === "FF" ? "finish_to_finish" : code === "SF" ? "start_to_finish" : "finish_to_start";
      var sign = match[3] === "-" ? -1 : 1;
      var value = match[4] != null ? Number(match[4]) : 0;
      var unit = (match[5] || "d").toLowerCase();
      var ticksPerUnit = unit === "h" ? 600 : (unit === "m" || unit === "min" ? 10 : dayTicks);
      var ticks = Math.round(sign * value * ticksPerUnit);
      result.dependencies.push({
        predecessor_id: String(target.id),
        dependency_type: type,
        lag_days: ticks === 0 ? 0 : Math.trunc(ticks / dayTicks),
        lag_working_ticks: ticks,
        display: part
      });
      result.tokens.push(part);
    });
    return result;
  }

  function calendarOptions() {
    var project = window.currentProjectData || {};
    var config = settings();
    return {
      working_days: config.working_days || config.workingDays,
      holidays: config.holidays,
      working_windows: config.working_windows || config.workingWindows,
      calendar_exceptions: config.calendar_exceptions || config.calendarExceptions,
      hours_per_day: config.hours_per_day || config.hoursPerDay,
      project_start: config.project_start || project.start_date || project.startDate,
      project_finish: project.end_date || project.endDate || config.project_finish || config.projectFinish,
      schedule_direction: config.schedule_direction || config.scheduleDirection
    };
  }

  function scheduleFor(list) {
    if (!window.GBProjectSchedule || typeof window.GBProjectSchedule.schedule !== "function") return null;
    try {
      return window.GBProjectSchedule.schedule(list, calendarOptions());
    } catch (error) {
      return null;
    }
  }

  function endDateForDuration(startValue, duration) {
    var days = Number(duration);
    if (!isFinite(days) || days < 0) days = 1;
    if (window.GBProjectSchedule && typeof window.GBProjectSchedule.endDateForWorkingDays === "function") {
      var result = window.GBProjectSchedule.endDateForWorkingDays(startValue, days, calendarOptions());
      if (result) return result;
    }
    var calendar = window.GBProjectCalendar && typeof window.GBProjectCalendar.createCalendar === "function"
      ? window.GBProjectCalendar.createCalendar(calendarOptions()) : null;
    if (calendar && window.GBProjectSchedule && typeof window.GBProjectSchedule.dayNumber === "function") {
      var startDay = window.GBProjectSchedule.dayNumber(startValue);
      if (isFinite(startDay)) {
        return window.GBProjectSchedule.dateFromDay(calendar.shift(calendar.snap(startDay), Math.max(0, Math.round(days) - 1)));
      }
    }
    return startValue;
  }

  function durationBetween(startValue, endValue) {
    if (!startValue || !endValue) return null;
    if (window.GBProjectSchedule && typeof window.GBProjectSchedule.workingDurationDays === "function") {
      var value = window.GBProjectSchedule.workingDurationDays(startValue, endValue, calendarOptions());
      if (isFinite(value) && value > 0) return value;
    }
    if (window.GBProjectSchedule && typeof window.GBProjectSchedule.inclusiveDurationDays === "function") {
      return window.GBProjectSchedule.inclusiveDurationDays(startValue, endValue);
    }
    var start = Date.parse(startValue);
    var end = Date.parse(endValue);
    if (isNaN(start) || isNaN(end) || end < start) return 1;
    return Math.round((end - start) / 86400000) + 1;
  }

  function criticalMilestones(schedule, list) {
    if (!schedule || !schedule.tasks) return [];
    var byId = {};
    (Array.isArray(list) ? list : tasks()).forEach(function (task) { byId[String(task.id)] = task; });
    return Object.keys(schedule.tasks).map(function (id) {
      var entry = schedule.tasks[id];
      var task = byId[String(id)];
      var milestone = !!(entry.isMilestone || entry.is_milestone ||
        (task && (task.is_milestone || task.isMilestone ||
          String(task.task_type || task.taskType || "").toLowerCase() === "milestone")));
      if (!milestone) return null;
      return { id: id, date: entry.earlyFinishDate || entry.earlyStartDate, critical: !!entry.isCritical };
    }).filter(function (entry) { return entry && entry.critical; });
  }

  function formatDayNumber(day, fallback) {
    if (day == null) return fallback == null ? "-" : String(fallback);
    if (typeof window.gbFormatDate === "function") {
      try {
        return window.gbFormatDate(new Date(day * 86400000), {
          locale: projectLocale(), dateStyle: "medium", timeZone: "UTC"
        });
      } catch (error) { /* fall back to the number below */ }
    }
    return String(day);
  }

  function impactMessage(before, after, previewError) {
    if (previewError) return t("project-predecessor-cycle", "That dependency creates a cycle.");
    if (!before || !after) return "";
    var beforeFinish = before.projectEnd;
    var afterFinish = after.projectEnd;
    var finishText = formatDayNumber(beforeFinish);
    var afterText = formatDayNumber(afterFinish);
    var beforeCritical = criticalMilestones(before, tasks());
    var afterCritical = criticalMilestones(after, tasks());
    var changed = afterCritical.filter(function (entry) {
      return !beforeCritical.some(function (old) { return old.id === entry.id && old.critical === true && old.date === entry.date; });
    }).length;
    var message = t("project-impact-preview", "Preview: finish { $before } → { $after }; { $changed } critical milestone(s) changed.", {
      before: finishText, after: afterText, changed: changed
    });
    if (before.spanDays != null && after.spanDays != null && before.spanDays !== after.spanDays) {
      message += " " + t("project-impact-span", "Span { $before }d → { $after }d.", { before: before.spanDays, after: after.spanDays });
    }
    return message;
  }

  function requestHeaders(extra) {
    var headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (typeof window.projectCsrfHeaders === "function") {
      return window.projectCsrfHeaders(headers);
    }
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    } catch (error) { /* cookie access unavailable */ }
    return headers;
  }

  function apiJson(url, method, body) {
    return fetch(url, {
      method: method,
      headers: requestHeaders(),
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

  function putTaskPatch(taskId, patch) {
    var projectId = currentProjectId();
    if (!projectId || !taskId) return Promise.resolve({ ok: false, status: 0, data: null });
    return apiJson("/api/projects/" + encodeURIComponent(projectId) + "/tasks/" + encodeURIComponent(taskId), "PUT", withRevision(patch))
      .then(function (result) {
        if (result.ok) bumpRevision();
        return result;
      });
  }

  function postTask(payload) {
    var projectId = currentProjectId();
    if (!projectId) return Promise.resolve({ ok: false, status: 0, data: null });
    return apiJson("/api/projects/" + encodeURIComponent(projectId) + "/tasks", "POST", withRevision(payload))
      .then(function (result) {
        if (result.ok) bumpRevision();
        return result;
      });
  }

  function deleteTaskApi(taskId) {
    var projectId = currentProjectId();
    if (!projectId || !taskId || typeof window.fetch !== "function") return Promise.resolve({ ok: false, status: 0, data: null });
    var revision = baseRevision();
    var url = "/api/projects/" + encodeURIComponent(projectId) + "/tasks/" + encodeURIComponent(taskId) +
      (revision != null ? "?base_revision=" + encodeURIComponent(String(revision)) : "");
    return fetch(url, {
      method: "DELETE", credentials: "same-origin",
      headers: requestHeaders({ Accept: "application/json" })
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        if (response.ok) bumpRevision();
        return { ok: response.ok, status: response.status, data: data };
      });
    });
  }

  function postDependency(taskId, dep) {
    return apiJson("/api/tasks/" + encodeURIComponent(taskId) + "/dependencies", "POST", withRevision({
      predecessor_id: dep.predecessor_id,
      dependency_type: dep.dependency_type || "finish_to_start",
      lag_days: Number(dep.lag_days || 0),
      lag_working_ticks: dep.lag_working_ticks != null ? dep.lag_working_ticks : undefined
    })).then(function (result) {
      if (result.ok) bumpRevision();
      return result;
    });
  }

  function removeDependencyApi(taskId, predecessorId) {
    return apiJson("/api/tasks/" + encodeURIComponent(taskId) + "/dependencies/remove", "POST", withRevision({
      predecessor_id: predecessorId
    })).then(function (result) {
      if (result.ok) bumpRevision();
      return result;
    });
  }

  function dependencyType(value) {
    if (window.GBProjectSchedule && typeof window.GBProjectSchedule.normalizeType === "function") {
      return window.GBProjectSchedule.normalizeType(value);
    }
    var key = String(value || "finish_to_start").toLowerCase();
    if (key === "ss" || key === "start_to_start") return "start_to_start";
    if (key === "ff" || key === "finish_to_finish") return "finish_to_finish";
    if (key === "sf" || key === "start_to_finish") return "start_to_finish";
    return "finish_to_start";
  }

  function normalizeDependency(dep) {
    if (!dep) return null;
    if (typeof dep === "string" || typeof dep === "number") {
      return { predecessor_id: String(dep), dependency_type: "finish_to_start", lag_days: 0, lag_working_ticks: null };
    }
    var predId = dep.predecessor_id != null ? dep.predecessor_id : dep.predecessorId;
    if (predId == null) return null;
    return {
      predecessor_id: String(predId),
      dependency_type: dependencyType(dep.dependency_type || dep.dependencyType),
      lag_days: Number(dep.lag_days != null ? dep.lag_days : dep.lagDays) || 0,
      lag_working_ticks: dep.lag_working_ticks != null ? Number(dep.lag_working_ticks) : null
    };
  }

  function dependencyListsEqual(a, b) {
    var left = (a || []).map(normalizeDependency).filter(Boolean);
    var right = (b || []).map(normalizeDependency).filter(Boolean);
    if (left.length !== right.length) return false;
    return left.every(function (dep) {
      return right.some(function (other) {
        if (other.predecessor_id !== dep.predecessor_id) return false;
        if (other.dependency_type !== dep.dependency_type) return false;
        if (other.lag_working_ticks != null && dep.lag_working_ticks != null) {
          return other.lag_working_ticks === dep.lag_working_ticks;
        }
        return other.lag_days === dep.lag_days;
      });
    });
  }

  function applyDependencyDiff(taskId, currentDeps, desiredDeps) {
    var current = (currentDeps || []).map(normalizeDependency).filter(Boolean);
    var desired = (desiredDeps || []).map(normalizeDependency).filter(Boolean);
    var removals = current.filter(function (dep) {
      return !desired.some(function (next) { return next.predecessor_id === dep.predecessor_id; });
    });
    var writes = desired.filter(function (next) {
      var existing = current.find(function (dep) { return dep.predecessor_id === next.predecessor_id; });
      if (!existing) return true;
      if (existing.dependency_type !== next.dependency_type) return true;
      if (next.lag_working_ticks != null && existing.lag_working_ticks != null) {
        return next.lag_working_ticks !== existing.lag_working_ticks;
      }
      return next.lag_days !== existing.lag_days;
    });
    var chain = Promise.resolve(true);
    removals.forEach(function (dep) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        return removeDependencyApi(taskId, dep.predecessor_id).then(function (result) { return result.ok; });
      });
    });
    writes.forEach(function (dep) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        return postDependency(taskId, dep).then(function (result) { return result.ok; });
      });
    });
    return chain;
  }

  function applyUpdatedTask(updated) {
    if (!updated || !updated.id) return;
    var list = tasks();
    var index = list.findIndex(function (task) { return String(task.id) === String(updated.id); });
    if (index >= 0) list[index] = updated;
    if (window.taskNameCache) window.taskNameCache[String(updated.id)] = updated.name || updated.id;
  }

  function showCellError(cell, message) {
    if (cell) {
      cell.classList.add("cell-error");
      cell.setAttribute("aria-invalid", "true");
      var node = cell.querySelector(".project-cell-error");
      if (!node) {
        node = document.createElement("span");
        node.className = "project-cell-error";
        node.setAttribute("role", "alert");
        cell.appendChild(node);
      }
      node.textContent = message;
    }
    var live = document.getElementById("project-sheet-cell-error");
    if (live) live.textContent = message || "";
    sheet().setStatus(message, "error");
  }

  function clearCellDomError(cell, taskId, field) {
    delete state().cellErrors[sheet().cellKey(taskId, field)];
    if (!cell) return;
    cell.classList.remove("cell-error");
    cell.removeAttribute("aria-invalid");
    var node = cell.querySelector(".project-cell-error");
    if (node && node.parentNode) node.parentNode.removeChild(node);
  }

  function editingValue(task, field) {
    if (field === "name") return task.name || "";
    if (field === "wbs") return task.wbs || "";
    if (field === "duration") return String(task.duration_days != null ? task.duration_days : 0);
    if (field === "start") return String(task.start_date || task.startDate || "").slice(0, 10);
    if (field === "finish") return String(task.end_date || task.endDate || "").slice(0, 10);
    if (field === "progress") return String(task.percent_complete != null ? task.percent_complete : (task.percentComplete || 0));
    if (field === "predecessors") {
      return sheet().predecessorText ? sheet().predecessorText(task) : "";
    }
    return "";
  }

  function beginEdit(cell) {
    var s = state();
    if (s.editing || !cell) return;
    var taskId = cell.getAttribute("data-task-id");
    var field = cell.getAttribute("data-field");
    var task = findTask(taskId);
    if (!task || EDITABLE_FIELDS.indexOf(field) < 0) return;
    clearCellDomError(cell, taskId, field);
    var input = document.createElement("input");
    input.className = "project-sheet-input";
    input.type = (field === "start" || field === "finish") ? "date" : (field === "duration" || field === "progress") ? "number" : "text";
    if (input.type === "number") {
      input.min = "0";
      input.max = field === "progress" ? "100" : "100000";
      if (field === "duration" || field === "progress") input.step = "1";
    }
    input.value = editingValue(task, field);
    input.setAttribute("aria-label", t(FIELD_LABEL_KEYS[field], field));
    s.editing = { cell: cell, taskId: taskId, field: field, input: input, original: cell.innerHTML };
    cell.innerHTML = "";
    cell.appendChild(input);
    input.focus();
    if (typeof input.select === "function" && input.type === "text") input.select();
  }

  function cancelEdit() {
    var s = state();
    if (!s.editing) return;
    var edit = s.editing;
    s.editing = null;
    clearCellDomError(edit.cell, edit.taskId, edit.field);
    edit.cell.innerHTML = edit.original;
    sheet().focusSelected();
  }

  function handleEditKey(event) {
    var s = state();
    if (!s.editing) return;
    if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); cancelEdit(); return; }
    if (event.key === "Enter") { event.preventDefault(); event.stopPropagation(); commitEdit(); return; }
    if (event.key === "Tab") {
      event.preventDefault(); event.stopPropagation();
      var direction = event.shiftKey ? -1 : 1;
      commitEdit().then(function (ok) {
        if (ok) sheet().moveSelection(0, direction);
      });
    }
  }

  function validIsoDate(value) {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
    var parsed = Date.parse(value + "T00:00:00Z");
    return !isNaN(parsed);
  }

  function validateSimple(field, raw, task) {
    var value = String(raw == null ? "" : raw).trim();
    if (field === "name" && !value) return { error: t("project-task-name-required", "Please enter a task name") };
    if (field === "duration") {
      var days = Number(value);
      if (!isFinite(days) || days < 0 || Math.floor(days) !== days) return { error: t("project-duration-invalid", "Duration must be a whole number of working days.") };
      return { patch: { duration_days: days } };
    }
    if (field === "progress") {
      var pct = Number(value);
      if (!isFinite(pct) || pct < 0 || pct > 100 || Math.floor(pct) !== pct) return { error: t("project-progress-invalid", "Progress must be between 0 and 100.") };
      return { patch: { percent_complete: pct } };
    }
    if (field === "start" || field === "finish") {
      if (!validIsoDate(value)) return { error: t("project-date-invalid", "Enter a date as YYYY-MM-DD.") };
      var start = field === "start" ? value : String(task.start_date || task.startDate || "").slice(0, 10);
      var finish = field === "finish" ? value : String(task.end_date || task.endDate || "").slice(0, 10);
      if (finish && start && finish < start) {
        return { error: t("project-date-order", "Finish cannot be before start.") };
      }
      return { patch: field === "start" ? { start_date: value } : { end_date: value } };
    }
    if (field === "wbs") return { patch: { wbs: value } };
    return { patch: { name: value } };
  }

  function firstDependencyError(taskId, parsed) {
    if (parsed.dependencies.some(function (dep) { return String(dep.predecessor_id) === String(taskId); })) {
      return t("project-predecessor-self", "A task cannot depend on itself.");
    }
    return parsed.errors.length ? parsed.errors[0].message : "";
  }

  function conflictSignature(row) {
    return String(row && row.task_id) + ":" + String(row && row.code);
  }

  function firstNewConflict(before, after) {
    if (!after || !Array.isArray(after.conflicts)) return null;
    var old = {};
    ((before && before.conflicts) || []).forEach(function (row) { old[conflictSignature(row)] = true; });
    return after.conflicts.find(function (row) { return !old[conflictSignature(row)]; }) || null;
  }

  function previewDependencies(task, parsed) {
    var beforeList = tasks();
    var before = scheduleFor(beforeList);
    var previewList = JSON.parse(JSON.stringify(beforeList));
    var target = previewList.find(function (item) { return String(item.id) === String(task.id); });
    if (!target) return { error: "", before: before, after: before };
    target.dependencies = parsed.dependencies.map(function (dep) {
      return { predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type, lag_days: dep.lag_days, lag_working_ticks: dep.lag_working_ticks };
    });
    var after = scheduleFor(previewList);
    if (after && after.hasCycle) return { error: t("project-predecessor-cycle", "That dependency creates a cycle."), before: before, after: null };
    var conflict = firstNewConflict(before, after);
    if (conflict) {
      return { error: t("project-predecessor-conflict", "The dependency conflicts with a task constraint or deadline."), before: before, after: after };
    }
    return { error: "", before: before, after: after };
  }

  function commitPredecessors(taskId, raw, cell) {
    var task = findTask(taskId);
    if (!task) return Promise.resolve(false);
    var parsed = parsePredecessorExpression(raw, tasks(), settings().hours_per_day || 8);
    var fail = firstDependencyError(taskId, parsed);
    if (fail) { showCellError(cell, fail); return Promise.resolve(false); }
    var preview = previewDependencies(task, parsed);
    if (preview.error) { showCellError(cell, preview.error); return Promise.resolve(false); }
    var before = snapshot();
    var existing = Array.isArray(task.dependencies) ? task.dependencies : [];
    var desired = parsed.dependencies.map(function (dep) {
      return { predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type, lag_days: dep.lag_days, lag_working_ticks: dep.lag_working_ticks };
    });
    return applyDependencyDiff(taskId, existing, desired).then(function (ok) {
      if (!ok) {
        showCellError(cell, t("project-dependency-add-failed", "Failed to add dependency"));
        return false;
      }
      var live = findTask(taskId);
      if (live) live.dependencies = desired.slice();
      pushUndo(before);
      clearCellDomError(cell, taskId, "predecessors");
      state().editing = null;
      sheet().setStatus(impactMessage(preview.before, scheduleFor(tasks()), ""), "info");
      refreshViews();
      return true;
    });
  }

  function commitSimpleEdit(edit, raw, task) {
    var validation = validateSimple(edit.field, raw, task);
    if (validation.error) { showCellError(edit.cell, validation.error); return Promise.resolve(false); }
    var before = snapshot();
    var beforeSchedule = scheduleFor(tasks());
    var patch = validation.patch;
    if (edit.field === "duration" && Number(patch.duration_days) === 0) patch.is_milestone = true;
    if (edit.field === "start" && Number(task.duration_days || 0) === 0) patch.end_date = patch.start_date;
    var candidate = Object.assign({}, task, patch);
    if (patch.duration_days != null || patch.start_date != null) {
      var durationValue = candidate.duration_days != null ? candidate.duration_days : null;
      if (durationValue == null) {
        durationValue = durationBetween(candidate.start_date || candidate.startDate, candidate.end_date || candidate.endDate);
      }
      candidate.end_date = endDateForDuration(candidate.start_date || candidate.startDate, durationValue != null ? durationValue : 1);
    }
    return putTaskPatch(edit.taskId, patch).then(function (result) {
      if (!result.ok) {
        showCellError(edit.cell, errorStatusText(result, t("project-task-update-failed", "Could not save the task change.")));
        return false;
      }
      var saved = result.data && result.data.id ? result.data : candidate;
      applyUpdatedTask(saved);
      pushUndo(before);
      clearCellDomError(edit.cell, edit.taskId, edit.field);
      state().editing = null;
      var afterSchedule = scheduleFor(tasks());
      var finish = afterSchedule ? formatDayNumber(afterSchedule.projectEnd) : "-";
      sheet().setStatus(t("project-impact-saved", "Saved — { $finish }.", { finish: finish }), "success");
      if (beforeSchedule && afterSchedule &&
          (afterSchedule.spanDays !== beforeSchedule.spanDays || afterSchedule.projectEnd !== beforeSchedule.projectEnd)) {
        sheet().setStatus(impactMessage(beforeSchedule, afterSchedule, ""), "info");
      }
      refreshViews();
      return true;
    }).catch(function (error) {
      showCellError(edit.cell, t("project-error", "Error: {error}", { error: error && error.message ? error.message : String(error) }));
      return false;
    });
  }

  function commitEdit() {
    var s = state();
    if (!s.editing) return Promise.resolve(false);
    var edit = s.editing;
    var raw = edit.input.value;
    var task = findTask(edit.taskId);
    if (!task) { cancelEdit(); return Promise.resolve(false); }
    if (edit.field === "predecessors") return commitPredecessors(edit.taskId, raw, edit.cell);
    return commitSimpleEdit(edit, raw, task);
  }

  function nudgeTask(taskId, days) {
    var task = findTask(taskId);
    if (!task) return;
    var beforeSchedule = scheduleFor(tasks());
    var schedule = beforeSchedule;
    var calendar = schedule && schedule.calendar;
    if (!calendar && window.GBProjectCalendar && typeof window.GBProjectCalendar.createCalendar === "function") {
      calendar = window.GBProjectCalendar.createCalendar(calendarOptions());
    }
    var startValue = task.start_date || task.startDate;
    var endValue = task.end_date || task.endDate;
    if (!calendar || !window.GBProjectSchedule || typeof window.GBProjectSchedule.dayNumber !== "function") return;
    var startDay = window.GBProjectSchedule.dayNumber(startValue);
    var endDay = window.GBProjectSchedule.dayNumber(endValue);
    if (!isFinite(startDay) || !isFinite(endDay)) return;
    var duration = Math.max(1, endDay - startDay + 1);
    var newStart = calendar.shift(startDay, days);
    var newEnd = calendar.shift(newStart, duration - 1);
    var patch = {
      start_date: window.GBProjectSchedule.dateFromDay(newStart),
      end_date: window.GBProjectSchedule.dateFromDay(newEnd)
    };
    var before = snapshot();
    var candidate = Object.assign({}, task, patch);
    putTaskPatch(taskId, patch).then(function (result) {
      if (!result.ok) {
        sheet().setStatus(errorStatusText(result, t("project-task-update-failed", "Could not save the task change.")), "error");
        return;
      }
      applyUpdatedTask(result.data && result.data.id ? result.data : candidate);
      pushUndo(before);
      var after = scheduleFor(tasks());
      sheet().setStatus(impactMessage(beforeSchedule, after, ""), "info");
      refreshViews();
    }).catch(function (error) {
      sheet().setStatus(t("project-error", "Error: {error}", { error: error && error.message ? error.message : String(error) }), "error");
    });
  }

  function recalculateStructure(list) {
    var stack = [];
    list.forEach(function (task, index) {
      var rawLevel = task.outline_level != null ? task.outline_level : task.outlineLevel;
      var level = Math.max(1, Math.min(20, Math.round(Number(rawLevel) || 1)));
      task.outline_level = level;
      if (stack.length > level) stack.length = level;
      while (stack.length < level) stack.push(0);
      stack[level - 1] += 1;
      task.wbs = stack.join(".");
      var parent = null;
      for (var i = index - 1; i >= 0; i -= 1) {
        var previousLevel = Math.max(1, Number(list[i].outline_level) || 1);
        if (previousLevel < level) {
          if (previousLevel === level - 1) parent = list[i].id;
          break;
        }
      }
      task.parent_id = parent;
      task.is_summary = false;
    });
    list.forEach(function (task, index) {
      var level = Math.max(1, Number(task.outline_level) || 1);
      var next = list[index + 1];
      if (next && (Number(next.outline_level) || 1) > level) task.is_summary = true;
    });
    return list;
  }

  function fieldValueForCompare(value) {
    return value == null ? "" : String(value);
  }

  function structuralDirty(list, persistedById) {
    var dirty = [];
    list.forEach(function (task) {
      var saved = persistedById[String(task.id)];
      if (!saved) return;
      var patch = {};
      if (fieldValueForCompare(task.wbs) !== fieldValueForCompare(saved.wbs)) patch.wbs = task.wbs;
      if (Number(task.outline_level || 1) !== Number(saved.outline_level || 1)) patch.outline_level = Number(task.outline_level || 1);
      if (fieldValueForCompare(task.parent_id != null ? task.parent_id : task.parentId) !==
          fieldValueForCompare(saved.parent_id != null ? saved.parent_id : saved.parentId)) {
        patch.parent_id = task.parent_id != null ? task.parent_id : null;
      }
      if (!!task.is_summary !== !!saved.is_summary) patch.is_summary = !!task.is_summary;
      if (Object.keys(patch).length) dirty.push({ taskId: task.id, patch: patch });
    });
    return dirty;
  }

  function persistDirty(dirty) {
    var chain = Promise.resolve({ ok: true, results: [] });
    dirty.forEach(function (item) {
      chain = chain.then(function (outcome) {
        if (!outcome.ok) return outcome;
        return putTaskPatch(item.taskId, item.patch).then(function (result) {
          if (!result.ok) return { ok: false, result: result, results: outcome.results };
          if (result.data) applyUpdatedTask(result.data);
          outcome.results.push(result.data || item);
          return outcome;
        });
      });
    });
    return chain;
  }

  function insertTask() {
    var projectId = currentProjectId();
    if (!projectId) return;
    var selected = sheet().selectedTask();
    var start = selected ? (selected.start_date || selected.startDate) : (typeof window.projectToday === "function" ? window.projectToday() : new Date().toISOString().slice(0, 10));
    var before = snapshot();
    var persistedById = {};
    before.forEach(function (task) { persistedById[String(task.id)] = task; });
    var provisional = JSON.parse(JSON.stringify(tasks()));
    var insertIndex = selected ? provisional.findIndex(function (task) { return String(task.id) === String(selected.id); }) + 1 : provisional.length;
    var placeholderId = "__inserted_" + Date.now();
    var placeholder = {
      id: placeholderId,
      name: t("project-new-task-name", "New task"),
      start_date: start,
      end_date: start,
      duration_days: 1,
      outline_level: selected ? Math.max(1, Number(selected.outline_level || 1)) : 1,
      dependencies: []
    };
    provisional.splice(insertIndex, 0, placeholder);
    recalculateStructure(provisional);
    var payload = {
      name: placeholder.name,
      start_date: placeholder.start_date,
      duration_days: 1,
      wbs: placeholder.wbs,
      outline_level: placeholder.outline_level
    };
    if (placeholder.parent_id) payload.parent_id = placeholder.parent_id;
    postTask(payload).then(function (result) {
      if (!result.ok || !result.data) {
        sheet().setStatus(errorStatusText(result, t("project-create-task-failed", "Failed to create task")), "error");
        return;
      }
      var created = result.data;
      var persisted = Object.assign({}, created);
      persistedById[String(created.id)] = persisted;
      var list = tasks();
      var actualIndex = selected ? list.findIndex(function (task) { return String(task.id) === String(selected.id); }) + 1 : list.length;
      created.outline_level = placeholder.outline_level;
      created.parent_id = placeholder.parent_id || null;
      created.wbs = placeholder.wbs;
      created.end_date = created.end_date || placeholder.end_date;
      list.splice(actualIndex, 0, created);
      recalculateStructure(list);
      var dirty = structuralDirty(list, persistedById);
      persistDirty(dirty).then(function (outcome) {
        if (!outcome.ok) {
          var conflict = outcome.result;
          replaceLocalTasks(before);
          deleteTaskApi(created.id);
          sheet().setStatus(errorStatusText(conflict, t("project-task-update-failed", "Could not save the task change.")), "error");
          refreshViews();
          return;
        }
        pushUndo(before, [created.id]);
        sheet().selectTask(created.id, true);
        refreshViews();
        sheet().setStatus(t("project-task-inserted", "Task inserted."), "success");
      });
    }).catch(function (error) {
      sheet().setStatus(t("project-error", "Error: {error}", { error: error && error.message ? error.message : String(error) }), "error");
    });
  }

  function indentTask(direction) {
    var selected = sheet().selectedTask();
    if (!selected) return;
    var list = tasks();
    var index = list.findIndex(function (task) { return String(task.id) === String(selected.id); });
    if (index < 0) return;
    var level = Math.max(1, Number(selected.outline_level || 1));
    if (direction > 0) {
      if (index === 0) {
        sheet().setStatus(t("project-indent-first", "The first row cannot be indented."), "error");
        return;
      }
    }
    var target = Math.max(1, direction > 0 ? level + 1 : level - 1);
    if (target === level) return;
    var before = snapshot();
    var persistedById = {};
    before.forEach(function (task) { persistedById[String(task.id)] = task; });
    selected.outline_level = target;
    recalculateStructure(list);
    var dirty = structuralDirty(list, persistedById);
    if (!dirty.length) { refreshViews(); return; }
    persistDirty(dirty).then(function (outcome) {
      if (!outcome.ok) {
        replaceLocalTasks(before);
        sheet().setStatus(errorStatusText(outcome.result, t("project-task-update-failed", "Could not save the task change.")), "error");
        refreshViews();
        return;
      }
      pushUndo(before);
      refreshViews();
      sheet().setStatus(t(direction > 0 ? "project-indent-done" : "project-outdent-done", direction > 0 ? "Task indented." : "Task outdented."), "success");
    }).catch(function (error) {
      replaceLocalTasks(before);
      sheet().setStatus(t("project-error", "Error: {error}", { error: error && error.message ? error.message : String(error) }), "error");
      refreshViews();
    });
  }

  function selectedRowsForLink() {
    var rows = sheet().visibleRows().filter(function (row) { return state().selectedIds[String(row.task.id)]; });
    if (!rows.length) {
      var current = sheet().selectedRow();
      if (current) rows = [current];
    }
    return rows;
  }

  function linkTasks(unlink) {
    var selectedRows = selectedRowsForLink();
    if (!selectedRows.length) return;
    var jobs = [];
    if (unlink) {
      selectedRows.forEach(function (row) {
        var deps = Array.isArray(row.task.dependencies) ? row.task.dependencies : [];
        deps.forEach(function (dep) {
          jobs.push({ kind: "remove", taskId: row.task.id, body: { predecessor_id: dep.predecessor_id || dep } });
        });
      });
    } else if (selectedRows.length < 2) {
      var current = selectedRows[0];
      var rows = sheet().visibleRows();
      var index = rows.indexOf(current);
      if (index <= 0) {
        sheet().setStatus(t("project-link-needs-predecessor", "Select a task with a previous row to link."), "error");
        return;
      }
      jobs.push(linkJob(current.task, rows[index - 1].task));
    } else {
      selectedRows.sort(function (a, b) { return a.index - b.index; });
      for (var i = 1; i < selectedRows.length; i += 1) jobs.push(linkJob(selectedRows[i].task, selectedRows[i - 1].task));
    }
    if (!jobs.length) {
      sheet().setStatus(t("project-undo-empty", "Nothing to undo."), "info");
      return;
    }
    var before = snapshot();
    var previewList = JSON.parse(JSON.stringify(tasks()));
    jobs.forEach(function (job) {
      var target = previewList.find(function (item) { return String(item.id) === String(job.taskId); });
      if (!target) return;
      target.dependencies = Array.isArray(target.dependencies) ? target.dependencies : [];
      if (job.kind === "add") {
        target.dependencies = target.dependencies.filter(function (dep) {
          return String(dep.predecessor_id || dep) !== String(job.body.predecessor_id);
        });
        target.dependencies.push({ predecessor_id: job.body.predecessor_id, dependency_type: job.body.dependency_type, lag_days: job.body.lag_days, lag_working_ticks: job.body.lag_working_ticks });
      } else {
        target.dependencies = target.dependencies.filter(function (dep) {
          return String(dep.predecessor_id || dep) !== String(job.body.predecessor_id);
        });
      }
    });
    var beforeSchedule = scheduleFor(tasks());
    var afterSchedule = scheduleFor(previewList);
    if (afterSchedule && afterSchedule.hasCycle) {
      sheet().setStatus(t("project-predecessor-cycle", "That dependency creates a cycle."), "error");
      return;
    }
    var conflict = firstNewConflict(beforeSchedule, afterSchedule);
    if (conflict) {
      sheet().setStatus(t("project-predecessor-conflict", "The dependency conflicts with a task constraint or deadline."), "error");
      return;
    }
    var chain = Promise.resolve(true);
    jobs.forEach(function (job) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        return (job.kind === "add" ? postDependency(job.taskId, job.body) : removeDependencyApi(job.taskId, job.body.predecessor_id))
          .then(function (result) { return result.ok; });
      });
    });
    chain.then(function (ok) {
      if (!ok) {
        replaceLocalTasks(before);
        refreshViews();
        sheet().setStatus(t("project-dependency-add-failed", "Failed to add dependency"), "error");
        return;
      }
      jobs.forEach(function (job) {
        var target = findTask(job.taskId);
        if (!target) return;
        target.dependencies = Array.isArray(target.dependencies) ? target.dependencies : [];
        if (job.kind === "add") {
          target.dependencies = target.dependencies.filter(function (dep) {
            return String(dep.predecessor_id || dep) !== String(job.body.predecessor_id);
          });
          target.dependencies.push({ predecessor_id: job.body.predecessor_id, dependency_type: job.body.dependency_type, lag_days: job.body.lag_days, lag_working_ticks: job.body.lag_working_ticks });
        } else {
          target.dependencies = target.dependencies.filter(function (dep) {
            return String(dep.predecessor_id || dep) !== String(job.body.predecessor_id);
          });
        }
      });
      pushUndo(before);
      sheet().setStatus(impactMessage(beforeSchedule, afterSchedule, ""), "info");
      refreshViews();
    });
  }

  function linkJob(successor, predecessor) {
    return {
      kind: "add",
      taskId: successor.id,
      body: { predecessor_id: predecessor.id, dependency_type: "finish_to_start", lag_days: 0, lag_working_ticks: 0 }
    };
  }

  function parseClipboardText(text) {
    var decoder = window.GBTabularText;
    if (decoder && typeof decoder.decodeSafe === "function") {
      var decoded = decoder.decodeSafe(text);
      if (decoded.ok) return decoded.rows;
      if (sheet && typeof sheet().setStatus === "function") {
        sheet().setStatus(decoded.message, "error");
      }
      return [];
    }
    var delimiter = text.indexOf("\t") >= 0 ? "\t" : ",";
    var rows = [];
    var row = [];
    var cell = "";
    var inQuotes = false;
    for (var i = 0; i < text.length; i += 1) {
      var ch = text.charAt(i);
      if (inQuotes) {
        if (ch === "\"") {
          if (text.charAt(i + 1) === "\"") { cell += "\""; i += 1; }
          else inQuotes = false;
        } else {
          cell += ch;
        }
      } else if (ch === "\"" && cell === "") {
        inQuotes = true;
      } else if (ch === delimiter) {
        row.push(cell); cell = "";
      } else if (ch === "\n") {
        row.push(cell); rows.push(row); row = []; cell = "";
      } else if (ch === "\r") {
        if (text.charAt(i + 1) === "\n") i += 1;
        row.push(cell); rows.push(row); row = []; cell = "";
      } else {
        cell += ch;
      }
    }
    if (cell.length || row.length) { row.push(cell); rows.push(row); }
    if (rows.length && rows[rows.length - 1].every(function (value) { return value === ""; })) rows.pop();
    return rows;
  }

  function compareWbs(left, right) {
    var leftParts = String(left || "").split(".");
    var rightParts = String(right || "").split(".");
    var length = Math.max(leftParts.length, rightParts.length);
    for (var i = 0; i < length; i += 1) {
      if (leftParts[i] == null) return -1;
      if (rightParts[i] == null) return 1;
      var leftNumber = /^\d+$/.test(leftParts[i]) ? Number(leftParts[i]) : NaN;
      var rightNumber = /^\d+$/.test(rightParts[i]) ? Number(rightParts[i]) : NaN;
      if (isFinite(leftNumber) && isFinite(rightNumber)) {
        if (leftNumber !== rightNumber) return leftNumber < rightNumber ? -1 : 1;
      } else if (leftParts[i] !== rightParts[i]) {
        return leftParts[i] < rightParts[i] ? -1 : 1;
      }
    }
    return 0;
  }

  function defaultStartDate(visible, startRowIndex) {
    var selected = visible[startRowIndex];
    if (selected && selected.task) return selected.task.start_date || selected.task.startDate || "";
    var project = window.currentProjectData || {};
    var settingsValue = settings();
    return settingsValue.project_start || project.start_date || project.startDate ||
      (typeof window.projectToday === "function" ? window.projectToday() : new Date().toISOString().slice(0, 10));
  }

  function rowLabel(rowNumber) {
    return t("project-row-label", "Row { $row }", { row: rowNumber });
  }

  function rowLabelFor(taskId, fallbackId) {
    var id = taskId != null ? taskId : fallbackId;
    if (id == null) return "";
    var index = tasks().findIndex(function (task) { return String(task.id) === String(id); });
    return index >= 0 ? rowLabel(index + 1) : "";
  }

  function errorRowLabel(error) {
    if (error.task && error.task.id != null) {
      var index = tasks().findIndex(function (task) { return String(task.id) === String(error.task.id); });
      if (index >= 0) return rowLabel(index + 1);
    }
    return rowLabel(Number(error.row || 0) + 1);
  }

  function handlePaste(event) {
    var clipboard = event.clipboardData || window.clipboardData;
    if (!clipboard) return;
    var text = clipboard.getData("text/plain") || clipboard.getData("Text") || "";
    if (!text) return;
    event.preventDefault();
    var matrix = parseClipboardText(text);
    if (!matrix.length) return;
    var visible = sheet().visibleRows();
    var columns = sheet().COLUMNS.filter(function (field) { return EDITABLE_FIELDS.indexOf(field) >= 0; });
    var selected = state().selected;
    var startRowIndex = Math.min(selected.row, Math.max(0, visible.length - 1));
    if (!visible.length) startRowIndex = 0;
    var startFieldIndex = columns.indexOf(sheet().COLUMNS[selected.col]);
    if (startFieldIndex < 0) {
      for (var col = selected.col; col < sheet().COLUMNS.length; col += 1) {
        var nextIndex = columns.indexOf(sheet().COLUMNS[col]);
        if (nextIndex >= 0) { startFieldIndex = nextIndex; break; }
      }
      if (startFieldIndex < 0) startFieldIndex = 0;
    }
    var previewList = JSON.parse(JSON.stringify(tasks()));
    var targets = [];
    var newPlaceholders = [];
    matrix.forEach(function (cells, r) {
      var visibleRow = visible[startRowIndex + r];
      if (visibleRow) {
        var existing = previewList.find(function (task) { return String(task.id) === String(visibleRow.task.id); });
        if (existing) targets[r] = { task: existing, isNew: false, key: String(existing.id), touched: {} };
        return;
      }
      var blank = cells.every(function (cell) { return String(cell == null ? "" : cell).trim() === ""; });
      if (blank) return;
      var placeholder = {
        id: "__new_" + newPlaceholders.length + "_" + r,
        name: t("project-new-task-name", "New task"),
        start_date: defaultStartDate(visible, startRowIndex),
        end_date: defaultStartDate(visible, startRowIndex),
        duration_days: 1,
        percent_complete: 0,
        outline_level: 1,
        dependencies: []
      };
      previewList.push(placeholder);
      newPlaceholders.push(placeholder);
      targets[r] = { task: placeholder, isNew: true, key: String(placeholder.id), touched: {} };
    });

    var errors = [];
    var changedTargets = [];
    matrix.forEach(function (cells, r) {
      var info = targets[r];
      if (!info) return;
      var task = info.task;
      var predRaw = null;
      for (var c = 0; c < cells.length; c += 1) {
        var field = columns[startFieldIndex + c];
        if (!field) break;
        var raw = String(cells[c] == null ? "" : cells[c]).trim();
        info.touched[field] = true;
        if (field === "predecessors") { predRaw = raw; continue; }
        var validation = validateSimple(field, raw, task);
        if (validation.error) {
          errors.push({ task: task, field: field, message: validation.error, row: r });
          continue;
        }
        Object.keys(validation.patch).forEach(function (key) { task[key] = validation.patch[key]; });
        if (field === "duration" && task.start_date) {
          task.end_date = endDateForDuration(task.start_date, task.duration_days);
        }
      }
      if (info.touched.duration && !info.touched.finish && task.start_date) {
        task.end_date = endDateForDuration(task.start_date, task.duration_days);
      }
      if (info.touched.start && !info.touched.finish && !info.touched.duration && task.start_date) {
        var existingDuration = Number(task.duration_days != null ? task.duration_days : 1);
        task.end_date = endDateForDuration(task.start_date, existingDuration);
      }
      if (info.isNew && info.touched.finish && !info.touched.duration && task.start_date && task.end_date) {
        task.duration_days = durationBetween(task.start_date, task.end_date);
      }
      if (predRaw != null) {
        var parsed = parsePredecessorExpression(predRaw, previewList, settings().hours_per_day || 8);
        var fail = firstDependencyError(task.id, parsed);
        if (fail) {
          info.dependencyError = fail;
          errors.push({ task: task, field: "predecessors", message: fail, row: r });
        } else {
          task.dependencies = parsed.dependencies.map(function (dep) {
            return { predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type, lag_days: dep.lag_days, lag_working_ticks: dep.lag_working_ticks };
          });
        }
      }
      if (info.touched.duration && Number(task.duration_days) === 0) task.is_milestone = true;
      if (!errors.some(function (error) { return error.task === task && error.field !== "predecessors"; }) &&
          Object.keys(info.touched).length) {
        changedTargets.push(info);
      }
    });

    var hardErrors = errors.filter(function (error) { return error.field !== "predecessors"; });
    if (hardErrors.length) {
      hardErrors.forEach(function (error) {
        if (error.task && String(error.task.id).indexOf("__new_") !== 0) {
          state().cellErrors[sheet().cellKey(error.task.id, error.field)] = error.message;
        }
      });
      refreshViews();
      sheet().setStatus(hardErrors[0].message + " (" + errorRowLabel(hardErrors[0]) + ")", "error");
      return;
    }
    var pasteCellErrors = errors.slice();

    var beforeSchedule = scheduleFor(tasks());
    var previewSchedule = scheduleFor(previewList);
    if (previewSchedule && previewSchedule.hasCycle) {
      changedTargets.forEach(function (info) {
        if (!info.isNew) state().cellErrors[sheet().cellKey(info.task.id, "predecessors")] = t("project-predecessor-cycle", "That dependency creates a cycle.");
      });
      refreshViews();
      sheet().setStatus(t("project-predecessor-cycle", "That dependency creates a cycle."), "error");
      return;
    }
    var conflict = firstNewConflict(beforeSchedule, previewSchedule);
    if (conflict) {
      var conflictMessage = t("project-predecessor-conflict", "The dependency conflicts with a task constraint or deadline.");
      changedTargets.forEach(function (info) {
        if (!info.isNew) state().cellErrors[sheet().cellKey(info.task.id, "predecessors")] = conflictMessage;
      });
      refreshViews();
      sheet().setStatus(conflictMessage, "error");
      return;
    }

    var structurePreview = JSON.parse(JSON.stringify(previewList));
    recalculateStructure(structurePreview);
    newPlaceholders.forEach(function (placeholder) {
      var computed = structurePreview.find(function (task) { return String(task.id) === String(placeholder.id); });
      if (computed) {
        placeholder.wbs = computed.wbs;
        placeholder.is_summary = false;
      }
      placeholder.name = placeholder.name || t("project-new-task-name", "New task");
      placeholder.duration_days = Number(placeholder.duration_days != null ? placeholder.duration_days : 1);
      if (!(placeholder.duration_days >= 0)) placeholder.duration_days = 1;
      if (placeholder.duration_days === 0) placeholder.is_milestone = true;
      placeholder.end_date = endDateForDuration(placeholder.start_date, placeholder.duration_days);
    });

    var before = snapshot();
    var beforeById = {};
    before.forEach(function (task) { beforeById[String(task.id)] = task; });
    var createdByPlaceholder = {};
    var idRemap = {};
    var createdIds = [];
    var resultById = {};
    var chain = Promise.resolve(true);

    newPlaceholders.forEach(function (placeholder) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var payload = {
          name: placeholder.name,
          start_date: placeholder.start_date,
          duration_days: placeholder.duration_days,
          wbs: placeholder.wbs,
          outline_level: placeholder.outline_level || 1,
          is_milestone: !!(placeholder.is_milestone || placeholder.isMilestone)
        };
        if (placeholder.parent_id) payload.parent_id = placeholder.parent_id;
        return postTask(payload).then(function (result) {
          if (!result.ok || !result.data) return false;
          var created = result.data;
          createdByPlaceholder[String(placeholder.id)] = created;
          idRemap[String(placeholder.id)] = String(created.id);
          createdIds.push(String(created.id));
          if (Number(placeholder.percent_complete || 0) !== Number(created.percent_complete || 0)) {
            return putTaskPatch(created.id, { percent_complete: Number(placeholder.percent_complete || 0) }).then(function (patchResult) {
              if (!patchResult.ok) return false;
              if (patchResult.data) {
                createdByPlaceholder[String(placeholder.id)] = patchResult.data;
                resultById[String(created.id)] = patchResult.data;
              }
              return true;
            });
          }
          resultById[String(created.id)] = created;
          return true;
        });
      });
    });

    changedTargets.forEach(function (info) {
      if (info.isNew) return;
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var taskId = String(info.task.id);
        var original = beforeById[taskId];
        if (!original) return true;
        var preview = info.task;
        var patch = {};
        if (info.touched.name && preview.name !== original.name) patch.name = preview.name;
        if (info.touched.wbs && preview.wbs !== original.wbs) patch.wbs = preview.wbs;
        if (info.touched.duration && Number(preview.duration_days) !== Number(original.duration_days)) patch.duration_days = Number(preview.duration_days);
        if (info.touched.duration && !!preview.is_milestone !== !!original.is_milestone) patch.is_milestone = !!preview.is_milestone;
        if (info.touched.start && String(preview.start_date || "") !== String(original.start_date || "")) {
          patch.start_date = preview.start_date;
          if (!info.touched.finish && Number(preview.duration_days || 0) === 0) patch.end_date = preview.end_date || preview.start_date;
        }
        if (info.touched.finish && String(preview.end_date || "") !== String(original.end_date || "")) patch.end_date = preview.end_date;
        if (info.touched.progress && Number(preview.percent_complete || 0) !== Number(original.percent_complete || 0)) patch.percent_complete = Number(preview.percent_complete || 0);
        if (!Object.keys(patch).length) {
          resultById[taskId] = preview;
          return true;
        }
        return putTaskPatch(taskId, patch).then(function (result) {
          if (!result.ok) return false;
          resultById[taskId] = result.data || Object.assign({}, preview);
          return true;
        });
      });
    });

    changedTargets.forEach(function (info) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var taskId = info.isNew ? idRemap[String(info.task.id)] : String(info.task.id);
        if (!taskId) return true;
        var desired = (info.task.dependencies || []).map(function (dep) {
          var normalized = normalizeDependency(dep);
          if (!normalized) return null;
          normalized.predecessor_id = idRemap[normalized.predecessor_id] || normalized.predecessor_id;
          return normalized;
        }).filter(Boolean);
        var current = info.isNew ? [] : ((beforeById[String(info.task.id)] || {}).dependencies || []);
        var currentMapped = current.map(function (dep) {
          var normalized = normalizeDependency(dep);
          if (!normalized) return null;
          normalized.predecessor_id = idRemap[normalized.predecessor_id] || normalized.predecessor_id;
          return normalized;
        }).filter(Boolean);
        info.finalDependencies = desired;
        info.finalTaskId = taskId;
        return applyDependencyDiff(taskId, currentMapped, desired).then(function (done) { return done; });
      });
    });

    chain.then(function (ok) {
      if (!ok) {
        createdIds.forEach(function (id) { deleteTaskApi(id); });
        sheet().setStatus(t("project-task-update-failed", "Could not save the task change."), "error");
        refreshViews();
        return;
      }
      var list = tasks();
      var wbsTouched = changedTargets.some(function (info) { return !info.isNew && info.touched.wbs; });
      changedTargets.forEach(function (info) {
        if (info.isNew) return;
        var taskId = String(info.task.id);
        var original = beforeById[taskId];
        var saved = resultById[taskId];
        if (!saved) return;
        var target = list.find(function (task) { return String(task.id) === taskId; });
        if (!target) return;
        var merged = Object.assign({}, original, saved);
        if (info.finalDependencies) merged.dependencies = info.finalDependencies;
        var index = list.indexOf(target);
        if (index >= 0) list[index] = merged;
      });
      newPlaceholders.forEach(function (placeholder) {
        var oldKey = String(placeholder.id);
        var newId = idRemap[oldKey];
        if (!newId) return;
        var saved = resultById[newId] || createdByPlaceholder[oldKey];
        if (!saved) return;
        saved.dependencies = placeholder.dependencies.map(function (dep) {
          var normalized = normalizeDependency(dep);
          if (!normalized) return null;
          normalized.predecessor_id = idRemap[normalized.predecessor_id] || normalized.predecessor_id;
          return normalized;
        }).filter(Boolean);
        list.push(saved);
      });
      if (newPlaceholders.length || wbsTouched) {
        list.sort(function (a, b) {
          return compareWbs(a.wbs, b.wbs);
        });
      }
      changedTargets.forEach(function (info) {
        var taskId = info.isNew ? info.finalTaskId : String(info.task.id);
        if (!taskId) return;
        Object.keys(info.touched).forEach(function (field) {
          delete state().cellErrors[sheet().cellKey(taskId, field)];
        });
      });
      pasteCellErrors.forEach(function (error) {
        var info = changedTargets.find(function (item) { return item.task === error.task; });
        var taskId = info ? (info.isNew ? info.finalTaskId : String(info.task.id)) : String(error.task && error.task.id);
        if (!taskId || taskId.indexOf("__new_") === 0) return;
        state().cellErrors[sheet().cellKey(taskId, error.field)] = error.message;
      });
      pushUndo(before, createdIds);
      var afterSchedule = scheduleFor(tasks());
      var impact = impactMessage(beforeSchedule, afterSchedule, "");
      if (pasteCellErrors.length) {
        var firstError = pasteCellErrors[0];
        var errorInfo = changedTargets.find(function (item) { return item.task === firstError.task; });
        var errorTaskId = errorInfo && errorInfo.isNew ? errorInfo.finalTaskId : (firstError.task && firstError.task.id);
        var message = firstError.message;
        if (impact) message = impact + " · " + message;
        var rowText = rowLabelFor(errorTaskId);
        sheet().setStatus(message + (rowText ? " (" + rowText + ")" : ""), "error");
      } else {
        sheet().setStatus(impact || t("project-paste-done", "Pasted { $rows } row(s).", { rows: changedTargets.length }), impact ? "info" : "success");
      }
      refreshViews();
    });
  }

  function createTaskFromSnapshot(saved) {
    var payload = {
      name: saved.name || t("project-new-task-name", "New task"),
      start_date: saved.start_date || saved.startDate || new Date().toISOString().slice(0, 10),
      duration_days: Number(saved.duration_days != null ? saved.duration_days : 1),
      wbs: saved.wbs,
      outline_level: saved.outline_level || 1,
      is_milestone: !!(saved.is_milestone || saved.isMilestone)
    };
    if (saved.parent_id && !String(saved.parent_id).startsWith("__")) payload.parent_id = saved.parent_id;
    return postTask(payload).then(function (result) {
      if (!result.ok || !result.data) return null;
      return result.data;
    });
  }

  function restoreSnapshot(snapshotTasks) {
    var current = snapshot();
    var currentById = {};
    current.forEach(function (task) { currentById[String(task.id)] = task; });
    var wantedById = {};
    (snapshotTasks || []).forEach(function (task) { wantedById[String(task.id)] = task; });
    var extraIds = current.filter(function (task) { return !wantedById[String(task.id)]; })
      .map(function (task) { return String(task.id); });
    var idRemap = {};
    var chain = Promise.resolve(true);

    extraIds.forEach(function (taskId) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        return deleteTaskApi(taskId).then(function (result) { return result.ok; });
      });
    });

    (snapshotTasks || []).forEach(function (saved) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var live = currentById[String(saved.id)];
        if (!live) {
          return createTaskFromSnapshot(saved).then(function (created) {
            if (!created) return false;
            idRemap[String(saved.id)] = String(created.id);
            var pct = Number(saved.percent_complete || 0);
            if (pct > 0) {
              return putTaskPatch(created.id, { percent_complete: pct }).then(function (result) { return result.ok; });
            }
            return true;
          });
        }
        var patch = {};
        ["name", "start_date", "end_date", "duration_days", "wbs", "outline_level", "is_summary", "is_milestone", "percent_complete"].forEach(function (field) {
          var left = saved[field];
          var right = live[field];
          if (field === "percent_complete") {
            if (Number(left || 0) !== Number(right || 0)) patch[field] = Number(left || 0);
          } else if (fieldValueForCompare(left) !== fieldValueForCompare(right)) {
            patch[field] = left == null ? null : left;
          }
        });
        if (saved.parent_id !== live.parent_id && saved.parent_id != null) patch.parent_id = saved.parent_id;
        if (!Object.keys(patch).length) return true;
        return putTaskPatch(saved.id, patch).then(function (result) { return result.ok; });
      });
    });

    (snapshotTasks || []).forEach(function (saved) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var taskId = idRemap[String(saved.id)] || String(saved.id);
        var live = currentById[String(saved.id)];
        var desired = (saved.dependencies || []).map(function (dep) {
          var normalized = normalizeDependency(dep);
          if (!normalized) return null;
          normalized.predecessor_id = idRemap[normalized.predecessor_id] || normalized.predecessor_id;
          return normalized;
        }).filter(Boolean);
        var currentDeps = live ? (live.dependencies || []).map(function (dep) {
          var normalized = normalizeDependency(dep);
          if (!normalized) return null;
          normalized.predecessor_id = idRemap[normalized.predecessor_id] || normalized.predecessor_id;
          return normalized;
        }).filter(Boolean) : [];
        if (dependencyListsEqual(currentDeps, desired)) return true;
        return applyDependencyDiff(taskId, currentDeps, desired);
      });
    });

    return chain.then(function (ok) {
      if (!ok) return false;
      var finalTasks = (snapshotTasks || []).map(function (saved) {
        var copy = JSON.parse(JSON.stringify(saved));
        copy.id = idRemap[String(saved.id)] || saved.id;
        copy.dependencies = (saved.dependencies || []).map(function (dep) {
          var normalized = normalizeDependency(dep);
          if (!normalized) return null;
          normalized.predecessor_id = idRemap[normalized.predecessor_id] || normalized.predecessor_id;
          return normalized;
        }).filter(Boolean);
        return copy;
      });
      replaceLocalTasks(finalTasks);
      return true;
    });
  }

  function undo() {
    var s = state();
    if (!s.undo.length) { sheet().setStatus(t("project-undo-empty", "Nothing to undo."), "info"); return Promise.resolve(false); }
    var target = s.undo.pop();
    var current = snapshot();
    return restoreSnapshot(undoEntryTasks(target)).then(function (ok) {
      if (!ok) {
        s.undo.push(target);
        sheet().setStatus(t("project-undo-failed", "Could not undo the change."), "error");
        return false;
      }
      s.redo.push(current);
      refreshViews();
      sheet().setStatus(t("project-undo-done", "Undo applied as one operation."), "success");
      return true;
    }).catch(function (error) {
      s.undo.push(target);
      sheet().setStatus(t("project-error", "Error: {error}", { error: error && error.message ? error.message : String(error) }), "error");
      return false;
    });
  }

  function redo() {
    var s = state();
    if (!s.redo.length) { sheet().setStatus(t("project-redo-empty", "Nothing to redo."), "info"); return Promise.resolve(false); }
    var target = s.redo.pop();
    var current = snapshot();
    return restoreSnapshot(undoEntryTasks(target)).then(function (ok) {
      if (!ok) {
        s.redo.push(target);
        sheet().setStatus(t("project-undo-failed", "Could not undo the change."), "error");
        return false;
      }
      s.undo.push(current);
      refreshViews();
      sheet().setStatus(t("project-redo-done", "Redo applied."), "success");
      return true;
    }).catch(function (error) {
      s.redo.push(target);
      sheet().setStatus(t("project-error", "Error: {error}", { error: error && error.message ? error.message : String(error) }), "error");
      return false;
    });
  }

  function bindCommands() {
    var map = {
      "project-cmd-insert": insertTask,
      "project-cmd-indent": function () { indentTask(1); },
      "project-cmd-outdent": function () { indentTask(-1); },
      "project-cmd-link": function () { linkTasks(false); },
      "project-cmd-unlink": function () { linkTasks(true); },
      "project-cmd-undo": undo,
      "project-cmd-redo": redo
    };
    Object.keys(map).forEach(function (id) {
      var button = document.getElementById(id);
      if (!button || button.getAttribute("data-bound") === "1") return;
      button.setAttribute("data-bound", "1");
      button.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        map[id]();
      });
    });
  }

  function init() {
    if (window.ProjectTaskSheet) window.ProjectTaskSheet.bind();
    bindCommands();
  }

  window.ProjectTaskSheetEdit = {
    beginEdit: beginEdit,
    handleEditKey: handleEditKey,
    commitEdit: commitEdit,
    cancelEdit: cancelEdit,
    handlePaste: handlePaste,
    parsePredecessorExpression: parsePredecessorExpression,
    impactMessage: impactMessage,
    nudgeTask: nudgeTask,
    undo: undo,
    redo: redo,
    validateSimple: validateSimple,
    parseClipboardText: parseClipboardText,
    previewDependencies: previewDependencies
  };
  window.ProjectTaskSheetCommands = {
    insert: insertTask,
    indent: function () { indentTask(1); },
    outdent: function () { indentTask(-1); },
    link: function () { linkTasks(false); },
    unlink: function () { linkTasks(true); },
    undo: undo,
    redo: redo
  };
  document.addEventListener("DOMContentLoaded", init);
  if (document.readyState !== "loading") init();
})(window, document);
