"use strict";

/*
 * #4717 — Project Gantt DOM consumer for the additive timeline
 * `gantt_geometry` payload, plus the read-only drag-preview refusal surface.
 *
 * Geometry is applied only when it normalizes inside project-gantt-geometry's
 * bounds and still matches the current task snapshot. Otherwise `consume`
 * returns false and the legacy Gantt renderer keeps ownership of the chart.
 * Unsupported drag constraints are refused locally with a typed status and
 * never issue a mutation request.
 */
(function (root) {
  var DAY_OFFSET = 4; /* botooxml day 0 is Monday 1970-01-05; JS epoch is 1970-01-01. */
  var state = {
    projectId: null,
    geometry: null,
    signature: "",
    tasks: [],
    guardInstalled: false,
    renderSeq: 0
  };

  function api() { return root.ProjectGanttGeometry || null; }
  function doc() { return root.document || (typeof document !== "undefined" ? document : null); }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }
  function t(key, fallback, params) {
    var text = typeof root.gbT === "function" ? root.gbT(key, fallback, params) : fallback;
    if (params && typeof params === "object" && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        var value = String(params[name]);
        text = text
          .split("{" + name + "}").join(value)
          .split("{$" + name + "}").join(value)
          .split("{ $" + name + " }").join(value);
      });
    }
    return text;
  }
  function round3(value) { return Math.round(value * 1000) / 1000; }
  function numberOr(value, fallback) {
    var number = Number(value);
    return isFinite(number) ? number : fallback;
  }
  function taskIdOf(task) { return String(task && task.id != null ? task.id : ""); }
  function colorCss(fill) {
    if (!fill) return "";
    return "rgba(" + fill.r + "," + fill.g + "," + fill.b + "," + (fill.a / 255) + ")";
  }
  function clear() {
    state.renderSeq += 1;
    state.geometry = null; state.signature = ""; state.tasks = []; state.projectId = null;
  }
  function currentGeometry() { return state.geometry; }

  function fetchTimeline(projectId) {
    if (!projectId || typeof root.fetch !== "function") return Promise.resolve(null);
    var expected = String(projectId);
    try {
      return root.fetch("/api/projects/" + encodeURIComponent(expected) + "/timeline", {
        credentials: "same-origin"
      }).then(function (resp) {
        if (!resp || !resp.ok) return null;
        return resp.json();
      }).then(function (data) {
        if (!data || typeof data !== "object") return null;
        if (data.project_id && String(data.project_id) !== expected) return null;
        return data;
      }).catch(function () {
        return null;
      });
    } catch (error) {
      return Promise.resolve(null);
    }
  }

  function applyTimeline(projectId, timeline, tasks) {
    var geometryApi = api();
    clear();
    if (!geometryApi || !projectId || !Array.isArray(tasks)) return null;
    if (!geometryApi.taskUids(tasks)) return null;
    var raw = timeline && timeline.gantt_geometry;
    var geometry = raw ? geometryApi.normalize(raw) : null;
    if (!geometry) return null;
    state.projectId = String(projectId);
    state.geometry = geometry;
    state.signature = geometryApi.tasksSignature(tasks);
    state.tasks = tasks;
    return geometry;
  }

  function headerHtml(view, zoom) {
    if (typeof root.ganttRenderHeader === "function") {
      var range = {
        start: view.effective_start_day + DAY_OFFSET,
        end: view.effective_end_day + DAY_OFFSET,
        days: view.span_days
      };
      return root.ganttRenderHeader(range, view.px_per_day, zoom);
    }
    return view.working_bands.map(function (band) {
      return '<div class="timeline-day" style="width:' + round3(band.width_css_px) +
        'px"><div class="tl-label">' + esc(band.start_day + DAY_OFFSET) + "</div></div>";
    }).join("");
  }

  function bandsHtml(view) {
    return view.working_bands.map(function (band) {
      var cls = "gantt-band " + (band.working ? "working" : "nonworking") +
        (band.holiday ? " holiday" : "");
      return '<div class="' + cls + '" data-start-day="' + band.start_day +
        '" data-end-day="' + band.end_day + '" data-working="' + (band.working ? "true" : "false") +
        '" data-holiday="' + (band.holiday ? "true" : "false") +
        '" style="left:' + round3(band.x_css_px) + "px;width:" +
        round3(band.width_css_px) + 'px"></div>';
    }).join("");
  }

  function percentOf(task) {
    var raw = task && (task.percent_complete != null ? task.percent_complete : task.percentComplete);
    var pct = numberOr(raw, 0);
    if (pct < 0) pct = 0;
    if (pct > 100) pct = 100;
    return pct;
  }
  function isSummary(task) {
    return !!(task && (task.is_summary || task.isSummary ||
      (root.ProjectTaskSheet && typeof root.ProjectTaskSheet.isSummary === "function" &&
        root.ProjectTaskSheet.isSummary(task))));
  }
  function selectedId() {
    var sheet = root.ProjectTaskSheet;
    if (!sheet || typeof sheet.selectedTask !== "function") return null;
    var selected = sheet.selectedTask();
    return selected && selected.id != null ? String(selected.id) : null;
  }

  function rowHtml(row, view, selected) {
    var task = row.task;
    var taskId = row.task_id;
    var height = round3(row.height_css_px);
    var rowClass = "gantt-row" + (selected && selected === taskId ? " selected" : "");
    var html = '<div class="' + rowClass + '" data-task-id="' + esc(taskId) +
      '" data-gantt-uid="' + row.uid + '" style="height:' + height +
      "px;position:relative;width:" + round3(view.total_width_css_px) + 'px">';
    if (row.baseline_bar) {
      var base = row.baseline_bar;
      var baseTitle = t("project-baseline-bar-label", "Baseline: {start} → {end}", {
        start: "day " + base.start_day,
        end: "day " + base.end_day
      });
      html += '<div class="gantt-baseline-bar" style="left:' + round3(base.x_css_px) +
        "px;width:" + round3(base.width_css_px) + 'px" title="' + esc(baseTitle) +
        '" aria-label="' + esc(baseTitle) + '" role="img"></div>';
    }
    var label = row.accessible_label || (row.name + " (task " + row.uid + ")");
    var hint = t("project-gantt-keyboard-hint", "Alt+Left/Right moves the bar; Enter selects the task.");
    var title = label + " · " + hint;
    if (row.milestone) {
      if (row.milestone.visible) {
        html += '<div class="gantt-milestone' + (row.milestone.critical ? " critical" : "") +
          '" data-task-id="' + esc(taskId) + '" data-gantt-uid="' + row.uid +
          '" data-marker-size="' + round3(row.milestone.size_css_px) +
          '" tabindex="0" role="button" aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight Enter" aria-label="' +
          esc(label) + '" style="left:' + round3(row.milestone.x_css_px) +
          '" data-gantt-fill="' + esc(colorCss(row.milestone.fill)) +
          '" title="' + esc(title) + '"></div>';
      }
    } else if (row.bar) {
      var bar = row.bar;
      var cls = "gantt-bar" + (bar.critical ? " critical" : "") +
        (isSummary(task) ? " summary" : "");
      var pct = percentOf(task);
      html += '<div class="' + cls + '" data-task-id="' + esc(taskId) +
        '" data-gantt-uid="' + row.uid + '" tabindex="0" role="button" aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight Enter" aria-label="' +
        esc(label) + '" style="left:' + round3(bar.x_css_px) + "px;width:" +
        round3(bar.width_css_px) + 'px" data-gantt-fill="' + esc(colorCss(bar.fill)) +
        '" title="' + esc(title) + '">' +
        (bar.critical ? '<span class="gantt-critical-mark" aria-hidden="true"></span>' : "") +
        '<span class="gantt-bar-label">' + esc(row.name || "Task") + "</span>" +
        '<div class="gantt-bar-fill" style="width:' + pct + '%"></div></div>';
    }
    return html + "</div>";
  }

  function arrowsHtml(view) {
    var byUid = Object.create(null);
    view.rows.forEach(function (row) { byUid[row.uid] = row; });
    var paths = "";
    view.dependency_endpoints.forEach(function (ep) {
      var pred = byUid[ep.predecessor_uid];
      var succ = byUid[ep.successor_uid];
      if (!pred || !succ) return;
      var x1 = ep.from_x_css_px;
      var y1 = ep.from_y_css_px;
      var x2 = ep.to_x_css_px;
      var y2 = ep.to_y_css_px;
      var dx = x2 - x1;
      var bend = dx >= 0 ? Math.max(24, dx / 2) : -Math.max(24, -dx / 2);
      var d = "M " + x1 + " " + y1 + " C " + (x1 + bend) + " " + y1 + ", " +
        (x2 - bend) + " " + y2 + ", " + x2 + " " + y2;
      var lag = api() ? api().signedLag(ep.lag_days) : String(ep.lag_days);
      var label = ep.code + (Math.round(Number(ep.lag_days) || 0) === 0 ? "" : " " + lag);
      var critical = !!(pred.bar && pred.bar.critical || pred.milestone && pred.milestone.critical) &&
        !!(succ.bar && succ.bar.critical || succ.milestone && succ.milestone.critical);
      var description = (pred.name || pred.uid) + " " + ep.code + " → " + (succ.name || succ.uid) +
        ", " + t("project-dependency-lag", "Lag {$days}", { days: lag + "d" }) +
        (critical ? " · " + t("project-critical-task", "Critical") : "");
      paths += '<g class="gantt-arrow' + (critical ? " critical" : "") +
        '" data-predecessor-uid="' + ep.predecessor_uid + '" data-successor-uid="' +
        ep.successor_uid + '" tabindex="0" role="img" aria-label="' + esc(description) + '">' +
        "<title>" + esc(description) + "</title>" +
        '<path class="gantt-arrow-hit" d="' + d + '"/>' +
        '<path class="gantt-arrow-line" d="' + d + '" marker-end="url(#ganttArrow)"/>' +
        '<text class="gantt-arrow-label" x="' + round3((x1 + x2) / 2) + '" y="' +
        round3((y1 + y2) / 2 - 6) + '" text-anchor="middle">' + esc(label) + "</text></g>";
    });
    if (!paths) return "";
    var width = round3(view.total_width_css_px);
    var height = round3(view.total_height_css_px);
    return '<svg class="gantt-arrows" width="' + width + '" height="' + height +
      '" viewBox="0 0 ' + width + " " + height + '" role="group" aria-label="' +
      esc(t("project-dependencies", "Dependencies")) + '">' +
      '<defs><marker id="ganttArrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">' +
      '<path d="M 0 0 L 10 5 L 0 10 z" fill="currentColor"/></marker></defs>' + paths + "</svg>";
  }

  function progressLineHtml(view) {
    var project = root.currentProjectData || {};
    var statusDate = project.status_date || project.statusDate;
    if (!statusDate) return "";
    var ms = Date.parse(String(statusDate).slice(0, 10) + "T00:00:00Z");
    if (!isFinite(ms)) return "";
    var statusDay = Math.round(ms / 86400000) - DAY_OFFSET;
    if (statusDay < view.effective_start_day || statusDay > view.effective_end_day) return "";
    var left = (statusDay - view.effective_start_day + 0.5) * view.px_per_day;
    var title = t("project-status-line-label", "Status date {date}", { date: statusDate });
    return '<div class="gantt-progress-line" style="left:' + round3(left) + 'px" title="' +
      esc(title) + '" aria-label="' + esc(title) + '" role="img"></div>';
  }

  function paintView(view, zoomName, options, source) {
    var document = doc();
    if (!document || typeof document.getElementById !== "function") return false;
    var headerEl = document.getElementById("gantt-timeline-header");
    var bodyEl = document.getElementById("gantt-chart-body");
    if (!headerEl || !bodyEl) return false;
    var chartScroll = numberOr(options.chartScroll,
      bodyEl.parentElement ? bodyEl.parentElement.scrollTop : 0);
    var tableScroll = numberOr(options.tableScroll, 0);
    var selected = selectedId();
    headerEl.innerHTML = headerHtml(view, zoomName);
    headerEl.style.width = round3(view.total_width_css_px) + "px";
    var rowsHtml = view.rows.map(function (row) {
      return rowHtml(row, view, selected);
    }).join("");
    bodyEl.innerHTML = progressLineHtml(view) + bandsHtml(view) + rowsHtml + arrowsHtml(view);
    bodyEl.style.width = round3(view.total_width_css_px) + "px";
    var showCritical = document.getElementById("show-critical");
    bodyEl.setAttribute("data-show-critical", !showCritical || showCritical.checked ? "true" : "false");
    bodyEl.setAttribute("data-gantt-source", source || "geometry");
    headerEl.setAttribute("data-gantt-source", source || "geometry");
    if (typeof root.applyGanttFilters === "function") root.applyGanttFilters();
    if (typeof root.syncGanttScroll === "function") root.syncGanttScroll();
    if (bodyEl.parentElement) bodyEl.parentElement.scrollTop = chartScroll;
    var table = typeof document.querySelector === "function" ? document.querySelector(".gantt-table") : null;
    if (table) table.scrollTop = tableScroll;
    if (root.ProjectTaskSheet && typeof root.ProjectTaskSheet.syncGanttSelection === "function") {
      root.ProjectTaskSheet.syncGanttSelection();
    }
    return true;
  }
  function renderWithWasm(tasks, zoomName, options, geometry, token) {
    var bridge = root.ProjectGanttWasmRender;
    if (!bridge || typeof bridge.request !== "function") return;
    var projectId = state.projectId;
    var signature = state.signature;
    bridge.request(tasks, geometry, zoomName, options).then(function (view) {
      if (!view || token !== state.renderSeq || state.projectId !== projectId ||
          state.signature !== signature) return;
      if (root.currentProjectId != null && String(root.currentProjectId) !== projectId) return;
      var currentTasks = Array.isArray(root.currentTasks) ? root.currentTasks : tasks;
      var geometryApi = api();
      if (!geometryApi || geometryApi.tasksSignature(currentTasks) !== signature) return;
      if (paintView(view, zoomName, options, "wasm-render")) {
        var document = doc();
        var bodyEl = document && typeof document.getElementById === "function"
          ? document.getElementById("gantt-chart-body") : null;
        if (bodyEl) bodyEl.setAttribute("data-gantt-wasm", "ok");
      }
    }).catch(function () { /* native geometry already painted */ });
  }

  function consume(tasks, zoom, options) {
    var geometryApi = api();
    if (!geometryApi || !state.geometry || !state.projectId) return false;
    if (root.currentProjectId != null && String(root.currentProjectId) !== state.projectId) return false;
    if (geometryApi.tasksSignature(tasks) !== state.signature) return false;
    options = options || {};
    var zoomName = typeof zoom === "string" && geometryApi.PX_PER_DAY[zoom] ? zoom : "week";
    var view = geometryApi.buildView(state.geometry, tasks, {
      zoom: zoomName,
      pxPerDay: geometryApi.PX_PER_DAY[zoomName],
      visibleTaskIds: options.visibleTaskIds
    });
    if (!view || !view.rows.length) return false;
    var document = doc();
    if (!document || typeof document.getElementById !== "function") return false;
    var headerEl = document.getElementById("gantt-timeline-header");
    var bodyEl = document.getElementById("gantt-chart-body");
    if (!headerEl || !bodyEl) return false;
    var token = state.renderSeq = state.renderSeq + 1;
    if (!paintView(view, zoomName, options, "geometry")) return false;
    renderWithWasm(tasks, zoomName, options, state.geometry, token);
    return true;
  }

  function findTask(taskId) {
    var id = String(taskId);
    var list = Array.isArray(root.currentTasks) ? root.currentTasks : state.tasks;
    if (!Array.isArray(list)) return null;
    for (var i = 0; i < list.length; i += 1) {
      if (taskIdOf(list[i]) === id) return list[i];
    }
    return null;
  }

  function taskDays(task, uid) {
    var geometryApi = api();
    var geometry = state.geometry;
    if (geometry && geometry._rowUids && geometry._rowUids[uid]) {
      var row = geometry._rowUids[uid];
      if (row.bar) return { start: row.bar.start_day, end: row.bar.end_day };
      if (row.milestone) return { start: row.milestone.day, end: row.milestone.day };
    }
    var start = geometryApi ? geometryApi.dateToGanttDay(task.start_date || task.startDate) : null;
    var end = geometryApi ? geometryApi.dateToGanttDay(task.end_date || task.endDate || task.start_date || task.startDate) : null;
    if (start == null || end == null || end < start) return null;
    return { start: start, end: end };
  }

  function ensureStatusNode() {
    var document = doc();
    if (!document) return null;
    var existing = typeof document.getElementById === "function"
      ? document.getElementById("project-gantt-preview-status") : null;
    if (existing) return existing;
    if (typeof document.createElement !== "function") return null;
    var node = document.createElement("div");
    node.id = "project-gantt-preview-status";
    node.className = "project-tracking-status project-gantt-preview-status";
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    node.setAttribute("aria-atomic", "true");
    var chart = typeof document.getElementById === "function" ? document.getElementById("gantt-chart-body") : null;
    var chartShell = chart && chart.parentElement ? chart.parentElement : null;
    var host = chartShell && chartShell.parentElement ? chartShell.parentElement : null;
    if (!host && typeof document.getElementById === "function") host = document.getElementById("gantt-view");
    if (!host) host = typeof document.querySelector === "function" ? document.querySelector(".project-app") : null;
    if (!host) return node;
    if (chartShell && typeof host.insertBefore === "function") host.insertBefore(node, chartShell);
    else if (typeof host.appendChild === "function") host.appendChild(node);
    return node;
  }

  function showRefusal(result, taskId) {
    var node = ensureStatusNode();
    if (!node) return null;
    node.textContent = api() ? api().refusalMessage(result) : "Drag preview refused; no dates were changed.";
    node.setAttribute("data-tone", "error");
    node.setAttribute("data-refusal-code", result.code || "refused");
    node.setAttribute("data-refusal-reason", result.reason || "");
    node.setAttribute("data-refusal-task-id", taskId == null ? "" : String(taskId));
    return node;
  }

  function requestPreview(taskId, direction) {
    var review = root.ProjectGanttScheduleReview;
    if (review && typeof review.previewNudge === "function") {
      return review.previewNudge(taskId, direction);
    }
    var geometryApi = api();
    if (!geometryApi) return null;
    var task = findTask(taskId);
    if (!task) return null;
    var tasks = Array.isArray(root.currentTasks) ? root.currentTasks : state.tasks;
    var uids = geometryApi.taskUids(tasks);
    var uid = uids && uids.byTaskId[String(taskId)] != null ? uids.byTaskId[String(taskId)] : 0;
    var days = taskDays(task, uid);
    var delta = Number(direction) < 0 ? -1 : 1;
    var start = days ? days.start + delta : null;
    var end = days ? days.end + delta : null;
    var result = geometryApi.previewDrag(task, start, end, { uid: uid });
    if (result.refused) showRefusal(result, taskId);
    return result;
  }

  function handleKeydown(event) {
    if (!event || !event.altKey) return;
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    var target = event.target;
    var bar = target && typeof target.closest === "function"
      ? target.closest(".gantt-bar, .gantt-milestone") : null;
    if (!bar) return;
    var row = typeof bar.closest === "function" ? bar.closest(".gantt-row") : null;
    var taskId = bar.getAttribute("data-task-id") ||
      (row && row.getAttribute ? row.getAttribute("data-task-id") : null);
    if (!taskId) return;
    var result = requestPreview(taskId, event.key === "ArrowLeft" ? -1 : 1);
    if ((result && typeof result.then === "function") || (result && result.refused)) {
      event.preventDefault();
      if (typeof event.stopImmediatePropagation === "function") event.stopImmediatePropagation();
      else if (typeof event.stopPropagation === "function") event.stopPropagation();
    }
  }

  function installPreviewGuard() {
    if (state.guardInstalled) return;
    var document = doc();
    if (!document || typeof document.addEventListener !== "function") return;
    document.addEventListener("keydown", handleKeydown, true);
    state.guardInstalled = true;
  }

  if (typeof root.addEventListener === "function" && !root.document) {
    root.addEventListener("keydown", handleKeydown, true);
    state.guardInstalled = true;
  } else {
    installPreviewGuard();
  }

  root.ProjectGanttGeometryRender = {
    clear: clear,
    fetchTimeline: fetchTimeline,
    applyTimeline: applyTimeline,
    currentGeometry: currentGeometry,
    consume: consume,
    requestPreview: requestPreview,
    showRefusal: showRefusal,
    installPreviewGuard: installPreviewGuard
  };
})(typeof window !== "undefined" ? window : globalThis);
