"use strict";


var GANTT_PX_PER_DAY = { day: 40, week: 18, month: 6, quarter: 2 };
var GANTT_ROW_HEIGHT = 36;
var GANTT_LINK_CODES = {
  finish_to_start: "FS",
  start_to_start: "SS",
  finish_to_finish: "FF",
  start_to_finish: "SF",
};
var GANTT_LINK_ENDPOINTS = {
  FS: { from: "finish", to: "start" },
  SS: { from: "start", to: "start" },
  FF: { from: "finish", to: "finish" },
  SF: { from: "start", to: "finish" },
};

function ganttT(key, fallback, params) {
  var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  if (params && typeof params === "object" && typeof text === "string") {
    Object.keys(params).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
  }
  return text;
}

function ganttLocale() {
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

function ganttEscape(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function ganttScheduleApi() {
  return window.GBProjectSchedule && typeof window.GBProjectSchedule.schedule === "function"
    ? window.GBProjectSchedule
    : null;
}

/* A dependency may arrive as an id (old payloads) or as a typed link. */
function ganttDependencies(task) {
  var api = ganttScheduleApi();
  if (api && typeof api.dependencyList === "function") return api.dependencyList(task);
  var deps = task && task.dependencies;
  if (!Array.isArray(deps)) return [];
  return deps.map(function (dep) {
    if (dep == null) return null;
    if (typeof dep === "string" || typeof dep === "number") {
      return { predecessor_id: dep, dependency_type: "finish_to_start", lag_days: 0 };
    }
    return {
      predecessor_id: dep.predecessor_id != null ? dep.predecessor_id : dep.predecessorId,
      dependency_type: dep.dependency_type || dep.dependencyType || "finish_to_start",
      lag_days: Number(dep.lag_days != null ? dep.lag_days : dep.lagDays) || 0,
      lag_working_ticks: dep.lag_working_ticks != null ? Number(dep.lag_working_ticks)
        : (dep.lagWorkingTicks != null ? Number(dep.lagWorkingTicks) : null),
    };
  }).filter(function (dep) { return dep && dep.predecessor_id != null; });
}

function ganttProjectSettings() {
  var project = window.currentProjectData;
  return project && project.settings ? project.settings : null;
}

function ganttSchedule(tasks) {
  var api = ganttScheduleApi();
  if (!api) return null;
  var settings = ganttProjectSettings() || {};
  var project = window.currentProjectData || {};
  try {
    return api.schedule(tasks, {
      working_days: settings.working_days || settings.workingDays,
      holidays: settings.holidays,
      working_windows: settings.working_windows || settings.workingWindows,
      calendar_exceptions: settings.calendar_exceptions || settings.calendarExceptions,
      hours_per_day: settings.hours_per_day != null ? settings.hours_per_day : settings.hoursPerDay,
      project_start: settings.project_start || project.start_date || project.startDate,
      project_finish: project.end_date || project.endDate || settings.project_finish || settings.projectFinish,
      schedule_direction: settings.schedule_direction || settings.scheduleDirection,
    });
  } catch (error) {
    console.warn("Project schedule could not be computed:", error);
    return null;
  }
}

function ganttCriticalMap(schedule) {
  var map = {};
  if (!schedule || !schedule.tasks) return map;
  Object.keys(schedule.tasks).forEach(function (id) {
    map[id] = !!schedule.tasks[id].isCritical;
  });
  return map;
}

function ganttIsCritical(task, criticalMap) {
  var key = String(task && task.id);
  if (criticalMap && Object.prototype.hasOwnProperty.call(criticalMap, key)) {
    return criticalMap[key];
  }
  return !!(task && task.is_critical);
}

/* #3745 — inclusive duration for a bar without a stored end date. */
function ganttTaskDurationDays(task) {
  var api = ganttScheduleApi();
  if (api && typeof api.taskDurationDays === "function") {
    var days = api.taskDurationDays(task);
    if (days) return days;
  }
  return 1;
}

/* #3745 — the computed CPM values belong on the bar tooltip: late dates,
 * total/free float and the project's elapsed span. */
function ganttAnalysisText(analysis, spanDays) {
  if (!analysis) return "";
  var parts = [];
  var days = function (value) {
    return ganttT("project-days-value", "{ $days }d", { days: value });
  };
  if (analysis.lateStartDate) {
    parts.push(ganttT("project-analysis-late-start", "Late start") + " " + analysis.lateStartDate);
  }
  if (analysis.lateFinishDate) {
    parts.push(ganttT("project-analysis-late-finish", "Late finish") + " " + analysis.lateFinishDate);
  }
  if (analysis.totalFloatDays != null) {
    parts.push(ganttT("project-analysis-total-float", "Total float") + " " + days(analysis.totalFloatDays));
  }
  if (analysis.freeFloatDays != null) {
    parts.push(ganttT("project-analysis-free-float", "Free float") + " " + days(analysis.freeFloatDays));
  }
  if (spanDays != null) {
    parts.push(ganttT("project-analysis-elapsed-span", "Elapsed span") + " " + days(spanDays));
  }
  if (analysis.negativeFloat) {
    parts.push(ganttT("project-analysis-negative-float", "Negative float"));
  }
  return parts.length ? " · " + parts.join(" · ") : "";
}

function ganttLinkType(value) {
  var api = ganttScheduleApi();
  if (api && typeof api.normalizeType === "function") return api.normalizeType(value);
  var key = String(value == null ? "" : value).toLowerCase().replace(/[\s-]+/g, "_");
  return Object.prototype.hasOwnProperty.call(GANTT_LINK_CODES, key) ? key : "finish_to_start";
}

function ganttEndpointX(endpoint, startValue, endValue, rangeStart, pxPerDay) {
  var start = ganttDayNum(startValue);
  var end = ganttDayNum(endValue);
  if (isNaN(start)) start = rangeStart;
  if (isNaN(end)) end = start;
  return endpoint === "start"
    ? (start - rangeStart) * pxPerDay
    : (end - rangeStart + 1) * pxPerDay;
}

function ganttDayNum(dateStr) {
  if (!dateStr) return NaN;
  if (window.GBDateTime && window.GBDateTime.dayNumber) {
    var day = window.GBDateTime.dayNumber(dateStr);
    if (!isNaN(day)) return day;
  }
  return Math.round(Date.parse(dateStr) / 86400000);
}

function ganttDateFromDay(dayNum) {
  return new Date(dayNum * 86400000).toISOString().slice(0, 10);
}

function ganttTaskStart(task) {
  return task.start_date || task.startDate;
}
function ganttTaskEnd(task) {
  return task.end_date || task.endDate;
}

function ganttDateRange(tasks) {
  var min = Infinity;
  var max = -Infinity;
  tasks.forEach(function (t) {
    var s = ganttDayNum(ganttTaskStart(t));
    var e = ganttDayNum(ganttTaskEnd(t));
    if (isNaN(s) || isNaN(e)) return;
    if (s < min) min = s;
    if (e > max) max = e;
  });
  if (min === Infinity || max === -Infinity) {
    min = ganttDayNum(window.GBDateTime && window.GBDateTime.dateOnly
      ? window.GBDateTime.dateOnly(new Date())
      : new Date().toISOString().slice(0, 10));
    max = min + 30;
  }
  return { start: min - 1, end: max + 1, days: (max + 1) - (min - 1) + 1 };
}

function ganttRenderHeader(range, pxPerDay, zoom) {
  var html = "";
  var cursor = range.start;
  var end = range.end;
  var locale = ganttLocale();

  while (cursor <= end) {
    var d = new Date(cursor * 86400000);
    var label, widthDays;

    if (zoom === "quarter") {
      var qMonth = Math.floor(d.getUTCMonth() / 3) * 3;
      var qEnd = Date.UTC(d.getUTCFullYear(), qMonth + 3, 1) / 86400000;
      widthDays = qEnd - cursor;
      label = ganttT("project-gantt-quarter-label", "Q{ $quarter } { $year }", {
        quarter: Math.floor(d.getUTCMonth() / 3) + 1,
        year: d.getUTCFullYear()
      });
    } else if (zoom === "month") {
      var mEnd = Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 1) / 86400000;
      widthDays = mEnd - cursor;
      label = typeof gbFormatDate === "function"
        ? gbFormatDate(d, { locale: locale, month: "short", year: "numeric", timeZone: "UTC" })
        : d.toISOString().slice(0, 7);
    } else if (zoom === "week") {
      widthDays = 7;
      label = ganttT("project-gantt-week-label", "Wk { $date }", { date: ganttDateFromDay(cursor) });
    } else {
      widthDays = 1;
      var weekday = typeof gbFormatDate === "function"
        ? gbFormatDate(d, { locale: locale, weekday: "short", timeZone: "UTC" })
        : d.toUTCString().slice(0, 3);
      label = weekday + " " + d.getUTCDate();
    }

    var remaining = end - cursor + 1;
    if (widthDays > remaining) widthDays = remaining;

    html +=
      '<div class="timeline-day" style="width:' + (widthDays * pxPerDay) + 'px">' +
      '<div class="tl-label">' + label + "</div></div>";

    cursor += widthDays;
  }
  return html;
}

function ganttBaselineMap() {
  var project = window.currentProjectData || {};
  var map = {};
  (project.baselines || []).forEach(function (slot) {
    var revisions = slot.revisions || [];
    if (!revisions.length) return;
    var latest = revisions.slice().sort(function (a, b) {
      return (b.revision || 0) - (a.revision || 0);
    })[0];
    (latest.tasks || []).forEach(function (task) {
      map[String(task.task_id)] = {
        startDate: task.start_date,
        endDate: task.end_date,
        slot: slot.slot,
        slotName: slot.name,
        revision: latest.revision
      };
    });
  });
  return map;
}

function ganttRenderRow(task, range, pxPerDay, totalWidth, criticalMap, analysis, spanDays, baselineMap) {
  var s = ganttDayNum(ganttTaskStart(task));
  var e = ganttDayNum(ganttTaskEnd(task));
  var hasEnd = !isNaN(e);
  if (isNaN(s)) s = range.start;
  if (!hasEnd) e = s;
  var left = (s - range.start) * pxPerDay;
  var durDays = hasEnd ? Math.max(1, e - s + 1) : ganttTaskDurationDays(task);
  var width = durDays * pxPerDay;
  var pct = task.percent_complete || task.percentComplete || 0;
  var isMilestone = task.is_milestone || (task.task_type && String(task.task_type).toLowerCase() === "milestone");
  var isCritical = ganttIsCritical(task, criticalMap);
  var isSummary = !!(task.is_summary ||
    (window.ProjectTaskSheet && typeof window.ProjectTaskSheet.isSummary === "function" && window.ProjectTaskSheet.isSummary(task)));
  var durationText = ganttT("project-days-value", "{ $days }d", { days: durDays });
  var title = (task.name || "") +
    (isMilestone ? "" : " (" + pct + "% · " + durationText + ")") +
    (isCritical ? " — " + ganttT("project-critical-task", "Critical") : "") +
    ganttAnalysisText(analysis, spanDays) +
    " · " + ganttT("project-gantt-keyboard-hint", "Alt+Left/Right moves the bar; Enter selects the task.");
  var baseline = baselineMap && baselineMap[String(task.id)];
  var baselineHtml = "";
  if (baseline) {
    var bs = ganttDayNum(baseline.startDate);
    var be = ganttDayNum(baseline.endDate);
    if (!isNaN(bs) && !isNaN(be)) {
      var bLeft = (bs - range.start) * pxPerDay;
      var bWidth = Math.max(2, (Math.max(1, be - bs + 1)) * pxPerDay);
      var bTitle = ganttT("project-baseline-bar-label", "Baseline {slot} r{revision}: {start} → {end}", {
        slot: baseline.slotName || baseline.slot,
        revision: baseline.revision,
        start: baseline.startDate,
        end: baseline.endDate
      });
      baselineHtml = '<div class="gantt-baseline-bar" style="left:' + bLeft + 'px;width:' + bWidth + 'px" title="' +
        ganttEscape(bTitle) + '" aria-label="' + ganttEscape(bTitle) + '" role="img"></div>';
    }
  }
  var rowClass = "gantt-row";
  var selected = window.ProjectTaskSheet && typeof window.ProjectTaskSheet.selectedTask === "function"
    ? window.ProjectTaskSheet.selectedTask() : null;
  if (selected && String(selected.id) === String(task.id)) rowClass += " selected";
  var aria = ganttT("project-gantt-bar-aria", "{name}, {start} to {finish}, {percent}% complete", {
    name: task.name || "Task",
    start: ganttTaskStart(task) || "",
    finish: ganttTaskEnd(task) || "",
    percent: pct
  });

  if (isMilestone) {
    return (
      '<div class="' + rowClass + '" data-task-id="' + ganttEscape(task.id) + '" style="height:' + GANTT_ROW_HEIGHT + 'px;position:relative;width:' + totalWidth + 'px">' +
      baselineHtml +
      '<div class="gantt-milestone ' + (isCritical ? "critical" : "") + '" data-task-id="' + ganttEscape(task.id) + '" tabindex="0" role="button" aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight Enter" aria-label="' + ganttEscape(aria) + '" style="left:' + left + 'px" title="' +
      ganttEscape(title) + '"></div></div>'
    );
  }

  var cls = "gantt-bar";
  if (isCritical) cls += " critical";
  if (isSummary) cls += " summary";

  return (
    '<div class="' + rowClass + '" data-task-id="' + ganttEscape(task.id) + '" style="height:' + GANTT_ROW_HEIGHT + 'px;position:relative;width:' + totalWidth + 'px">' +
    baselineHtml +
    '<div class="' + cls + '" data-task-id="' + ganttEscape(task.id) + '" tabindex="0" role="button" aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight Enter" aria-label="' + ganttEscape(aria) + '" style="left:' + left + 'px;width:' + width + 'px" title="' +
    ganttEscape(title) + '">' +
    (isCritical ? '<span class="gantt-critical-mark" aria-hidden="true"></span>' : '') +
    '<span class="gantt-bar-label">' + ganttEscape(task.name || "Task") + "</span>" +
    '<div class="gantt-bar-fill" style="width:' + pct + '%"></div>' +
    "</div></div>"
  );
}

function ganttRenderArrows(tasks, range, pxPerDay, rowIndexById, criticalMap) {
  var links = [];
  tasks.forEach(function (succ) {
    ganttDependencies(succ).forEach(function (dep) {
      var pred = tasks.find(function (t) { return t.id === dep.predecessor_id; });
      if (!pred) return;
      links.push({
        pred: pred,
        succ: succ,
        dependency_type: dep.dependency_type,
        lag_days: dep.lag_days,
        critical: ganttIsCritical(pred, criticalMap) && ganttIsCritical(succ, criticalMap),
      });
    });
  });

  if (!links.length) return "";

  var totalWidth = range.days * pxPerDay;
  var totalHeight = tasks.length * GANTT_ROW_HEIGHT;

  var paths = "";
  links.forEach(function (link) {
    var predIdx = rowIndexById[link.pred.id];
    var succIdx = rowIndexById[link.succ.id];
    if (predIdx === undefined || succIdx === undefined) return;

    var type = ganttLinkType(link.dependency_type);
    var code = GANTT_LINK_CODES[type];
    var endpoints = GANTT_LINK_ENDPOINTS[code];
    var lag = Math.round(Number(link.lag_days) || 0);
    var signedLag = lag === 0 ? "0" : (lag > 0 ? "+" + lag : String(lag));
    var label = code + (lag === 0 ? "" : " " + signedLag);
    var predName = link.pred.name || String(link.pred.id);
    var succName = link.succ.name || String(link.succ.id);
    var description = predName + " " + code + " → " + succName + ", " +
      ganttT("project-dependency-lag", "Lag {$days}", { days: signedLag + "d" }) +
      (link.critical ? " · " + ganttT("project-critical-task", "Critical") : "");

    var x1 = ganttEndpointX(endpoints.from, ganttTaskStart(link.pred), ganttTaskEnd(link.pred), range.start, pxPerDay);
    var y1 = predIdx * GANTT_ROW_HEIGHT + GANTT_ROW_HEIGHT / 2;
    var x2 = ganttEndpointX(endpoints.to, ganttTaskStart(link.succ), ganttTaskEnd(link.succ), range.start, pxPerDay);
    var y2 = succIdx * GANTT_ROW_HEIGHT + GANTT_ROW_HEIGHT / 2;

    var dx = x2 - x1;
    var bend = dx >= 0 ? Math.max(24, dx / 2) : -Math.max(24, -dx / 2);
    var d = "M " + x1 + " " + y1 + " C " + (x1 + bend) + " " + y1 + ", " +
      (x2 - bend) + " " + y2 + ", " + x2 + " " + y2;
    var labelX = (x1 + x2) / 2;
    var labelY = (y1 + y2) / 2 - 6;

    paths +=
      '<g class="gantt-arrow' + (link.critical ? " critical" : "") + '" tabindex="0" role="img" aria-label="' +
      ganttEscape(description) + '">' +
      "<title>" + ganttEscape(description) + "</title>" +
      '<path class="gantt-arrow-hit" d="' + d + '"/>' +
      '<path class="gantt-arrow-line" d="' + d + '" marker-end="url(#ganttArrow)"/>' +
      '<text class="gantt-arrow-label" x="' + labelX + '" y="' + labelY + '" text-anchor="middle">' +
      ganttEscape(label) + "</text></g>";
  });

  return (
    '<svg class="gantt-arrows" width="' + totalWidth + '" height="' + totalHeight + '" ' +
    'viewBox="0 0 ' + totalWidth + " " + totalHeight + '" role="group" aria-label="' +
    ganttEscape(ganttT("project-dependencies", "Dependencies")) + '">' +
    '<defs><marker id="ganttArrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">' +
    '<path d="M 0 0 L 10 5 L 0 10 z" fill="currentColor"/></marker></defs>' + paths + "</svg>"
  );
}

function renderGantt(tasks, zoom) {
  var headerEl = document.getElementById("gantt-timeline-header");
  var bodyEl = document.getElementById("gantt-chart-body");
  if (!headerEl || !bodyEl) return;
  var chartScroll = bodyEl.parentElement ? bodyEl.parentElement.scrollTop : 0;
  var tableScroll = document.querySelector(".gantt-table") ? document.querySelector(".gantt-table").scrollTop : 0;

  zoom = zoom || "week";
  var allTasks = tasks || [];
  var schedule = ganttSchedule(allTasks);
  var displayTasks = allTasks.map(function (task) {
    var row = schedule && schedule.tasks ? schedule.tasks[String(task && task.id)] : null;
    if (!row || !row.earlyStartDate || !row.earlyFinishDate) return task;
    var copy = Object.assign({}, task);
    copy.start_date = row.earlyStartDate;
    copy.end_date = row.earlyFinishDate;
    copy.startDate = row.earlyStartDate;
    copy.endDate = row.earlyFinishDate;
    return copy;
  });
  var visibleSource = window.ProjectTaskSheet && typeof window.ProjectTaskSheet.visibleTasks === "function"
    ? window.ProjectTaskSheet.visibleTasks(allTasks)
    : allTasks;
  var visibleIds = {};
  visibleSource.forEach(function (task) { visibleIds[String(task.id)] = true; });
  tasks = displayTasks.filter(function (task) { return visibleIds[String(task.id)]; });
  // #4717 — consume additive validated TimelineView.gantt_geometry when available.
  if (window.ProjectGanttGeometryRender && window.ProjectGanttGeometryRender.consume(allTasks, zoom, {
    visibleTaskIds: visibleIds,
    schedule: schedule,
    chartScroll: chartScroll,
    tableScroll: tableScroll
  })) return;
  bodyEl.setAttribute("data-gantt-source", "legacy");
  headerEl.setAttribute("data-gantt-source", "legacy");
  var pxPerDay = GANTT_PX_PER_DAY[zoom] || GANTT_PX_PER_DAY.week;
  var range = ganttDateRange(displayTasks);
  var totalWidth = range.days * pxPerDay;
  var criticalMap = ganttCriticalMap(schedule);
  var baselineMap = ganttBaselineMap();

  headerEl.innerHTML = ganttRenderHeader(range, pxPerDay, zoom);
  headerEl.style.width = totalWidth + "px";

  var rowIndexById = {};
  tasks.forEach(function (t, i) { rowIndexById[t.id] = i; });

  var rowsHtml = "";
  tasks.forEach(function (t) {
    var analysis = schedule && schedule.tasks ? schedule.tasks[String(t.id)] : null;
    rowsHtml += ganttRenderRow(t, range, pxPerDay, totalWidth, criticalMap, analysis,
      schedule ? schedule.spanDays : null, baselineMap);
  });

  if (!tasks.length) {
    bodyEl.innerHTML = '<div class="empty-state-inline"><p>' + ganttEscape(ganttT("project-no-tasks-to-display", "No tasks to display")) + '</p></div>';
    bodyEl.style.width = "";
    return;
  }

  var progressLine = "";
  var project = window.currentProjectData || {};
  var statusDate = project.status_date || project.statusDate;
  if (statusDate) {
    var statusDay = ganttDayNum(statusDate);
    if (!isNaN(statusDay)) {
      var lineLeft = (statusDay - range.start + 0.5) * pxPerDay;
      var lineTitle = ganttT("project-status-line-label", "Status date {date}", { date: statusDate });
      progressLine = '<div class="gantt-progress-line" style="left:' + lineLeft + 'px" title="' +
        ganttEscape(lineTitle) + '" aria-label="' + ganttEscape(lineTitle) + '" role="img"></div>';
    }
  }

  bodyEl.innerHTML = progressLine + rowsHtml + ganttRenderArrows(tasks, range, pxPerDay, rowIndexById, criticalMap);
  bodyEl.style.width = totalWidth + "px";
  var showCritical = document.getElementById("show-critical");
  bodyEl.setAttribute("data-show-critical", !showCritical || showCritical.checked ? "true" : "false");

  if (typeof window.applyGanttFilters === "function") window.applyGanttFilters();

  syncGanttScroll();
  if (bodyEl.parentElement) bodyEl.parentElement.scrollTop = chartScroll;
  var table = document.querySelector(".gantt-table");
  if (table) table.scrollTop = tableScroll;
  if (window.ProjectTaskSheet && typeof window.ProjectTaskSheet.syncGanttSelection === "function") {
    window.ProjectTaskSheet.syncGanttSelection();
  }
}

function syncGanttScroll() {
  var table = document.querySelector(".gantt-table");
  var chart = document.querySelector(".gantt-chart");
  if (!table || !chart) return;
  if (table.getAttribute("data-gantt-sync") === "1") return;
  table.setAttribute("data-gantt-sync", "1");

  var syncing = false;
  table.addEventListener("scroll", function () {
    if (syncing) return;
    syncing = true;
    chart.scrollTop = table.scrollTop;
    window.setTimeout(function () { syncing = false; }, 0);
  });
  chart.addEventListener("scroll", function () {
    if (syncing) return;
    syncing = true;
    table.scrollTop = chart.scrollTop;
    window.setTimeout(function () { syncing = false; }, 0);
  });
}

window.renderGantt = renderGantt;
window.GANTT_ROW_HEIGHT = GANTT_ROW_HEIGHT;
window.ganttDependencies = ganttDependencies;
window.ganttLinkType = ganttLinkType;
window.ganttEndpointX = ganttEndpointX;
window.ganttSchedule = ganttSchedule;
window.ganttCriticalMap = ganttCriticalMap;
window.ganttRenderHeader = ganttRenderHeader;
window.syncGanttScroll = syncGanttScroll;
