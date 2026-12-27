"use strict";

/*
 * #4717 — Project Gantt geometry consumer core: stable server-compatible UID
 * mapping, zoom/collapse view projection, scroll windowing and hit testing.
 * Normalization lives in project-gantt-geometry-normalize.js and the typed
 * read-only drag-preview refusal contract in project-gantt-geometry-preview.js.
 */
(function (root) {
  var MAX_U32 = 4294967295;
  var MAX_PX_PER_DAY = 1000;
  var MAX_ROW_HEIGHT = 1000;
  var MAX_DAY = 100000000;
  var ZOOMS = { day: true, week: true, month: true, quarter: true };
  var PX_PER_DAY = { day: 40, week: 18, month: 6, quarter: 2 };

  function finite(value) {
    return typeof value === "number" && isFinite(value);
  }
  function positive(value) {
    return finite(value) && value > 0;
  }
  function nonNegative(value) {
    return finite(value) && value >= 0;
  }
  function integerIn(value, min, max) {
    return finite(value) && Math.floor(value) === value &&
      value >= min && value <= max;
  }
  function isObject(value) {
    return !!value && typeof value === "object" && !Array.isArray(value);
  }

  /* Mirrors botproject::gantt_adapter::project_task_uids exactly. */
  function uuidHex(value) {
    var hex = String(value == null ? "" : value).replace(/-/g, "").toLowerCase();
    return /^[0-9a-f]{32}$/.test(hex) ? hex : null;
  }
  function uuidBytes(hex) {
    var bytes = [];
    for (var i = 0; i < 32; i += 2) bytes.push(parseInt(hex.slice(i, i + 2), 16));
    return bytes;
  }
  function fallbackUid(bytes) {
    var hash = 0x811c9dc5;
    for (var i = 0; i < bytes.length; i += 1) {
      hash = (hash ^ bytes[i]) >>> 0;
      hash = Math.imul(hash, 0x01000193) >>> 0;
    }
    return hash === 0 ? 1 : hash;
  }
  function sourceUidOf(task) {
    var raw = task && (task.source_uid != null ? task.source_uid
      : (task.meta && task.meta.source_uid != null ? task.meta.source_uid : task.sourceUid));
    if (raw === undefined || raw === null) return null;
    var value = Number(raw);
    if (!isFinite(value) || Math.floor(value) !== value || value < 1 || value > MAX_U32) return null;
    return value;
  }
  function taskUids(tasks) {
    if (!Array.isArray(tasks)) return null;
    var unique = Object.create(null);
    for (var i = 0; i < tasks.length; i += 1) {
      var task = tasks[i];
      if (!isObject(task)) return null;
      var id = String(task.id == null ? "" : task.id);
      var hex = uuidHex(id);
      if (!hex) return null;
      unique[id] = { id: id, hex: hex, task: task };
    }
    var ordered = Object.keys(unique).map(function (id) { return unique[id]; });
    ordered.sort(function (a, b) { return a.hex < b.hex ? -1 : (a.hex > b.hex ? 1 : 0); });
    var used = Object.create(null);
    var byTaskId = Object.create(null);
    var byUid = Object.create(null);
    for (var a = 0; a < ordered.length; a += 1) {
      var explicit = sourceUidOf(ordered[a].task);
      if (explicit != null && !used[explicit]) {
        used[explicit] = true;
        byTaskId[ordered[a].id] = explicit;
        byUid[explicit] = ordered[a].id;
      }
    }
    for (var c = 0; c < ordered.length; c += 1) {
      if (byTaskId[ordered[c].id] != null) continue;
      var candidate = fallbackUid(uuidBytes(ordered[c].hex));
      var probes = 0;
      while (used[candidate]) {
        candidate = (candidate + 1) >>> 0;
        if (candidate === 0) candidate = 1;
        probes += 1;
        if (probes > MAX_U32) return null;
      }
      used[candidate] = true;
      byTaskId[ordered[c].id] = candidate;
      byUid[candidate] = ordered[c].id;
    }
    return { byTaskId: byTaskId, byUid: byUid };
  }

  function dateToGanttDay(value) {
    if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}/.test(value)) return null;
    var ms = Date.parse(value.slice(0, 10) + "T00:00:00Z");
    if (!isFinite(ms)) return null;
    return Math.round((ms - Date.UTC(1970, 0, 5)) / 86400000);
  }
  function taskDate(task, names) {
    for (var i = 0; i < names.length; i += 1) {
      var name = names[i];
      if (task && task[name] != null) return task[name];
      if (task && task.meta && task.meta[name] != null) return task.meta[name];
    }
    return null;
  }
  function buildView(geometry, tasks, options) {
    if (!geometry || !Array.isArray(tasks)) return null;
    options = options || {};
    var uids = taskUids(tasks);
    if (!uids) return null;
    var rowByTaskId = Object.create(null);
    for (var r = 0; r < geometry.rows.length; r += 1) {
      var geometryRow = geometry.rows[r];
      var taskId = uids.byUid[geometryRow.uid];
      if (!taskId || rowByTaskId[taskId]) return null;
      rowByTaskId[taskId] = geometryRow;
    }
    var visibleTaskIds = options.visibleTaskIds || null;
    var selected = [];
    var seenUids = Object.create(null);
    for (var t = 0; t < tasks.length; t += 1) {
      var task = tasks[t];
      var id = String(task.id);
      if (visibleTaskIds && !Object.prototype.hasOwnProperty.call(visibleTaskIds, id)) continue;
      var row = rowByTaskId[id];
      if (!row || seenUids[row.uid]) return null;
      seenUids[row.uid] = true;
      selected.push({ task: task, row: row });
    }
    if (!selected.length) return null;

    var zoom = typeof options.zoom === "string" && ZOOMS[options.zoom] ? options.zoom : geometry.zoom;
    var pxPerDay = positive(options.pxPerDay) ? options.pxPerDay
      : (PX_PER_DAY[zoom] || geometry.px_per_day);
    if (!positive(pxPerDay) || pxPerDay > MAX_PX_PER_DAY) return null;
    var scale = pxPerDay / geometry.px_per_day;
    if (!positive(scale) || scale > MAX_PX_PER_DAY || scale < 1 / MAX_PX_PER_DAY) return null;

    var scaleBar = function (bar) {
      if (!bar) return null;
      return {
        start_day: bar.start_day,
        end_day: bar.end_day,
        x_css_px: bar.x_css_px * scale,
        width_css_px: bar.width_css_px * scale,
        critical: bar.critical,
        fill: bar.fill
      };
    };
    var rows = [];
    var viewRowByUid = Object.create(null);
    var rowTop = Object.create(null);
    var top = 0;
    for (var s = 0; s < selected.length; s += 1) {
      var item = selected[s];
      var source = item.row;
      var height = positive(options.rowHeight) ? options.rowHeight : source.height_css_px;
      if (!positive(height) || height > MAX_ROW_HEIGHT) return null;
      var milestone = source.milestone ? {
        day: source.milestone.day,
        x_css_px: source.milestone.x_css_px * scale,
        size_css_px: source.milestone.size_css_px,
        visible: source.milestone.visible,
        critical: source.milestone.critical,
        fill: source.milestone.fill
      } : null;
      var viewRow = {
        uid: source.uid,
        task_id: idOf(item.task),
        name: source.name,
        depth: source.depth,
        top_css_px: top,
        height_css_px: height,
        bar: scaleBar(source.bar),
        baseline_bar: scaleBar(source.baseline_bar),
        milestone: milestone,
        accessible_label: source.accessible_label,
        task: item.task
      };
      rows.push(viewRow);
      viewRowByUid[viewRow.uid] = viewRow;
      rowTop[viewRow.uid] = { top: top, height: height };
      top += height;
    }

    var bands = geometry.working_bands.map(function (band) {
      return {
        start_day: band.start_day,
        end_day: band.end_day,
        working: band.working,
        holiday: band.holiday,
        x_css_px: band.x_css_px * scale,
        width_css_px: band.width_css_px * scale
      };
    });
    var endpoints = [];
    for (var e = 0; e < geometry.dependency_endpoints.length; e += 1) {
      var ep = geometry.dependency_endpoints[e];
      var from = rowTop[ep.predecessor_uid];
      var to = rowTop[ep.successor_uid];
      if (!from || !to) continue;
      endpoints.push({
        predecessor_uid: ep.predecessor_uid,
        successor_uid: ep.successor_uid,
        kind: ep.kind,
        code: ep.code,
        from_x_css_px: ep.from_x_css_px * scale,
        from_y_css_px: from.top + from.height / 2,
        to_x_css_px: ep.to_x_css_px * scale,
        to_y_css_px: to.top + to.height / 2,
        lag_days: ep.lag_days
      });
    }

    var view = {
      zoom: zoom,
      px_per_day: pxPerDay,
      effective_start_day: geometry.effective_start_day,
      effective_end_day: geometry.effective_end_day,
      span_days: geometry.span_days,
      total_width_css_px: geometry.total_width_css_px * scale,
      total_height_css_px: top,
      rows: rows,
      working_bands: bands,
      dependency_endpoints: endpoints,
      scaled: scale !== 1
    };
    Object.defineProperty(view, "_rowByUid", { value: viewRowByUid, enumerable: false });
    return view;
  }
  function idOf(task) {
    return String(task && task.id != null ? task.id : "");
  }

  function findRow(container, y) {
    for (var i = 0; i < container.rows.length; i += 1) {
      var row = container.rows[i];
      if (y >= row.top_css_px && y < row.top_css_px + row.height_css_px) return row;
    }
    return null;
  }
  function distanceToSegment(x, y, x1, y1, x2, y2) {
    var dx = x2 - x1;
    var dy = y2 - y1;
    var lengthSq = dx * dx + dy * dy;
    var t = lengthSq > 0 ? ((x - x1) * dx + (y - y1) * dy) / lengthSq : 0;
    if (t < 0) t = 0;
    if (t > 1) t = 1;
    var px = x1 + t * dx;
    var py = y1 + t * dy;
    return Math.sqrt((x - px) * (x - px) + (y - py) * (y - py));
  }
  function hitTest(container, x, y, scroll) {
    if (!container || !finite(x) || !finite(y)) return null;
    scroll = scroll || {};
    var left = nonNegative(scroll.left) ? scroll.left : (nonNegative(scroll.scrollLeft) ? scroll.scrollLeft : 0);
    var top = nonNegative(scroll.top) ? scroll.top : (nonNegative(scroll.scrollTop) ? scroll.scrollTop : 0);
    var cx = x + left;
    var cy = y + top;
    if (cx < 0 || cy < 0 || cx > container.total_width_css_px ||
        cy >= container.total_height_css_px) return null;
    var row = findRow(container, cy);
    var rowByUid = container._rowByUid || container._rowUids;
    if (row) {
      if (row.milestone && row.milestone.visible) {
        var half = Math.max(row.milestone.size_css_px / 2, 4);
        if (Math.abs(cx - row.milestone.x_css_px) <= half) {
          return {
            kind: "milestone", uid: row.uid, task_id: row.task_id || null,
            day: row.milestone.day, critical: row.milestone.critical
          };
        }
      }
      if (row.bar && cx >= row.bar.x_css_px && cx <= row.bar.x_css_px + row.bar.width_css_px) {
        return {
          kind: "bar", uid: row.uid, task_id: row.task_id || null,
          start_day: row.bar.start_day, end_day: row.bar.end_day,
          critical: row.bar.critical
        };
      }
      if (row.baseline_bar && cx >= row.baseline_bar.x_css_px &&
          cx <= row.baseline_bar.x_css_px + row.baseline_bar.width_css_px &&
          cy >= row.top_css_px + row.height_css_px * 0.55) {
        return {
          kind: "baseline", uid: row.uid, task_id: row.task_id || null,
          start_day: row.baseline_bar.start_day, end_day: row.baseline_bar.end_day
        };
      }
    }
    for (var d = 0; d < (container.dependency_endpoints || []).length; d += 1) {
      var ep = container.dependency_endpoints[d];
      if (distanceToSegment(cx, cy, ep.from_x_css_px, ep.from_y_css_px,
          ep.to_x_css_px, ep.to_y_css_px) <= 6) {
        return {
          kind: "dependency", predecessor_uid: ep.predecessor_uid,
          successor_uid: ep.successor_uid, code: ep.code, lag_days: ep.lag_days
        };
      }
    }
    if (!row) return null;
    return { kind: "row", uid: row.uid, task_id: row.task_id || null, depth: row.depth };
  }

  function visibleWindow(view, scroll, viewportWidth, viewportHeight) {
    if (!view || !Array.isArray(view.rows)) return null;
    scroll = scroll || {};
    var left = nonNegative(scroll.left) ? scroll.left : (nonNegative(scroll.scrollLeft) ? scroll.scrollLeft : 0);
    var top = nonNegative(scroll.top) ? scroll.top : (nonNegative(scroll.scrollTop) ? scroll.scrollTop : 0);
    var width = positive(viewportWidth) ? viewportWidth : view.total_width_css_px;
    var height = positive(viewportHeight) ? viewportHeight : view.total_height_css_px;
    var firstRow = -1;
    var lastRow = -1;
    var rowUids = [];
    for (var i = 0; i < view.rows.length; i += 1) {
      var row = view.rows[i];
      if (row.top_css_px + row.height_css_px > top && row.top_css_px < top + height) {
        if (firstRow < 0) firstRow = i;
        lastRow = i;
        rowUids.push(row.uid);
      }
    }
    var startDay = view.effective_start_day + Math.floor(left / view.px_per_day);
    var endDay = view.effective_start_day + Math.ceil((left + width) / view.px_per_day) - 1;
    if (startDay < view.effective_start_day) startDay = view.effective_start_day;
    if (endDay > view.effective_end_day) endDay = view.effective_end_day;
    if (endDay < startDay) endDay = startDay;
    return {
      firstRow: firstRow, lastRow: lastRow, rowUids: rowUids,
      startDay: startDay, endDay: endDay
    };
  }

  function tasksSignature(tasks) {
    if (!Array.isArray(tasks)) return "";
    var parts = [];
    for (var i = 0; i < tasks.length; i += 1) {
      var t = tasks[i] || {};
      parts.push([
        t.id, t.name, t.start_date || t.startDate, t.end_date || t.endDate,
        t.parent_id || t.parentId, t.outline_level != null ? t.outline_level : t.outlineLevel,
        t.is_milestone || t.isMilestone, t.is_summary || t.isSummary,
        t.is_critical || t.isCritical, t.percent_complete != null ? t.percent_complete : t.percentComplete,
        taskDate(t, ["constraint_type", "constraintType"]), taskDate(t, ["constraint_date", "constraintDate"]),
        t.source_uid != null ? t.source_uid : (t.meta && t.meta.source_uid)
      ].join("|"));
    }
    return parts.join("~");
  }

  var normalizer = root.ProjectGanttGeometryNormalize;
  var api = {
    MAX_ROWS: normalizer ? normalizer.MAX_ROWS : 200,
    MAX_DAYS: normalizer ? normalizer.MAX_DAYS : 400,
    MAX_BANDS: normalizer ? normalizer.MAX_BANDS : 400,
    MAX_DEPENDENCIES: normalizer ? normalizer.MAX_DEPENDENCIES : 4000,
    PX_PER_DAY: PX_PER_DAY,
    normalize: normalizer ? normalizer.normalize : function () { return null; },
    taskUids: taskUids,
    tasksSignature: tasksSignature,
    buildView: buildView,
    hitTest: hitTest,
    visibleWindow: visibleWindow
  };
  root.ProjectGanttGeometry = api;
})(typeof window !== "undefined" ? window : globalThis);
