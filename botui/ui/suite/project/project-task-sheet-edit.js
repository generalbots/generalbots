"use strict";

/*
 * #4281 — task-sheet editing, predecessor expressions, rectangular paste,
 * keyboard commands and undo/redo. All dependencies resolve displayed row IDs
 * to stable task UIDs before committing.
 */
(function (window, document) {
  "use strict";

  function sheet() { return window.ProjectTaskSheet; }
  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function state() { return sheet().state; }
  function tasks() { return Array.isArray(window.currentTasks) ? window.currentTasks : []; }
  function settings() { return (window.currentProjectData && window.currentProjectData.settings) || {}; }

  function refreshViews() {
    var api = sheet();
    if (!api) return;
    api.render(tasks());
    if (typeof window.renderGantt === "function") window.renderGantt(api.visibleTasks(tasks()), window.currentZoom || "week");
    if (typeof window.renderListView === "function") window.renderListView(tasks());
    if (typeof window.renderTimelineView === "function") window.renderTimelineView(tasks());
    if (window.ProjectTrackingUI && typeof window.ProjectTrackingUI.refresh === "function") {
      window.ProjectTrackingUI.refresh();
    }
  }

  function snapshot() {
    return JSON.parse(JSON.stringify(tasks()));
  }

  function pushUndo(before) {
    var s = state();
    s.undo.push(before);
    if (s.undo.length > 80) s.undo.shift();
    s.redo = [];
  }

  function findTask(taskId) {
    return tasks().find(function (task) { return String(task.id) === String(taskId); });
  }

  function displayIdMap() {
    var tasksById = {};
    var list = tasks();
    list.forEach(function (task, index) {
      tasksById[String(task.id)] = { displayId: index + 1, task: task };
    });
    return tasksById;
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
      if (!match) {
        result.errors.push({ field: "predecessors", message: t("project-predecessor-parse-error", "Use expressions like 7FS+2d or 12SS-4h.") + " (" + part + ")" });
        return;
      }
      var displayId = Number(match[1]);
      var target = source[displayId - 1];
      if (!target) {
        result.errors.push({ field: "predecessors", message: t("project-predecessor-row-missing", "Predecessor row {id} does not exist.", { id: displayId }) });
        return;
      }
      if (seen[String(target.id)]) {
        result.errors.push({ field: "predecessors", message: t("project-predecessor-duplicate", "Predecessor {id} is listed more than once.", { id: displayId }) });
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
        lag_days: Math.round(ticks / dayTicks),
        lag_working_ticks: ticks,
        display: part
      });
      result.tokens.push(part);
    });
    return result;
  }

  function scheduleFor(list) {
    if (!window.GBProjectSchedule || typeof window.GBProjectSchedule.schedule !== "function") return null;
    try {
      return window.GBProjectSchedule.schedule(list, {
        working_days: settings().working_days || settings().workingDays,
        holidays: settings().holidays,
        project_start: settings().project_start || (window.currentProjectData && (window.currentProjectData.start_date || window.currentProjectData.startDate))
      });
    } catch (error) {
      return null;
    }
  }

  function criticalMilestones(schedule) {
    if (!schedule || !schedule.tasks) return [];
    return Object.keys(schedule.tasks).map(function (id) {
      var entry = schedule.tasks[id];
      return { id: id, date: entry.earlyFinishDate || entry.earlyStartDate, critical: !!entry.isCritical };
    }).filter(function (entry) { return entry.critical; });
  }

  function impactMessage(before, after, previewError) {
    if (previewError) return t("project-predecessor-cycle", "That dependency creates a cycle.");
    if (!before || !after) return "";
    var beforeFinish = before.projectEnd;
    var afterFinish = after.projectEnd;
    var finishText = typeof window.gbFormatDate === "function" && beforeFinish != null
      ? window.gbFormatDate(new Date(beforeFinish * 86400000), { locale: window.gbLocale || "en-US", dateStyle: "medium", timeZone: "UTC" })
      : String(beforeFinish);
    var afterText = typeof window.gbFormatDate === "function" && afterFinish != null
      ? window.gbFormatDate(new Date(afterFinish * 86400000), { locale: window.gbLocale || "en-US", dateStyle: "medium", timeZone: "UTC" })
      : String(afterFinish);
    var beforeCritical = criticalMilestones(before);
    var afterCritical = criticalMilestones(after);
    var changed = afterCritical.filter(function (entry) {
      return !beforeCritical.some(function (old) { return old.id === entry.id && old.critical === true && old.date === entry.date; });
    }).length;
    var message = t("project-impact-preview", "Preview: finish {before} → {after}; {changed} critical milestone(s) changed.", {
      before: finishText, after: afterText, changed: changed
    });
    if (before.spanDays !== after.spanDays) {
      message += " " + t("project-impact-span", "Span {before}d → {after}d.", { before: before.spanDays, after: after.spanDays });
    }
    return message;
  }

  function apiJson(url, method, body) {
    return fetch(url, {
      method: method,
      headers: { "Content-Type": "application/json" },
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

  function updateTaskBody(task) {
    return {
      name: task.name,
      start_date: task.start_date || task.startDate,
      end_date: task.end_date || task.endDate,
      duration_days: Number(task.duration_days != null ? task.duration_days : task.durationDays),
      wbs: task.wbs,
      outline_level: task.outline_level,
      parent_id: task.parent_id || null,
      is_summary: !!task.is_summary,
      is_milestone: !!task.is_milestone,
      percent_complete: Number(task.percent_complete || 0)
    };
  }

  function putTask(task) {
    if (!window.currentProjectId || !task) return Promise.resolve({ ok: false, status: 0 });
    return apiJson("/api/projects/" + encodeURIComponent(window.currentProjectId) + "/tasks/" + encodeURIComponent(task.id), "PUT", updateTaskBody(task));
  }

  function applyUpdatedTask(updated) {
    if (!updated || !updated.id) return;
    var list = tasks();
    var index = list.findIndex(function (task) { return String(task.id) === String(updated.id); });
    if (index >= 0) list[index] = updated;
    if (window.taskNameCache) window.taskNameCache[String(updated.id)] = updated.name || updated.id;
  }

  function showCellError(cell, message) {
    if (!cell) return;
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
    sheet().setStatus(message, "error");
  }

  function editingValue(task, field) {
    if (field === "name") return task.name || "";
    if (field === "wbs") return task.wbs || "";
    if (field === "duration") return String(task.duration_days != null ? task.duration_days : 1);
    if (field === "start") return task.start_date || task.startDate || "";
    if (field === "finish") return task.end_date || task.endDate || "";
    if (field === "progress") return String(task.percent_complete != null ? task.percent_complete : 0);
    if (field === "predecessors") {
      var item = sheet().visibleRows().find(function (row) { return String(row.task.id) === String(task.id); });
      if (item) {
        var cell = document.querySelector('.project-sheet-cell[data-task-id="' + task.id + '"][data-field="predecessors"]');
        return cell ? cell.textContent.trim() : "";
      }
    }
    return "";
  }

  function beginEdit(cell) {
    var s = state();
    if (s.editing || !cell) return;
    var taskId = cell.getAttribute("data-task-id");
    var field = cell.getAttribute("data-field");
    var task = findTask(taskId);
    if (!task) return;
    var input = document.createElement("input");
    input.className = "project-sheet-input";
    input.type = (field === "start" || field === "finish") ? "date" : (field === "duration" || field === "progress") ? "number" : "text";
    if (input.type === "number") { input.min = field === "progress" ? "0" : "1"; input.max = field === "progress" ? "100" : "1000"; }
    input.value = editingValue(task, field);
    input.setAttribute("aria-label", field);
    s.editing = { cell: cell, taskId: taskId, field: field, input: input, original: cell.innerHTML };
    cell.innerHTML = "";
    cell.appendChild(input);
    input.focus();
    if (typeof input.select === "function") input.select();
  }

  function cancelEdit() {
    var s = state();
    if (!s.editing) return;
    s.editing.cell.innerHTML = s.editing.original;
    s.editing = null;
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
        if (ok) { sheet().moveSelection(0, direction); }
      });
    }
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
      if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return { error: t("project-date-invalid", "Enter a date as YYYY-MM-DD.") };
      var start = field === "start" ? value : (task.start_date || task.startDate);
      var finish = field === "finish" ? value : (task.end_date || task.endDate);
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

  function previewDependencies(task, parsed) {
    var beforeList = tasks();
    var before = scheduleFor(beforeList);
    var previewList = beforeList.map(function (item) { return Object.assign({}, item); });
    var target = previewList.find(function (item) { return String(item.id) === String(task.id); });
    if (!target) return { error: "", before: before, after: before };
    target.dependencies = parsed.dependencies.map(function (dep) {
      return { predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type, lag_days: dep.lag_days, lag_working_ticks: dep.lag_working_ticks };
    });
    var after = scheduleFor(previewList);
    if (after && after.hasCycle) return { error: t("project-predecessor-cycle", "That dependency creates a cycle."), before: before, after: null };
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
    var desired = parsed.dependencies;
    var removals = existing.filter(function (dep) {
      return !desired.some(function (next) { return String(next.predecessor_id) === String(dep.predecessor_id); });
    });
    var additions = desired.filter(function (next) {
      return !existing.some(function (dep) {
        return String(dep.predecessor_id) === String(next.predecessor_id) &&
          (dep.dependency_type || "finish_to_start") === next.dependency_type &&
          Number(dep.lag_working_ticks != null ? dep.lag_working_ticks : (Number(dep.lag_days || 0) * 4800)) === Number(next.lag_working_ticks);
      });
    });
    var chain = Promise.resolve(true);
    removals.forEach(function (dep) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        return apiJson("/api/tasks/" + encodeURIComponent(taskId) + "/dependencies/remove", "POST", { predecessor_id: dep.predecessor_id })
          .then(function (result) {
            if (!result.ok) { showCellError(cell, issueText(result.data, t("project-dependency-remove-failed", "Failed to remove dependency"))); return false; }
            if (result.data) applyUpdatedTask(result.data);
            return true;
          });
      });
    });
    additions.forEach(function (dep) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        return apiJson("/api/tasks/" + encodeURIComponent(taskId) + "/dependencies", "POST", {
          predecessor_id: dep.predecessor_id,
          dependency_type: dep.dependency_type,
          lag_days: dep.lag_days,
          lag_working_ticks: dep.lag_working_ticks
        }).then(function (result) {
          if (!result.ok) { showCellError(cell, issueText(result.data, t("project-dependency-add-failed", "Failed to add dependency"))); return false; }
          if (result.data) applyUpdatedTask(result.data);
          return true;
        });
      });
    });
    return chain.then(function (ok) {
      if (!ok) return false;
      task.dependencies = desired.map(function (dep) {
        return { predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type, lag_days: dep.lag_days, lag_working_ticks: dep.lag_working_ticks };
      });
      pushUndo(before);
      state().editing = null;
      sheet().setStatus(impactMessage(preview.before, preview.after, ""), "info");
      refreshViews();
      return true;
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
    var validation = validateSimple(edit.field, raw, task);
    if (validation.error) { showCellError(edit.cell, validation.error); return Promise.resolve(false); }
    var before = snapshot();
    var original = findTask(edit.taskId);
    Object.keys(validation.patch).forEach(function (key) { original[key] = validation.patch[key]; });
    if (validation.patch.duration_days != null && window.GBProjectSchedule && typeof window.GBProjectSchedule.dayNumber === "function") {
      var startDay = window.GBProjectSchedule.dayNumber(original.start_date || original.startDate);
      if (isFinite(startDay)) original.end_date = window.GBProjectSchedule.dateFromDay(startDay + Math.max(0, validation.patch.duration_days - 1));
    }
    return putTask(original).then(function (result) {
      if (!result.ok) {
        original[Object.keys(validation.patch)[0]] = task[Object.keys(validation.patch)[0]];
        showCellError(edit.cell, issueText(result.data, t("project-task-update-failed", "Could not save the task change.")));
        return false;
      }
      applyUpdatedTask(result.data || original);
      pushUndo(before);
      state().editing = null;
      var preview = scheduleFor(tasks());
      sheet().setStatus(preview ? t("project-impact-saved", "Saved — finish {finish}.", { finish: preview.tasks ? Object.keys(preview.tasks).length + " " + t("project-tasks-label", "tasks") : "" }) : "", "success");
      refreshViews();
      return true;
    }).catch(function (error) {
      showCellError(edit.cell, t("project-error", "Error: {error}", { error: error.message || String(error) }));
      return false;
    });
  }

  function nudgeTask(taskId, days) {
    var task = findTask(taskId);
    if (!task) return;
    var schedule = scheduleFor(tasks());
    var calendar = schedule && schedule.calendar;
    var startValue = task.start_date || task.startDate;
    var endValue = task.end_date || task.endDate;
    if (!calendar || typeof window.GBProjectSchedule.dayNumber !== "function") return;
    var startDay = window.GBProjectSchedule.dayNumber(startValue);
    var endDay = window.GBProjectSchedule.dayNumber(endValue);
    if (!isFinite(startDay) || !isFinite(endDay)) return;
    var duration = Math.max(1, endDay - startDay + 1);
    var newStart = calendar.shift(startDay, days);
    var newEnd = calendar.shift(newStart, duration - 1);
    var before = snapshot();
    task.start_date = window.GBProjectSchedule.dateFromDay(newStart);
    task.end_date = window.GBProjectSchedule.dateFromDay(newEnd);
    putTask(task).then(function (result) {
      if (!result.ok) { sheet().setStatus(issueText(result.data, t("project-task-update-failed", "Could not save the task change.")), "error"); refreshViews(); return; }
      applyUpdatedTask(result.data || task);
      pushUndo(before);
      var after = scheduleFor(tasks());
      sheet().setStatus(impactMessage(schedule, after, ""), "info");
      refreshViews();
    });
  }

  function insertTask() {
    var s = state();
    var projectId = window.currentProjectId;
    if (!projectId) return;
    var selected = sheet().selectedTask();
    var start = selected ? (selected.start_date || selected.startDate) : (window.projectToday ? window.projectToday() : new Date().toISOString().slice(0, 10));
    var before = snapshot();
    apiJson("/api/projects/" + encodeURIComponent(projectId) + "/tasks", "POST", {
      name: t("project-new-task-name", "New task"),
      start_date: start,
      duration_days: 1
    }).then(function (result) {
      if (!result.ok || !result.data) { sheet().setStatus(issueText(result.data, t("project-create-task-failed", "Failed to create task")), "error"); return; }
      var created = result.data;
      var index = selected ? tasks().findIndex(function (task) { return String(task.id) === String(selected.id); }) : tasks().length - 1;
      tasks().splice(index + 1, 0, created);
      pushUndo(before);
      if (!created.wbs) created.wbs = String(tasks().length);
      sheet().selectTask(created.id, true);
      refreshViews();
      sheet().setStatus(t("project-task-inserted", "Task inserted."), "success");
    });
  }

  function indentTask(direction) {
    var selected = sheet().selectedTask();
    if (!selected) return;
    var before = snapshot();
    var list = tasks();
    var index = list.findIndex(function (task) { return String(task.id) === String(selected.id); });
    if (index < 0) return;
    var level = Math.max(1, Number(selected.outline_level || 1));
    var target = Math.max(1, direction > 0 ? level + 1 : level - 1);
    if (target === level) return;
    var previous = list[index - 1];
    if (direction > 0 && !previous) {
      sheet().setStatus(t("project-indent-first", "The first row cannot be indented."), "error");
      return;
    }
    selected.outline_level = target;
    selected.parent_id = direction > 0 ? previous.id : null;
    if (!before.length) before = [];
    putTask(selected).then(function (result) {
      if (!result.ok) { sheet().setStatus(issueText(result.data, t("project-task-update-failed", "Could not save the task change.")), "error"); refreshViews(); return; }
      applyUpdatedTask(result.data || selected);
      pushUndo(before);
      refreshViews();
      sheet().setStatus(t(direction > 0 ? "project-indent-done" : "project-outdent-done", direction > 0 ? "Task indented." : "Task outdented."), "success");
    });
  }

  function linkTasks(unlink) {
    var selectedRows = sheet().visibleRows().filter(function (row) { return state().selectedIds[String(row.task.id)]; });
    if (!selectedRows.length) {
      var current = sheet().selectedRow();
      if (current) selectedRows = [current];
    }
    if (!selectedRows.length) return;
    var before = snapshot();
    var jobs = [];
    if (unlink) {
      selectedRows.forEach(function (row) {
        var deps = Array.isArray(row.task.dependencies) ? row.task.dependencies : [];
        deps.forEach(function (dep) {
          jobs.push({ url: "/api/tasks/" + encodeURIComponent(row.task.id) + "/dependencies/remove", body: { predecessor_id: dep.predecessor_id } });
        });
        row.task.dependencies = [];
      });
    } else {
      if (selectedRows.length < 2) {
        var current = selectedRows[0];
        var rows = sheet().visibleRows();
        var index = rows.indexOf(current);
        if (index <= 0) { sheet().setStatus(t("project-link-needs-predecessor", "Select a task with a previous row to link."), "error"); return; }
        var pred = rows[index - 1];
        jobs.push(linkJob(current.task, pred.task));
      } else {
        selectedRows.sort(function (a, b) { return a.index - b.index; });
        for (var i = 1; i < selectedRows.length; i += 1) jobs.push(linkJob(selectedRows[i].task, selectedRows[i - 1].task));
      }
    }
    if (!jobs.length) return;
    var previewList = tasks().map(function (item) { return Object.assign({}, item); });
    var beforeSchedule = scheduleFor(tasks());
    for (var j = 0; j < jobs.length; j += 1) {
      if (jobs[j].kind === "add") {
        var task = previewList.find(function (item) { return String(item.id) === String(jobs[j].taskId); });
        if (task) {
          task.dependencies = (task.dependencies || []).filter(function (dep) { return String(dep.predecessor_id) !== String(jobs[j].body.predecessor_id); });
          task.dependencies.push({ predecessor_id: jobs[j].body.predecessor_id, dependency_type: "finish_to_start", lag_days: 0 });
        }
      } else if (jobs[j].kind === "remove") {
        var task2 = previewList.find(function (item) { return String(item.id) === String(jobs[j].taskId); });
        if (task2) task2.dependencies = (task2.dependencies || []).filter(function (dep) { return String(dep.predecessor_id) !== String(jobs[j].body.predecessor_id); });
      }
    }
    var afterSchedule = scheduleFor(previewList);
    if (afterSchedule && afterSchedule.hasCycle) {
      sheet().setStatus(t("project-predecessor-cycle", "That dependency creates a cycle."), "error");
      return;
    }
    var chain = Promise.resolve(true);
    jobs.forEach(function (job) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var url = job.kind === "add" ? "/api/tasks/" + encodeURIComponent(job.taskId) + "/dependencies" : "/api/tasks/" + encodeURIComponent(job.taskId) + "/dependencies/remove";
        return apiJson(url, "POST", job.body).then(function (result) {
          if (!result.ok) { sheet().setStatus(issueText(result.data, t("project-dependency-add-failed", "Failed to add dependency")), "error"); return false; }
          if (result.data) applyUpdatedTask(result.data);
          return true;
        });
      });
    });
    chain.then(function (ok) {
      if (!ok) { refreshViews(); return; }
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

  function handlePaste(event) {
    var clipboard = event.clipboardData || window.clipboardData;
    if (!clipboard) return;
    var text = clipboard.getData("text/plain") || clipboard.getData("Text") || "";
    if (!text) return;
    event.preventDefault();
    var rows = text.replace(/\r\n/g, "\n").replace(/\r/g, "\n").split("\n").filter(function (line, index, all) {
      return line.length > 0 || index < all.length - 1;
    });
    if (rows.length && rows[rows.length - 1] === "") rows.pop();
    var matrix = rows.map(function (line) {
      return line.indexOf("\t") >= 0 ? line.split("\t") : line.split(",");
    });
    var visible = sheet().visibleRows();
    var columns = sheet().COLUMNS.filter(function (field) {
      return ["wbs", "name", "duration", "start", "finish", "predecessors", "progress"].indexOf(field) >= 0;
    });
    var startRowIndex = state().selected.row;
    var startFieldIndex = columns.indexOf(sheet().COLUMNS[state().selected.col]);
    if (startFieldIndex < 0) startFieldIndex = 0;
    var errors = [];
    var updates = [];
    var previewList = tasks().map(function (item) { return JSON.parse(JSON.stringify(item)); });
    matrix.forEach(function (cells, r) {
      var targetRow = visible[startRowIndex + r];
      if (!targetRow) return;
      var target = previewList.find(function (item) { return String(item.id) === String(targetRow.task.id); });
      if (!target) return;
      cells.slice(0, 6).forEach(function (raw, c) {
        var field = columns[startFieldIndex + c];
        if (!field) return;
        var value = String(raw).trim();
        if (field === "predecessors") {
          var parsed = parsePredecessorExpression(value, previewList, settings().hours_per_day || 8);
          var fail = firstDependencyError(target.id, parsed);
          if (fail) { errors.push({ taskId: target.id, field: field, message: fail }); return; }
          target.dependencies = parsed.dependencies.map(function (dep) {
            return { predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type, lag_days: dep.lag_days, lag_working_ticks: dep.lag_working_ticks };
          });
          updates.push({ taskId: target.id, field: field, raw: value });
          return;
        }
        var validation = validateSimple(field, value, target);
        if (validation.error) { errors.push({ taskId: target.id, field: field, message: validation.error }); return; }
        Object.keys(validation.patch).forEach(function (key) { target[key] = validation.patch[key]; });
        if (field === "duration" && window.GBProjectSchedule && typeof window.GBProjectSchedule.dayNumber === "function") {
          var startDay = window.GBProjectSchedule.dayNumber(target.start_date || target.startDate);
          if (isFinite(startDay)) target.end_date = window.GBProjectSchedule.dateFromDay(startDay + Math.max(0, validation.patch.duration_days - 1));
        }
        updates.push({ taskId: target.id, field: field, raw: value });
      });
    });
    if (errors.length) {
      errors.forEach(function (error) { state().cellErrors[sheet().cellKey(error.taskId, error.field)] = error.message; });
      refreshViews();
      sheet().setStatus(errors[0].message + " (" + errorRowLabel(errors[0]) + ")", "error");
      return;
    }
    var preview = scheduleFor(previewList);
    if (preview && preview.hasCycle) {
      sheet().setStatus(t("project-predecessor-cycle", "That dependency creates a cycle."), "error");
      return;
    }
    var before = snapshot();
    var beforeSchedule = scheduleFor(tasks());
    var chain = Promise.resolve(true);
    var updatesById = {};
    updates.forEach(function (update) {
      (updatesById[update.taskId] = updatesById[update.taskId] || []).push(update);
    });
    Object.keys(updatesById).forEach(function (taskId) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var target = previewList.find(function (item) { return String(item.id) === String(taskId); });
        if (!target) return true;
        var jobs = Promise.resolve(true);
        var predUpdate = updatesById[taskId].find(function (item) { return item.field === "predecessors"; });
        if (predUpdate) {
          var parsed = parsePredecessorExpression(predUpdate.raw, tasks(), settings().hours_per_day || 8);
          var existing = findTask(taskId).dependencies || [];
          (existing || []).filter(function (dep) {
            return !parsed.dependencies.some(function (next) { return String(next.predecessor_id) === String(dep.predecessor_id); });
          }).forEach(function (dep) {
            jobs = jobs.then(function (good) {
              if (!good) return false;
              return apiJson("/api/tasks/" + encodeURIComponent(taskId) + "/dependencies/remove", "POST", { predecessor_id: dep.predecessor_id }).then(function (r) { return r.ok; });
            });
          });
          parsed.dependencies.forEach(function (dep) {
            jobs = jobs.then(function (good) {
              if (!good) return false;
              return apiJson("/api/tasks/" + encodeURIComponent(taskId) + "/dependencies", "POST", {
                predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type,
                lag_days: dep.lag_days, lag_working_ticks: dep.lag_working_ticks
              }).then(function (r) { return r.ok; });
            });
          });
        }
        return jobs.then(function (good) {
          if (!good) return false;
          return putTask(target).then(function (result) {
            if (!result.ok) { sheet().setStatus(issueText(result.data, t("project-task-update-failed", "Could not save the task change.")), "error"); return false; }
            applyUpdatedTask(result.data || target);
            return true;
          });
        });
      });
    });
    chain.then(function (ok) {
      if (!ok) { refreshViews(); return; }
      var list = tasks();
      previewList.forEach(function (updated, index) {
        var existingIndex = list.findIndex(function (task) { return String(task.id) === String(updated.id); });
        if (existingIndex >= 0) list[existingIndex] = Object.assign(list[existingIndex], updated);
      });
      pushUndo(before);
      sheet().setStatus(impactMessage(beforeSchedule, preview, ""), "info");
      refreshViews();
    });
  }

  function errorRowLabel(error) {
    var index = tasks().findIndex(function (task) { return String(task.id) === String(error.taskId); });
    return index >= 0 ? "row " + (index + 1) : "";
  }

  function restoreSnapshot(snapshotTasks) {
    var before = snapshot();
    var chain = Promise.resolve(true);
    snapshotTasks.forEach(function (saved) {
      chain = chain.then(function (ok) {
        if (!ok) return false;
        var current = findTask(saved.id);
        if (!current) return true;
        var merged = Object.assign({}, current, saved);
        var depsChanged = JSON.stringify(current.dependencies || []) !== JSON.stringify(merged.dependencies || []);
        return putTask(merged).then(function (result) {
          if (!result.ok) return false;
          applyUpdatedTask(result.data || merged);
          if (!depsChanged) return true;
          var desired = Array.isArray(merged.dependencies) ? merged.dependencies : [];
          var existing = current.dependencies || [];
          var jobs = Promise.resolve(true);
          existing.filter(function (dep) {
            return !desired.some(function (next) { return String(next.predecessor_id) === String(dep.predecessor_id); });
          }).forEach(function (dep) {
            jobs = jobs.then(function (good) {
              return good ? apiJson("/api/tasks/" + encodeURIComponent(saved.id) + "/dependencies/remove", "POST", { predecessor_id: dep.predecessor_id }).then(function (r) { return r.ok; }) : false;
            });
          });
          desired.forEach(function (dep) {
            jobs = jobs.then(function (good) {
              return good ? apiJson("/api/tasks/" + encodeURIComponent(saved.id) + "/dependencies", "POST", {
                predecessor_id: dep.predecessor_id, dependency_type: dep.dependency_type || "finish_to_start",
                lag_days: dep.lag_days || 0, lag_working_ticks: dep.lag_working_ticks
              }).then(function (r) { return r.ok; }) : false;
            });
          });
          return jobs;
        });
      });
    });
    chain.then(function (ok) {
      if (!ok) { sheet().setStatus(t("project-undo-failed", "Could not undo the change."), "error"); return; }
      var current = tasks();
      current.splice.apply(current, [0, current.length].concat(snapshotTasks));
      state().redo.push(before);
      refreshViews();
      sheet().setStatus(t("project-undo-done", "Undo applied as one operation."), "success");
    });
  }

  function undo() {
    var s = state();
    if (!s.undo.length) { sheet().setStatus(t("project-undo-empty", "Nothing to undo."), "info"); return; }
    var target = s.undo.pop();
    restoreSnapshot(JSON.parse(JSON.stringify(target)));
  }

  function redo() {
    var s = state();
    if (!s.redo.length) { sheet().setStatus(t("project-redo-empty", "Nothing to redo."), "info"); return; }
    var target = s.redo.pop();
    restoreSnapshot(JSON.parse(JSON.stringify(target)));
    state().undo.push(snapshot());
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
    redo: redo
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
