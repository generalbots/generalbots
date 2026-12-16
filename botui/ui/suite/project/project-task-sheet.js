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
  var state = {
    tasks: [],
    selected: { row: 0, col: 4 },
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
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function isSummary(task) {
    return !!(task && (task.is_summary || task.isSummary));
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
    return (task && task.duration_days != null ? task.duration_days : 1) + "d";
  }

  function resourceNames(task) {
    if (typeof window.assigneeNames === "function") return window.assigneeNames(task);
    var ids = task && (task.assigned_to || task.assignedTo) || [];
    return ids.length ? ids.join(", ") : "-";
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
      return sign + (abs / dayTicks).toFixed(2) + "d";
    }
    var lag = Number(dep && dep.lag_days != null ? dep.lag_days : dep.lagDays) || 0;
    if (!lag) return "";
    return (lag > 0 ? "+" : "") + lag + "d";
  }

  function predecessorText(task) {
    var settings = (window.currentProjectData && window.currentProjectData.settings) || {};
    var hoursPerDay = settings.hours_per_day || 8;
    var tasks = state.tasks;
    var deps = Array.isArray(task && task.dependencies) ? task.dependencies : [];
    var parts = [];
    deps.forEach(function (dep) {
      if (!dep) return;
      var predId = String(dep.predecessor_id || dep.predecessorId || dep);
      var predIndex = tasks.findIndex(function (item) { return String(item.id) === predId; });
      if (predIndex < 0) return;
      parts.push((predIndex + 1) + linkCode(dep.dependency_type || dep.dependencyType) + formatLag(dep, hoursPerDay));
    });
    return parts.join(", ");
  }

  function visibleRows(tasks) {
    var list = Array.isArray(tasks) ? tasks : state.tasks;
    var out = [];
    var hiddenAbove = null;
    list.forEach(function (task, index) {
      var level = Math.max(1, Number(task.outline_level || task.outlineLevel || 1));
      if (hiddenAbove != null) {
        if (level > hiddenAbove) return;
        hiddenAbove = null;
      }
      out.push({ task: task, index: index, displayId: index + 1 });
      if (isSummary(task) && state.collapsed[String(task.id)]) hiddenAbove = level;
    });
    return out;
  }

  function visibleTasks(tasks) {
    return visibleRows(tasks).map(function (row) { return row.task; });
  }

  function selectedRow() {
    var rows = visibleRows();
    if (!rows.length) return null;
    var row = Math.min(Math.max(0, state.selected.row), rows.length - 1);
    return rows[row] || null;
  }

  function selectedTask() {
    var row = selectedRow();
    return row ? row.task : null;
  }

  function selectTask(taskId, focus) {
    var rows = visibleRows();
    var index = rows.findIndex(function (row) { return String(row.task.id) === String(taskId); });
    if (index >= 0) state.selected.row = index;
    render();
    if (focus) focusSelected();
    if (typeof window.showTaskDetail === "function" && taskId) window.showTaskDetail(taskId);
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

  function cellContent(task, column, rowIndex, baselineIds) {
    var field = COLUMNS[column];
    if (field === "id") return String(rowIndex + 1);
    if (field === "indicators") return indicators(task, baselineIds);
    if (field === "mode") return esc(task.is_manual || task.isManual ? t("project-task-mode-manual", "Manual") : t("project-task-mode-auto", "Auto scheduled"));
    if (field === "wbs") return esc(task.wbs || "");
    if (field === "name") {
      var level = Math.max(1, Number(task.outline_level || task.outlineLevel || 1));
      var pad = (level - 1) * 14;
      var toggle = isSummary(task)
        ? '<button type="button" class="project-sheet-toggle" data-sheet-toggle="' + esc(task.id) + '" aria-expanded="' + (state.collapsed[String(task.id)] ? "false" : "true") + '" aria-label="' + esc(t(state.collapsed[String(task.id)] ? "project-expand-summary" : "project-collapse-summary", state.collapsed[String(task.id)] ? "Expand summary" : "Collapse summary")) + '">' + (state.collapsed[String(task.id)] ? "▸" : "▾") + "</button>"
        : "";
      return '<span class="project-sheet-outline" style="padding-inline-start:' + pad + 'px">' + toggle + esc(task.name || "") + "</span>";
    }
    if (field === "duration") return esc(durationText(task));
    if (field === "start") return esc(taskDate(task, "start"));
    if (field === "finish") return esc(taskDate(task, "finish"));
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
    var rows = visibleRows();
    if (!rows.length) {
      body.innerHTML = '<div class="empty-state-inline" role="status">' + esc(t("project-empty-tasks", "No tasks in this project")) + "</div>";
      return;
    }
    if (state.selected.row >= rows.length) state.selected.row = Math.max(0, rows.length - 1);
    var baselineIds = latestBaselineTaskIds();
    var html = "";
    rows.forEach(function (row, rowIndex) {
      var task = row.task;
      var selectedRowClass = rowIndex === state.selected.row ? " selected" : "";
      var idSelected = state.selectedIds[String(task.id)] ? " multi-selected" : "";
      html += '<div class="gantt-table-row project-sheet-row' + selectedRowClass + idSelected + '" role="row" data-task-id="' + esc(task.id) + '" data-row-index="' + rowIndex + '" aria-rowindex="' + (rowIndex + 1) + '">';
      COLUMNS.forEach(function (field, colIndex) {
        var selectedCell = rowIndex === state.selected.row && colIndex === state.selected.col;
        var editable = EDITABLE[field] ? " editable" : "";
        var error = state.cellErrors[cellKey(task.id, field)];
        var errorClass = error ? " cell-error" : "";
        var aria = error ? ' aria-invalid="true" aria-describedby="project-sheet-cell-error"' : "";
        html += '<div class="col-' + field + ' project-sheet-cell' + editable + (selectedCell ? " selected-cell" : "") + errorClass + '" role="gridcell" data-col="' + colIndex + '" data-field="' + field + '" data-task-id="' + esc(task.id) + '" tabindex="' + (selectedCell ? "0" : "-1") + '"' + aria + '>' +
          cellContent(task, colIndex, rowIndex, baselineIds) +
          (error ? '<span class="project-cell-error" role="alert">' + esc(error) + "</span>" : "") +
          "</div>";
      });
      html += "</div>";
    });
    body.innerHTML = html + '<div id="project-sheet-cell-error" class="sr-only" role="status" aria-live="assertive"></div>';
    body.setAttribute("aria-rowcount", String(rows.length));
    if (typeof window.applyGanttFilters === "function") window.applyGanttFilters();
  }

  function focusSelected() {
    var body = document.getElementById("gantt-table-body");
    if (!body) return;
    var cell = body.querySelector('.project-sheet-cell.selected-cell');
    if (cell && typeof cell.focus === "function") cell.focus();
  }

  function moveSelection(dRow, dCol) {
    var rows = visibleRows();
    if (!rows.length) return;
    state.selected.row = Math.min(rows.length - 1, Math.max(0, state.selected.row + dRow));
    state.selected.col = Math.min(COLUMNS.length - 1, Math.max(0, state.selected.col + dCol));
    render();
    focusSelected();
    var task = selectedTask();
    if (task && typeof window.showTaskDetail === "function") window.showTaskDetail(task.id);
  }

  function toggleCollapse(taskId) {
    var key = String(taskId);
    if (state.collapsed[key]) delete state.collapsed[key];
    else state.collapsed[key] = true;
    render();
    if (typeof window.renderGantt === "function") window.renderGantt(state.tasks, window.currentZoom || "week");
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
      if (event.shiftKey) {
        var taskId = cell.getAttribute("data-task-id");
        state.selectedIds[taskId] = !state.selectedIds[taskId];
      } else {
        state.selectedIds = {};
      }
      state.selected = { row: rowIndex, col: colIndex };
      render();
      focusSelected();
      if (typeof window.showTaskDetail === "function") window.showTaskDetail(cell.getAttribute("data-task-id"));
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
      var editableTarget = event.target && event.target.closest ? event.target.closest(".project-sheet-cell.editable") : null;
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
      if (key === "Escape") { state.selectedIds = {}; render(); focusSelected(); return; }
      if (key === "F2" || key === "Enter") {
        if (editableTarget && window.ProjectTaskSheetEdit) {
          event.preventDefault();
          window.ProjectTaskSheetEdit.beginEdit(editableTarget);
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
      var taskId = bar.getAttribute("data-task-id") ||
        (bar.closest(".gantt-row") && bar.closest(".gantt-row").getAttribute("data-task-id"));
      if (taskId) selectTask(taskId, false);
    });

    // Keyboard-accessible alternative to dragging Gantt bars: Alt+Arrow
    // moves the selected bar one working day earlier or later.
    document.addEventListener("keydown", function (event) {
      if (!event.altKey || (event.key !== "ArrowLeft" && event.key !== "ArrowRight")) return;
      var bar = event.target && event.target.closest ? event.target.closest(".gantt-bar, .gantt-milestone") : null;
      if (!bar) return;
      var row = bar.closest(".gantt-row");
      var taskId = bar.getAttribute("data-task-id") || (row && row.getAttribute("data-task-id"));
      if (!taskId || !window.ProjectTaskSheetEdit) return;
      event.preventDefault();
      window.ProjectTaskSheetEdit.nudgeTask(taskId, event.key === "ArrowLeft" ? -1 : 1);
    });
  }

  function init() {
    bind();
    if (!document.getElementById("gantt-table-body")) return;
    if (Array.isArray(window.currentTasks) && window.currentTasks.length) render(window.currentTasks);
  }

  window.ProjectTaskSheet = {
    COLUMNS: COLUMNS,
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
    isMilestone: isMilestone
  };
  document.addEventListener("DOMContentLoaded", init);
  if (document.readyState !== "loading") init();
})(window, document);
