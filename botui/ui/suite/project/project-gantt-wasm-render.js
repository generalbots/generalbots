"use strict";

/*
 * #4828 — production bridge from Project timeline geometry to the bounded
 * Gantt WASM render worker. Builds a GBGR1 schedule snapshot and view request
 * from validated timeline tasks/geometry, then converts the decoded geometry
 * back through the same normalizer used by the native timeline renderer.
 */
(function (root) {
  function api() {
    return root.ProjectGanttGeometry || null;
  }
  function numberOr(value, fallback) {
    var number = Number(value);
    return isFinite(number) ? number : fallback;
  }
  function wasmConstraint(task, geometryApi) {
    var raw = task && (task.constraint_type != null ? task.constraint_type : task.constraintType);
    if (raw === undefined || raw === null || raw === "") return "none";
    var kind = String(raw);
    if (kind === "as_soon_as_possible") return kind;
    if (kind === "must_start_on") {
      var date = task.constraint_date != null ? task.constraint_date : task.constraintDate;
      var day = geometryApi.dateToGanttDay(date);
      if (day !== null && day !== undefined && isFinite(day)) return "must_start_on:" + day;
    }
    return "none";
  }

  function scheduleFor(tasks, geometry) {
    var geometryApi = api();
    if (!geometryApi || !geometry) return null;
    var uids = geometryApi.taskUids(tasks);
    if (!uids) return null;
    var byId = Object.create(null);
    tasks.forEach(function (task) { byId[String(task && task.id)] = task; });
    var list = [];
    for (var i = 0; i < geometry.rows.length; i += 1) {
      var row = geometry.rows[i];
      var taskId = uids.byUid[row.uid];
      var task = taskId != null ? byId[String(taskId)] : null;
      if (!task) return null;
      var startDay = null;
      var endDay = null;
      if (row.bar) {
        startDay = row.bar.start_day;
        endDay = row.bar.end_day;
      } else if (row.milestone) {
        startDay = row.milestone.day;
        endDay = row.milestone.day;
      } else {
        return null;
      }
      var actualStart = geometryApi.dateToGanttDay(
        task.actual_start_date || task.actualStartDate);
      var actualEnd = geometryApi.dateToGanttDay(
        task.actual_end_date || task.actualEndDate);
      list.push({
        uid: row.uid,
        name: row.name != null ? row.name : (task.name || ""),
        start_day: startDay,
        end_day: endDay,
        is_milestone: !!row.milestone,
        is_critical: !!(row.bar ? row.bar.critical
          : (row.milestone && row.milestone.critical)),
        baseline: row.baseline_bar ? {
          start_day: row.baseline_bar.start_day,
          end_day: row.baseline_bar.end_day
        } : null,
        actual_start_day: actualStart == null ? null : actualStart,
        actual_end_day: actualEnd == null ? null : actualEnd,
        parent_uid: null,
        depth: row.depth == null ? 0 : row.depth,
        constraint: wasmConstraint(task, geometryApi)
      });
    }
    var deps = geometry.dependency_endpoints.map(function (ep) {
      return {
        predecessor_uid: ep.predecessor_uid,
        successor_uid: ep.successor_uid,
        kind: ep.kind,
        lag_days: ep.lag_days == null ? 0 : ep.lag_days
      };
    });
    var core = root.ProjectGanttScheduleCore;
    var calendar = core && typeof core.ganttCalendar === "function"
      ? core.ganttCalendar()
      : { working_weekdays: [true, true, true, true, true, false, false], holidays: [] };
    return {
      schedule: { tasks: list, dependencies: deps, calendar: calendar },
      rowHeight: geometry.rows.length && geometry.rows[0].height_css_px
        ? geometry.rows[0].height_css_px : numberOr(root.GANTT_ROW_HEIGHT, 36)
    };
  }

  function viewFor(zoomName, geometry, rowHeight, rowCount) {
    var span = geometry.effective_end_day - geometry.effective_start_day + 1;
    var rows = Math.max(1, Math.min(200, rowCount));
    return {
      visible_start_day: geometry.effective_start_day,
      visible_end_day: geometry.effective_end_day,
      zoom: zoomName,
      row_height_css_px: rowHeight,
      first_visible_row: 0,
      visible_rows: rows,
      collapsed_uids: [],
      date_margin_days: 0,
      row_margin: 0,
      max_days: Math.max(120, Math.min(400, Math.max(1, span))),
      max_rows: Math.min(200, Math.max(80, rows))
    };
  }

  function milliToCss(value) {
    return numberOr(value, 0) / 1000;
  }

  function decodedBar(bar) {
    if (!bar) return null;
    return {
      start_day: bar.start_day,
      end_day: bar.end_day,
      x_css_px: milliToCss(bar.x_milli_css_px),
      width_css_px: milliToCss(bar.width_milli_css_px),
      critical: !!bar.critical,
      fill: bar.fill
    };
  }

  function decodedMilestone(marker) {
    if (!marker) return null;
    return {
      day: marker.day,
      x_css_px: milliToCss(marker.x_milli_css_px),
      size_css_px: milliToCss(marker.size_milli_css_px),
      visible: !!marker.visible,
      critical: !!marker.critical,
      fill: marker.fill
    };
  }

  function decodedGeometry(decoded) {
    return {
      zoom: decoded.zoom,
      px_per_day: milliToCss(decoded.px_per_day_milli),
      effective_start_day: decoded.effective_start_day,
      effective_end_day: decoded.effective_end_day,
      rendered_days: decoded.rendered_days,
      rendered_rows: decoded.rendered_rows,
      rows: (decoded.rows || []).map(function (row) {
        return {
          uid: row.uid,
          name: row.name,
          depth: row.depth,
          top_css_px: milliToCss(row.top_milli_css_px),
          height_css_px: milliToCss(row.height_milli_css_px),
          bar: decodedBar(row.bar),
          baseline_bar: decodedBar(row.baseline_bar),
          milestone: decodedMilestone(row.milestone),
          accessible_label: row.accessible_label
        };
      }),
      working_bands: (decoded.working_bands || []).map(function (band) {
        return {
          start_day: band.start_day,
          end_day: band.end_day,
          working: !!band.working,
          holiday: !!band.holiday,
          x_css_px: milliToCss(band.x_milli_css_px),
          width_css_px: milliToCss(band.width_milli_css_px)
        };
      }),
      dependency_endpoints: (decoded.dependency_endpoints || []).map(function (ep) {
        return {
          predecessor_uid: ep.predecessor_uid,
          successor_uid: ep.successor_uid,
          kind: ep.kind,
          code: ep.code,
          from_x_css_px: milliToCss(ep.from_x_milli_css_px),
          from_y_css_px: milliToCss(ep.from_y_milli_css_px),
          to_x_css_px: milliToCss(ep.to_x_milli_css_px),
          to_y_css_px: milliToCss(ep.to_y_milli_css_px),
          lag_days: ep.lag_days
        };
      })
    };
  }

  function request(tasks, geometry, zoomName, options) {
    var core = root.ProjectGanttScheduleCore;
    var geometryApi = api();
    if (!root.ProjectGanttWasmClient || !core ||
        typeof core.renderWithEngine !== "function" || !geometryApi || !geometry) {
      return Promise.resolve(null);
    }
    var prepared = scheduleFor(tasks, geometry);
    if (!prepared || !prepared.schedule.tasks.length) return Promise.resolve(null);
    var viewRequest = viewFor(zoomName, geometry, prepared.rowHeight,
      prepared.schedule.tasks.length);
    options = options || {};
    return Promise.resolve().then(function () {
      return core.renderWithEngine(prepared.schedule, viewRequest);
    }).then(function (decoded) {
      var normalized = geometryApi.normalize(decodedGeometry(decoded));
      if (!normalized) return null;
      var view = geometryApi.buildView(normalized, tasks, {
        zoom: zoomName,
        pxPerDay: geometryApi.PX_PER_DAY[zoomName],
        visibleTaskIds: options.visibleTaskIds
      });
      return view && view.rows.length ? view : null;
    }).catch(function () {
      return null;
    });
  }

  root.ProjectGanttWasmRender = {
    scheduleFor: scheduleFor,
    viewFor: viewFor,
    decodedGeometry: decodedGeometry,
    request: request
  };
})(typeof window !== "undefined" ? window : globalThis);
