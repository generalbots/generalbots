"use strict";

/*
 * #4281 — keyboard-editable split Task Sheet.
 * The sheet shares task order, row heights, selection and expand/collapse with
 * the Gantt timeline. Editing and command logic live in
 * project-task-sheet-edit.js so each file stays focused.
 */
(function (window, document) {
  var COLUMNS = [
    "id", "indicators", "mode", "wbs", "name", "duration",
    "start", "finish", "predecessors", "resources", "progress"
  ];
  var EDITABLE = { wbs: true, name: true, duration: true, start: true, finish: true, predecessors: true, progress: true };
  var COLUMN_KEYS = {
    id: "project-col-id",
    indicators: "project-col-indicators",
    mode: "project-col-mode",
    wbs: "project-col-wbs",
    name: "project-col-task-name",
    duration: "project-col-duration",
    start: "project-col-start",
    finish: "project-col-finish",
    predecessors: "project-col-predecessors",
    resources: "project-col-resources",
    progress: "project-col-progress"
  };
  var state = {
    tasks: [],
    summaryIds: {},
    displayIdByTaskId: {},
    selected: { row: 0, col: 4 },
    selectedTaskId: null,
    selectedIds: {},
    collapsed: {},
    editing: null,
    cellErrors: {},
    undo: [],
    redo: [],
    anchorRow: null,
    lastImpact: null,
    bound: false
  };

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
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function projectLocale() {
    if (window.gbLocale) return window.gbLocale;
    try {
      if (window.i18n && typeof window.i18n.getLocale === "function") return window.i18n.getLocale();
      if (window.localStorage) {
        var stored = window.localStorage.getItem("gb-locale");
        if (stored) return stored;
      }
      if (navigator && navigator.language) return navigator.language;
    } catch (error) { /* fall back to the document language */ }
    if (document.documentElement && document.documentElement.lang) return document.documentElement.lang;
    return "en-US";
  }

  function formatDisplayDate(value) {
    if (!value) return "";
    var text = String(value).slice(0, 10);
    if (typeof window.gbFormatDate === "function") {
      try {
        var parts = text.split("-");
        var date = parts.length === 3
          ? new Date(Date.UTC(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2])))
          : new Date(value);
        if (!isNaN(date.getTime())) {
          return window.gbFormatDate(date, {
            locale: projectLocale(),
            dateStyle: "medium",
            timeZone: "UTC"
          });
        }
      } catch (error) { /* keep the ISO value below */ }
    }
    return text;
  }

  function taskLevel(task) {
    var level = Number(task && (task.outline_level != null ? task.outline_level : task.outlineLevel));
    return isFinite(level) && level > 0 ? Math.round(level) : 1;
  }

  function isMilestone(task) {
    return !!(task && (task.is_milestone || task.isMilestone ||
      String(task.task_type || task.taskType || "").toLowerCase() === "milestone"));
  }

  function taskDate(task, key) {
    if (!task) return "";
    if (key === "start") return task.start_date || task.startDate || "";
    return task.end_date || task.endDate || "";
  }

  function durationText(task) {
    if (typeof window.projectDurationText === "function") return window.projectDurationText(task);
    var days = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
    return isFinite(days) && days >= 0 ? t("project-days-value", "{ $days }d", { days: Math.round(days) }) : "-";
  }

  function resourceNames(task) {
    if (typeof window.assigneeNames === "function") return window.assigneeNames(task);
    var ids = task && (task.assigned_to || task.assignedTo) || [];
    return ids.length ? ids.join(", ") : "-";
  }

  function computeSummaryIds(tasks) {
    var list = Array.isArray(tasks) ? tasks : state.tasks;
    var map = {};
    var known = {};
    list.forEach(function (task) {
      if (task && task.id != null) known[String(task.id)] = true;
      if (task && (task.is_summary || task.isSummary) && task.id != null) map[String(task.id)] = true;
    });
    list.forEach(function (task, index) {
      if (!task || task.id == null) return;
      var level = taskLevel(task);
      var next = list[index + 1];
      if (next && taskLevel(next) > level) map[String(task.id)] = true;
      var parent = task.parent_id != null ? task.parent_id : task.parentId;
      if (parent != null && known[String(parent)]) map[String(parent)] = true;
    });
    return map;
  }

  function isSummary(task) {
    if (!task) return false;
    if (task.is_summary || task.isSummary) return true;
    if (task.id != null && state.summaryIds[String(task.id)]) return true;
    var list = state.tasks;
    var index = list.indexOf(task);
    if (index < 0) {
      index = list.findIndex(function (item) { return String(item.id) === String(task.id); });
    }
    if (index >= 0 && index + 1 < list.length && taskLevel(list[index + 1]) > taskLevel(task)) return true;
    return !!(task.parent_id != null && task.parent_id !== "" && list.some(function (item) {
      return String(item.parent_id || item.parentId) === String(task.id);
    }));
  }

  function indexMaps(tasks) {
    var displayIdByTaskId = {};
    var taskById = {};
    (Array.isArray(tasks) ? tasks : []).forEach(function (task, index) {
      var id = String(task.id);
      displayIdByTaskId[id] = index + 1;
      taskById[id] = task;
    });
    return { displayIdByTaskId: displayIdByTaskId, taskById: taskById };
  }

  function latestBaselineTaskIds() {
    var project = window.currentProjectData || {};
    var ids = {};
    (project.baselines || []).forEach(function (slot) {
      var revisions = slot.revisions || [];
      if (!revisions.length) return;
      var latest = revisions.slice().sort(function (a, b) {
        return (b.revision || 0) - (a.revision || 0);
      })[0];
      (latest.tasks || []).forEach(function (task) { ids[String(task.task_id)] = true; });
    });
    return ids;
  }

  function linkCode(type) {
    var key = String(type || "finish_to_start").toLowerCase();
    if (key === "start_to_start") return "SS";
    if (key === "finish_to_finish") return "FF";
    if (key === "start_to_finish") return "SF";
    return "FS";
  }

  function formatLag(dep, hoursPerDay) {
    var ticks = dep && dep.lag_working_ticks != null ? Number(dep.lag_working_ticks) : null;
    var dayTicks = Math.max(1, Number(hoursPerDay || 8) * 600);
    if (ticks != null && isFinite(ticks)) {
      if (ticks === 0) return "";
      var sign = ticks > 0 ? "+" : "-";
      var abs = Math.abs(ticks);
      if (abs % dayTicks === 0) return sign + (abs / dayTicks) + "d";
      if (abs % 600 === 0) return sign + (abs / 600) + "h";
      var minutes = Math.round(abs / 10);
      return sign + minutes + "m";
    }
    var lag = Number(dep && dep.lag_days != null ? dep.lag_days : dep.lagDays) || 0;
    if (!lag) return "";
    return (lag > 0 ? "+" : "") + lag + "d";
  }

  function predecessorText(task, overrideMaps) {
    var settings = (window.currentProjectData && window.currentProjectData.settings) || {};
    var hoursPerDay = settings.hours_per_day || 8;
    var maps = overrideMaps || {
      displayIdByTaskId: state.displayIdByTaskId,
      taskById: {}
    };
    var deps = Array.isArray(task && task.dependencies) ? task.dependencies : [];
    var parts = [];
    deps.forEach(function (dep) {
      if (!dep) return;
      var predId = String(dep.predecessor_id || dep.predecessorId || dep);
      var displayId = maps.displayIdByTaskId[predId];
      if (displayId == null) {
        var index = state.tasks.findIndex(function (item) { return String(item.id) === predId; });
        if (index < 0) return;
        displayId = index + 1;
      }
      parts.push(displayId + linkCode(dep.dependency_type || dep.dependencyType) + formatLag(dep, hoursPerDay));
    });
    return parts.join(", ");
  }

  function visibleRows(tasks) {
    var list = Array.isArray(tasks) ? tasks : state.tasks;
    var summaryIds = computeSummaryIds(list);
    var out = [];
    var hiddenAbove = null;
    list.forEach(function (task, index) {
      var level = taskLevel(task);
      if (hiddenAbove != null) {
        if (level > hiddenAbove) return;
        hiddenAbove = null;
      }
      out.push({
        task: task,
        index: index,
        displayId: index + 1,
        level: level,
        isSummary: !!summaryIds[String(task.id)]
      });
      if (summaryIds[String(task.id)] && state.collapsed[String(task.id)]) hiddenAbove = level;
    });
    return out;
  }

  function visibleTasks(tasks) {
    return visibleRows(tasks).map(function (row) { return row.task; });
  }

  function selectedRow() {
    var rows = visibleRows();
    if (!rows.length) return null;
    if (state.selectedTaskId) {
      var matched = rows.findIndex(function (row) { return String(row.task.id) === String(state.selectedTaskId); });
      if (matched >= 0) state.selected.row = matched;
    }
    var row = Math.min(Math.max(0, state.selected.row), rows.length - 1);
    return rows[row] || null;
  }

  function selectedTask() {
    var row = selectedRow();
    return row ? row.task : null;
  }

  function attrSelector(value) {
    return String(value == null ? "" : value).replace(/\\/g, "\\\\").replace(/"/g, "\\\"");
  }

  function updateSelectionDom() {
    var body = document.getElementById("gantt-table-body");
    if (!body || typeof body.querySelectorAll !== "function") return false;
    var rowsData = visibleRows();
    var renderedRows = body.querySelectorAll(".project-sheet-row");
    if (!renderedRows || renderedRows.length !== rowsData.length || !renderedRows.length) return false;
    Array.prototype.forEach.call(body.querySelectorAll(".project-sheet-row.selected"), function (rowEl) {
      rowEl.classList.remove("selected");
      rowEl.setAttribute("aria-selected", "false");
    });
    Array.prototype.forEach.call(body.querySelectorAll(".project-sheet-cell.selected-cell"), function (cell) {
      cell.classList.remove("selected-cell");
      cell.setAttribute("tabindex", "-1");
    });
    Array.prototype.forEach.call(body.querySelectorAll(".project-sheet-row.multi-selected"), function (rowEl) {
      var id = rowEl.getAttribute("data-task-id");
      if (!state.selectedIds[String(id)]) rowEl.classList.remove("multi-selected");
    });
    Object.keys(state.selectedIds).forEach(function (id) {
      if (!state.selectedIds[id]) return;
      var rowEl = body.querySelector('.project-sheet-row[data-task-id="' + attrSelector(id) + '"]');
      if (rowEl) rowEl.classList.add("multi-selected");
    });
    var selectedRowEl = body.querySelector('.project-sheet-row[data-row-index="' + state.selected.row + '"]');
    if (!selectedRowEl) return false;
    selectedRowEl.classList.add("selected");
    selectedRowEl.setAttribute("aria-selected", "true");
    var cellEl = selectedRowEl.querySelector('.project-sheet-cell[data-col="' + state.selected.col + '"]');
    if (cellEl) {
      cellEl.classList.add("selected-cell");
      cellEl.setAttribute("tabindex", "0");
    }
    return true;
  }

  function syncGanttSelection() {
    var task = selectedTask();
    var taskId = task ? String(task.id) : "";
    var chart = document.getElementById("gantt-chart-body");
    if (!chart || typeof chart.querySelectorAll !== "function") return;
    var rows = chart.querySelectorAll(".gantt-row");
    Array.prototype.forEach.call(rows, function (row) {
      row.classList.toggle("selected", String(row.getAttribute("data-task-id")) === taskId);
    });
  }

  function selectionUpdated(focus, refreshDetail) {
    if (!updateSelectionDom()) render();
    syncGanttSelection();
    if (focus) focusSelected();
    if (refreshDetail !== false) {
      var task = selectedTask();
      if (task && typeof window.showTaskDetail === "function") window.showTaskDetail(task.id);
    }
  }

  function selectTask(taskId, focus) {
    var rows = visibleRows();
    var index = rows.findIndex(function (row) { return String(row.task.id) === String(taskId); });
    if (index >= 0) {
      state.selected.row = index;
      state.selectedTaskId = String(taskId);
    }
    selectionUpdated(!!focus, true);
  }

  function cellKey(taskId, field) {
    return String(taskId) + ":" + field;
  }

  function setCellError(taskId, field, message) {
    state.cellErrors[cellKey(taskId, field)] = message;
    render();
  }

  function clearCellError(taskId, field) {
    delete state.cellErrors[cellKey(taskId, field)];
  }

  function setStatus(message, tone) {
    var status = document.getElementById("project-tracking-status");
    if (!status) return;
    status.textContent = message || "";
    status.setAttribute("data-tone", tone || "info");
  }

  function indicators(task, baselineIds) {
    var badges = [];
    if (task.is_critical) badges.push('<span class="project-indicator critical" title="' + esc(t("project-critical-task", "Critical")) + '" aria-label="' + esc(t("project-critical-task", "Critical")) + '">!</span>');
    if (isMilestone(task)) badges.push('<span class="project-indicator milestone" title="' + esc(t("project-indicator-milestone", "Milestone")) + '" aria-label="' + esc(t("project-indicator-milestone", "Milestone")) + '">◆</span>');
    if (baselineIds[String(task.id)]) badges.push('<span class="project-indicator baseline" title="' + esc(t("project-indicator-baseline", "Baselined")) + '" aria-label="' + esc(t("project-indicator-baseline", "Baselined")) + '">B</span>');
    if (task.actual_start || task.actual_finish || (task.actual_work && task.actual_work.length) || (task.actual_hours || 0) > 0) {
      badges.push('<span class="project-indicator actual" title="' + esc(t("project-indicator-actual", "Actuals recorded")) + '" aria-label="' + esc(t("project-indicator-actual", "Actuals recorded")) + '">A</span>');
    }
    var errorCount = Object.keys(state.cellErrors).filter(function (key) {
      return key.indexOf(String(task.id) + ":") === 0;
    }).length;
    if (errorCount) badges.push('<span class="project-indicator error" title="' + esc(t("project-indicator-error", "Cell error")) + '" aria-label="' + esc(t("project-indicator-error", "Cell error")) + '">!</span>');
    return badges.join("");
  }

  function isManual(task) {
    if (task.is_manual != null) return !!task.is_manual;
    if (task.isManual != null) return !!task.isManual;
    var mode = String(task.task_mode || task.taskMode || "").toLowerCase().replace(/[\s-]+/g, "_");
    return mode === "manual" || mode === "manually_scheduled";
  }

  function cellContent(task, column, rowInfo, baselineIds) {
    var field = COLUMNS[column];
    if (field === "id") return String(rowInfo.displayId);
    if (field === "indicators") return indicators(task, baselineIds);
    if (field === "mode") return esc(isManual(task) ? t("project-task-mode-manual", "Manual") : t("project-task-mode-auto", "Auto scheduled"));
    if (field === "wbs") return esc(task.wbs || "");
    if (field === "name") {
      var level = rowInfo.level;
      var pad = (level - 1) * 14;
      var collapsed = !!state.collapsed[String(task.id)];
      var toggle = rowInfo.isSummary
        ? '<button type="button" class="project-sheet-toggle" data-sheet-toggle="' + esc(task.id) + '" aria-expanded="' + (collapsed ? "false" : "true") + '" aria-label="' + esc(t(collapsed ? "project-expand-summary" : "project-collapse-summary", collapsed ? "Expand summary" : "Collapse summary")) + '">' + (collapsed ? "▸" : "▾") + "</button>"
        : "";
      return '<span class="project-sheet-outline" style="padding-inline-start:' + pad + 'px">' + toggle + esc(task.name || "") + "</span>";
    }
    if (field === "duration") return esc(durationText(task));
    if (field === "start") return esc(formatDisplayDate(taskDate(task, "start")));
    if (field === "finish") return esc(formatDisplayDate(taskDate(task, "finish")));
    if (field === "predecessors") return esc(predecessorText(task));
    if (field === "resources") return esc(resourceNames(task));
    if (field === "progress") {
      var pct = Number(task.percent_complete != null ? task.percent_complete : (task.percentComplete || 0));
      var physical = task.physical_percent_complete != null ? ' · ' + t("project-physical-short", "phys") + " " + task.physical_percent_complete + "%" : "";
      return '<span class="project-sheet-progress"><span class="progress-bar"><span class="progress-fill" style="width:' + Math.max(0, Math.min(100, pct)) + '%"></span></span> ' + pct + "%" + esc(physical) + "</span>";
    }
    return "";
  }

  function render(tasks) {
    if (Array.isArray(tasks)) state.tasks = tasks;
    else state.tasks = Array.isArray(window.currentTasks) ? window.currentTasks : state.tasks;
    var body = document.getElementById("gantt-table-body");
    if (!body) return;
    var table = body.closest ? body.closest(".gantt-table") : null;
    var previousScroll = table ? table.scrollTop : 0;
    state.summaryIds = computeSummaryIds(state.tasks);
    var maps = indexMaps(state.tasks);
    state.displayIdByTaskId = maps.displayIdByTaskId;
    var rows = visibleRows();
    if (!rows.length) {
      body.innerHTML = '<div class="empty-state-inline" role="status">' + esc(t("project-empty-tasks", "No tasks in this project")) + "</div>";
      body.setAttribute("aria-rowcount", "0");
      return;
    }
    if (state.selectedTaskId) {
      var selectedIndex = rows.findIndex(function (row) {
        return String(row.task.id) === String(state.selectedTaskId);
      });
      if (selectedIndex >= 0) state.selected.row = selectedIndex;
      else state.selectedTaskId = null;
    }
    if (state.selected.row >= rows.length) state.selected.row = Math.max(0, rows.length - 1);
    var baselineIds = latestBaselineTaskIds();
    var html = "";
    rows.forEach(function (rowInfo, rowIndex) {
      var task = rowInfo.task;
      var selectedRowClass = rowIndex === state.selected.row ? " selected" : "";
      var idSelected = state.selectedIds[String(task.id)] ? " multi-selected" : "";
      html += '<div class="gantt-table-row project-sheet-row' + selectedRowClass + idSelected + '" role="row" data-task-id="' + esc(task.id) + '" data-row-index="' + rowIndex + '" data-display-id="' + rowInfo.displayId + '" aria-rowindex="' + (rowIndex + 1) + '" aria-selected="' + (rowIndex === state.selected.row ? "true" : "false") + '">';
      COLUMNS.forEach(function (field, colIndex) {
        var selectedCell = rowIndex === state.selected.row && colIndex === state.selected.col;
        var editable = EDITABLE[field] ? " editable" : "";
        var error = state.cellErrors[cellKey(task.id, field)];
        var errorClass = error ? " cell-error" : "";
        var aria = error ? ' aria-invalid="true" aria-describedby="project-sheet-cell-error"' : "";
        var label = t(COLUMN_KEYS[field], field);
        html += '<div class="col-' + field + ' project-sheet-cell' + editable + (selectedCell ? " selected-cell" : "") + errorClass + '" role="gridcell" data-col="' + colIndex + '" data-field="' + field + '" data-task-id="' + esc(task.id) + '" aria-label="' + esc(label) + '" tabindex="' + (selectedCell ? "0" : "-1") + '"' + aria + '>' +
          cellContent(task, colIndex, rowInfo, baselineIds) +
          (error ? '<span class="project-cell-error" role="alert">' + esc(error) + "</span>" : "") +
          "</div>";
      });
      html += "</div>";
    });
    body.innerHTML = html + '<div id="project-sheet-cell-error" class="sr-only" role="status" aria-live="assertive"></div>';
    body.setAttribute("aria-rowcount", String(rows.length));
    body.setAttribute("aria-colcount", String(COLUMNS.length));
    if (table && previousScroll) table.scrollTop = previousScroll;
    if (typeof window.applyGanttFilters === "function") window.applyGanttFilters();
    syncGanttSelection();
  }

  function focusSelected() {
    var body = document.getElementById("gantt-table-body");
    if (!body) return;
    var cell = body.querySelector('.project-sheet-cell.selected-cell');
    if (cell && typeof cell.focus === "function") {
      cell.focus();
      if (typeof cell.scrollIntoView === "function") {
        try { cell.scrollIntoView({ block: "nearest", inline: "nearest" }); } catch (error) { /* older engines */ }
      }
    }
  }

  function moveSelection(dRow, dCol) {
    var rows = visibleRows();
    if (!rows.length) return;
    state.selected.row = Math.min(rows.length - 1, Math.max(0, state.selected.row + dRow));
    state.selected.col = Math.min(COLUMNS.length - 1, Math.max(0, state.selected.col + dCol));
    var row = rows[state.selected.row];
    state.selectedTaskId = row ? String(row.task.id) : null;
    selectionUpdated(true, true);
  }

  function toggleCollapse(taskId) {
    var key = String(taskId);
    if (state.collapsed[key]) delete state.collapsed[key];
    else state.collapsed[key] = true;
    var table = document.querySelector(".gantt-table");
    var chart = document.getElementById("gantt-chart-body");
    var tableScroll = table ? table.scrollTop : 0;
    var chartScroll = chart && chart.parentElement ? chart.parentElement.scrollTop : 0;
    render();
    if (typeof window.renderGantt === "function") window.renderGantt(state.tasks, window.currentZoom || "week");
    if (table) table.scrollTop = tableScroll;
    if (chart && chart.parentElement) chart.parentElement.scrollTop = chartScroll;
  }

  function bind() {
    if (state.bound) return;
    var body = document.getElementById("gantt-table-body");
    if (!body) return;
    state.bound = true;
    body.addEventListener("click", function (event) {
      var toggle = event.target && event.target.closest ? event.target.closest("[data-sheet-toggle]") : null;
      if (toggle) {
        event.stopPropagation();
        toggleCollapse(toggle.getAttribute("data-sheet-toggle"));
        return;
      }
      var cell = event.target && event.target.closest ? event.target.closest(".project-sheet-cell") : null;
      if (!cell) return;
      var rowEl = cell.closest(".project-sheet-row");
      var rowIndex = rowEl ? Number(rowEl.getAttribute("data-row-index")) : 0;
      var colIndex = Number(cell.getAttribute("data-col"));
      var taskId = cell.getAttribute("data-task-id");
      if (event.shiftKey) {
        state.selectedIds[String(taskId)] = !state.selectedIds[String(taskId)];
      } else {
        state.selectedIds = {};
      }
      state.selected = { row: rowIndex, col: colIndex };
      state.selectedTaskId = taskId;
      selectionUpdated(true, true);
    });
    body.addEventListener("dblclick", function (event) {
      var cell = event.target && event.target.closest ? event.target.closest(".project-sheet-cell.editable") : null;
      if (!cell) return;
      if (window.ProjectTaskSheetEdit) window.ProjectTaskSheetEdit.beginEdit(cell);
    });
    body.addEventListener("keydown", function (event) {
      if (state.editing) {
        if (window.ProjectTaskSheetEdit) window.ProjectTaskSheetEdit.handleEditKey(event);
        return;
      }
      var key = event.key;
      var target = event.target;
      var toggle = target && target.closest ? target.closest("[data-sheet-toggle]") : null;
      if (toggle && (key === "Enter" || key === " ")) return;
      var editableTarget = target && target.closest ? target.closest(".project-sheet-cell.editable") : null;
      if (key === "ArrowRight" && event.altKey && event.shiftKey) {
        event.preventDefault();
        if (window.ProjectTaskSheetCommands) window.ProjectTaskSheetCommands.indent();
        return;
      }
      if (key === "ArrowLeft" && event.altKey && event.shiftKey) {
        event.preventDefault();
        if (window.ProjectTaskSheetCommands) window.ProjectTaskSheetCommands.outdent();
        return;
      }
      if (key === "ArrowUp") { event.preventDefault(); moveSelection(-1, 0); return; }
      if (key === "ArrowDown") { event.preventDefault(); moveSelection(1, 0); return; }
      if (key === "ArrowLeft") { event.preventDefault(); moveSelection(0, -1); return; }
      if (key === "ArrowRight") { event.preventDefault(); moveSelection(0, 1); return; }
      if (key === "Tab") { event.preventDefault(); moveSelection(0, event.shiftKey ? -1 : 1); return; }
      if (key === "Home") { event.preventDefault(); moveSelection(0, -state.selected.col); return; }
      if (key === "End") { event.preventDefault(); moveSelection(0, COLUMNS.length - 1 - state.selected.col); return; }
      if (key === " ") {
        var current = selectedRow();
        if (current) {
          event.preventDefault();
          var id = String(current.task.id);
          state.selectedIds[id] = !state.selectedIds[id];
          selectionUpdated(false, false);
        }
        return;
      }
      if (key === "Escape") {
        state.selectedIds = {};
        selectionUpdated(true, false);
        return;
      }
      if (key === "F2" || key === "Enter") {
        event.preventDefault();
        if (editableTarget && window.ProjectTaskSheetEdit) window.ProjectTaskSheetEdit.beginEdit(editableTarget);
        else {
          var row = selectedRow();
          if (row && typeof window.showTaskDetail === "function") window.showTaskDetail(row.task.id);
        }
        return;
      }
      if (key === "Insert") {
        event.preventDefault();
        if (window.ProjectTaskSheetCommands) window.ProjectTaskSheetCommands.insert();
        return;
      }
      var mod = event.ctrlKey || event.metaKey;
      if (mod && key.toLowerCase() === "l" && !event.shiftKey) {
        event.preventDefault();
        if (window.ProjectTaskSheetCommands) window.ProjectTaskSheetCommands.link();
        return;
      }
      if (mod && key.toLowerCase() === "l" && event.shiftKey) {
        event.preventDefault();
        if (window.ProjectTaskSheetCommands) window.ProjectTaskSheetCommands.unlink();
        return;
      }
      if (mod && key.toLowerCase() === "z" && !event.shiftKey) {
        event.preventDefault();
        if (window.ProjectTaskSheetCommands) window.ProjectTaskSheetCommands.undo();
        return;
      }
      if (mod && (key.toLowerCase() === "y" || (key.toLowerCase() === "z" && event.shiftKey))) {
        event.preventDefault();
        if (window.ProjectTaskSheetCommands) window.ProjectTaskSheetCommands.redo();
      }
    });
    body.addEventListener("paste", function (event) {
      if (state.editing) return;
      if (window.ProjectTaskSheetEdit) window.ProjectTaskSheetEdit.handlePaste(event);
    });

    // Clicking a timeline bar selects the matching task-sheet row (and task details).
    document.addEventListener("click", function (event) {
      var bar = event.target && event.target.closest ? event.target.closest(".gantt-bar, .gantt-milestone") : null;
      if (!bar) return;
      var row = bar.closest(".gantt-row");
      var taskId = bar.getAttribute("data-task-id") || (row && row.getAttribute("data-task-id"));
      if (taskId) selectTask(taskId, false);
    });

    // Keyboard-accessible alternative to dragging Gantt bars: Alt+Arrow
    // moves the focused bar one working day earlier or later.
    document.addEventListener("keydown", function (event) {
      var bar = event.target && event.target.closest ? event.target.closest(".gantt-bar, .gantt-milestone") : null;
      if (!bar) return;
      var row = bar.closest(".gantt-row");
      var taskId = bar.getAttribute("data-task-id") || (row && row.getAttribute("data-task-id"));
      if (!taskId) return;
      if (event.altKey && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
        if (!window.ProjectTaskSheetEdit) return;
        event.preventDefault();
        window.ProjectTaskSheetEdit.nudgeTask(taskId, event.key === "ArrowLeft" ? -1 : 1);
        return;
      }
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        selectTask(taskId, false);
      }
    });
  }

  function init() {
    bind();
    if (!document.getElementById("gantt-table-body")) return;
    if (Array.isArray(window.currentTasks) && window.currentTasks.length) render(window.currentTasks);
  }

  window.ProjectTaskSheet = {
    COLUMNS: COLUMNS,
    EDITABLE: EDITABLE,
    state: state,
    render: render,
    init: init,
    bind: bind,
    visibleRows: visibleRows,
    visibleTasks: visibleTasks,
    selectedRow: selectedRow,
    selectedTask: selectedTask,
    selectTask: selectTask,
    moveSelection: moveSelection,
    focusSelected: focusSelected,
    toggleCollapse: toggleCollapse,
    setCellError: setCellError,
    clearCellError: clearCellError,
    setStatus: setStatus,
    cellKey: cellKey,
    isSummary: isSummary,
    isMilestone: isMilestone,
    computeSummaryIds: computeSummaryIds,
    indexMaps: indexMaps,
    predecessorText: predecessorText,
    formatDisplayDate: formatDisplayDate,
    projectLocale: projectLocale,
    updateSelectionDom: updateSelectionDom,
    syncGanttSelection: syncGanttSelection
  };
  document.addEventListener("DOMContentLoaded", init);
  if (document.readyState !== "loading") init();
})(window, document);
