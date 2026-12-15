"use strict";

/*
 * #3745 — project scheduling arithmetic shared by the Gantt renderer and its
 * offline tests. Every date is an integer civil day (UTC midnight / 86400000)
 * so a working calendar can skip weekends and holidays without DST drift.
 *
 * Link types follow MS Project: FS, SS, FF, SF. Lag is signed and measured in
 * working days. Durations are inclusive working days (a 3-day task starting
 * Monday finishes Wednesday).
 */
(function (root) {
  var TYPE_CODES = {
    finish_to_start: "FS",
    start_to_start: "SS",
    finish_to_finish: "FF",
    start_to_finish: "SF",
  };

  var ENDPOINTS = {
    FS: { from: "finish", to: "start" },
    SS: { from: "start", to: "start" },
    FF: { from: "finish", to: "finish" },
    SF: { from: "start", to: "finish" },
  };

  var calendarApi = (typeof window !== "undefined" && window.GBProjectCalendar) ||
    (typeof globalThis !== "undefined" ? globalThis.GBProjectCalendar : null);
  if (!calendarApi && typeof module !== "undefined" && module.exports) {
    calendarApi = require("./project-schedule-calendar.js");
  }
  var dayNumber = calendarApi.dayNumber;
  var dateFromDay = calendarApi.dateFromDay;
  var createCalendar = calendarApi.createCalendar;


  function normalizeType(value) {
    var key = String(value == null ? "" : value).trim().toLowerCase().replace(/[\s-]+/g, "_");
    if (Object.prototype.hasOwnProperty.call(TYPE_CODES, key)) return key;
    if (key === "fs" || key === "finishstart") return "finish_to_start";
    if (key === "ss" || key === "startstart") return "start_to_start";
    if (key === "ff" || key === "finishfinish") return "finish_to_finish";
    if (key === "sf" || key === "startfinish") return "start_to_finish";
    return "finish_to_start";
  }

  function linkEndpoints(type) {
    return ENDPOINTS[TYPE_CODES[normalizeType(type)]];
  }

  function signedLag(value) {
    var lag = Number(value);
    if (!isFinite(lag) || lag === 0) return "0";
    return lag > 0 ? "+" + lag : String(lag);
  }

  function dependencyList(task) {
    var deps = task && task.dependencies;
    if (!Array.isArray(deps)) return [];
    var out = [];
    deps.forEach(function (dep) {
      if (dep == null) return;
      if (typeof dep === "string" || typeof dep === "number") {
        out.push({ predecessor_id: String(dep), dependency_type: "finish_to_start", lag_days: 0 });
        return;
      }
      var predId = dep.predecessor_id != null ? dep.predecessor_id : dep.predecessorId;
      if (predId == null) return;
      out.push({
        predecessor_id: String(predId),
        dependency_type: normalizeType(dep.dependency_type || dep.dependencyType),
        lag_days: Math.round(Number(dep.lag_days != null ? dep.lag_days : dep.lagDays) || 0),
      });
    });
    return out;
  }

  function taskId(task) {
    return String(task && task.id != null ? task.id : "");
  }
  function taskStart(task) {
    return task && (task.start_date || task.startDate);
  }
  function taskEnd(task) {
    return task && (task.end_date || task.endDate);
  }
  function isMilestone(task) {
    if (!task) return false;
    if (task.is_milestone || task.isMilestone) return true;
    return String(task.task_type || task.taskType || "").toLowerCase() === "milestone";
  }
  function durationOf(task) {
    var value = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
    if (!isFinite(value) || value <= 0) {
      var start = dayNumber(taskStart(task));
      var end = dayNumber(taskEnd(task));
      value = (!isNaN(start) && !isNaN(end) && end >= start) ? end - start + 1 : 1;
    }
    if (isMilestone(task)) value = 1;
    return Math.max(1, Math.round(value));
  }

  /* #3745 — a task from Jan 5 through Jan 7 is three days, not two. Task
   * entry, the table and the Gantt all use this inclusive count. */
  function inclusiveDurationDays(startValue, endValue) {
    var start = dayNumber(startValue);
    var end = dayNumber(endValue);
    if (isNaN(start) || isNaN(end) || end < start) return 1;
    return end - start + 1;
  }

  /* Read-only inclusive duration for display: the stored duration is already
   * inclusive, otherwise fall back to the stored date span. `null` means the
   * task carries neither. */
  function taskDurationDays(task) {
    if (!task) return null;
    if (isMilestone(task)) return 1;
    var value = Number(task.duration_days != null ? task.duration_days : task.durationDays);
    if (isFinite(value) && value > 0) return Math.max(1, Math.round(value));
    var start = dayNumber(taskStart(task));
    var end = dayNumber(taskEnd(task));
    if (!isNaN(start) && !isNaN(end) && end >= start) return end - start + 1;
    return null;
  }

  /*
   * Forward pass (early dates), backward pass (late dates), total/free float
   * and the critical set. Stored task dates are "start no earlier than"
   * constraints; dependency dates and the calendar can push them later.
   */
  function schedule(tasks, options) {
    var list = Array.isArray(tasks) ? tasks : [];
    var opts = options || {};
    var calendar = opts.calendar && typeof opts.calendar.isWorking === "function"
      ? opts.calendar
      : createCalendar(opts);

    var order = [];
    var byId = {};
    list.forEach(function (task) {
      var id = taskId(task);
      if (!id || byId[id]) return;
      byId[id] = task;
      order.push(id);
    });

    var minStored = Infinity;
    order.forEach(function (id) {
      var stored = dayNumber(taskStart(byId[id]));
      if (!isNaN(stored) && stored < minStored) minStored = stored;
    });
    var explicitStart = dayNumber(opts.project_start != null ? opts.project_start : opts.projectStart);
    var originSource = !isNaN(explicitStart) ? explicitStart : minStored;
    if (!isFinite(originSource)) originSource = dayNumber(new Date());
    var origin = calendar.snap(originSource);

    var inDegree = {};
    var incoming = {};
    var outgoing = {};
    order.forEach(function (id) {
      inDegree[id] = 0;
      incoming[id] = [];
      outgoing[id] = [];
    });

    order.forEach(function (succId) {
      dependencyList(byId[succId]).forEach(function (dep) {
        var predId = dep.predecessor_id;
        if (!byId[predId]) return;
        inDegree[succId] += 1;
        incoming[succId].push({ predId: predId, type: dep.dependency_type, lag: dep.lag_days });
        outgoing[predId].push({ succId: succId, type: dep.dependency_type, lag: dep.lag_days });
      });
    });

    var early = {};
    var queue = order.filter(function (id) { return inDegree[id] === 0; });
    var processed = [];
    while (queue.length) {
      var id = queue.shift();
      if (!early[id]) {
        var task = byId[id];
        var duration = durationOf(task);
        var stored = dayNumber(taskStart(task));
        var earlyStart = !isNaN(stored) ? Math.max(origin, calendar.snap(stored)) : origin;
        var earlyFinish = calendar.shift(earlyStart, duration - 1);
        early[id] = {
          earlyStart: earlyStart,
          earlyFinish: earlyFinish,
          duration: duration,
          isMilestone: isMilestone(task),
        };
      }
      processed.push(id);
      outgoing[id].forEach(function (edge) {
        var pred = early[id];
        var succTask = byId[edge.succId];
        var succDuration = durationOf(succTask);
        var needStart;
        if (edge.type === "start_to_start") {
          needStart = calendar.shift(pred.earlyStart, edge.lag);
        } else if (edge.type === "finish_to_finish") {
          needStart = calendar.shift(calendar.shift(pred.earlyFinish, edge.lag), -(succDuration - 1));
        } else if (edge.type === "start_to_finish") {
          needStart = calendar.shift(calendar.shift(pred.earlyStart, edge.lag), -(succDuration - 1));
        } else {
          needStart = calendar.shift(pred.earlyFinish, 1 + edge.lag);
        }
        var storedStart = dayNumber(taskStart(succTask));
        var succStart = !isNaN(storedStart) ? Math.max(origin, calendar.snap(storedStart)) : origin;
        succStart = calendar.snap(Math.max(succStart, needStart));
        var succFinish = calendar.shift(succStart, succDuration - 1);
        if (!early[edge.succId] || succStart > early[edge.succId].earlyStart ||
            (succStart === early[edge.succId].earlyStart && succFinish > early[edge.succId].earlyFinish)) {
          early[edge.succId] = {
            earlyStart: succStart,
            earlyFinish: succFinish,
            duration: succDuration,
            isMilestone: isMilestone(succTask),
          };
        }
        inDegree[edge.succId] -= 1;
        if (inDegree[edge.succId] === 0) queue.push(edge.succId);
      });
    }

    var hasCycle = processed.length !== order.length;
    var cycleIds = order.filter(function (id) { return processed.indexOf(id) === -1; });
    cycleIds.forEach(function (id) {
      var task = byId[id];
      var duration = durationOf(task);
      var stored = dayNumber(taskStart(task));
      var start = !isNaN(stored) ? Math.max(origin, calendar.snap(stored)) : origin;
      early[id] = {
        earlyStart: start,
        earlyFinish: calendar.shift(start, duration - 1),
        duration: duration,
        isMilestone: isMilestone(task),
      };
    });

    var projectStart = Infinity;
    var projectEnd = -Infinity;
    order.forEach(function (id) {
      if (!early[id]) return;
      if (early[id].earlyStart < projectStart) projectStart = early[id].earlyStart;
      if (early[id].earlyFinish > projectEnd) projectEnd = early[id].earlyFinish;
    });
    if (!isFinite(projectStart)) projectStart = origin;
    if (!isFinite(projectEnd)) projectEnd = projectStart;

    var late = {};
    order.forEach(function (id) {
      var task = byId[id];
      var duration = durationOf(task);
      late[id] = {
        lateFinish: projectEnd,
        lateStart: calendar.shift(projectEnd, -(duration - 1)),
      };
    });

    processed.slice().reverse().forEach(function (succId) {
      var succLate = late[succId];
      if (!succLate) return;
      incoming[succId].forEach(function (edge) {
        var predLate = late[edge.predId];
        if (!predLate) return;
        var predDuration = durationOf(byId[edge.predId]);
        var boundFinish;
        if (edge.type === "start_to_start") {
          boundFinish = calendar.shift(
            calendar.shift(succLate.lateStart, -edge.lag), predDuration - 1);
        } else if (edge.type === "finish_to_finish") {
          boundFinish = calendar.shift(succLate.lateFinish, -edge.lag);
        } else if (edge.type === "start_to_finish") {
          boundFinish = calendar.shift(
            calendar.shift(succLate.lateFinish, -edge.lag), predDuration - 1);
        } else {
          boundFinish = calendar.shift(succLate.lateStart, -(1 + edge.lag));
        }
        if (boundFinish < predLate.lateFinish) {
          predLate.lateFinish = boundFinish;
          predLate.lateStart = calendar.shift(boundFinish, -(predDuration - 1));
        } else {
          var candidateStart = calendar.shift(boundFinish, -(predDuration - 1));
          if (candidateStart < predLate.lateStart) predLate.lateStart = candidateStart;
        }
      });
    });

    var result = {};
    order.forEach(function (id) {
      var e = early[id];
      var l = late[id];
      var totalFloat = Math.max(0, calendar.countWorkingDays(e.earlyStart, l.lateStart));
      var freeFloat = totalFloat;
      var edges = outgoing[id] || [];
      if (edges.length) {
        freeFloat = Infinity;
        edges.forEach(function (edge) {
          var succ = early[edge.succId];
          if (!succ) return;
          var allowedFinish;
          if (edge.type === "start_to_start") {
            allowedFinish = calendar.shift(
              calendar.shift(succ.earlyStart, -edge.lag), e.duration - 1);
          } else if (edge.type === "finish_to_finish") {
            allowedFinish = calendar.shift(succ.earlyFinish, -edge.lag);
          } else if (edge.type === "start_to_finish") {
            allowedFinish = calendar.shift(
              calendar.shift(succ.earlyFinish, -edge.lag), e.duration - 1);
          } else {
            allowedFinish = calendar.shift(succ.earlyStart, -(1 + edge.lag));
          }
          var gap = calendar.countWorkingDays(e.earlyFinish + 1, allowedFinish + 1);
          if (gap < freeFloat) freeFloat = gap;
        });
        if (!isFinite(freeFloat)) freeFloat = totalFloat;
      }
      result[id] = {
        id: byId[id].id != null ? byId[id].id : id,
        durationDays: e.duration,
        isMilestone: e.isMilestone,
        earlyStart: e.earlyStart,
        earlyFinish: e.earlyFinish,
        lateStart: l.lateStart,
        lateFinish: l.lateFinish,
        earlyStartDate: dateFromDay(e.earlyStart),
        earlyFinishDate: dateFromDay(e.earlyFinish),
        lateStartDate: dateFromDay(l.lateStart),
        lateFinishDate: dateFromDay(l.lateFinish),
        totalFloatDays: totalFloat,
        freeFloatDays: freeFloat,
        isCritical: cycleIds.indexOf(id) === -1 && totalFloat === 0,
      };
    });

    return {
      tasks: result,
      order: order,
      projectStart: projectStart,
      projectEnd: projectEnd,
      spanDays: projectEnd - projectStart + 1,
      workingDays: calendar.countWorkingDays(projectStart, projectEnd + 1),
      hasCycle: hasCycle,
      cycleIds: cycleIds,
      calendar: calendar,
    };
  }

  function linkGeometry(link, layout) {
    var config = layout || {};
    var type = normalizeType(link && (link.dependency_type || link.dependencyType || link.type));
    var endpoints = linkEndpoints(type);
    var pxPerDay = Number(config.pxPerDay) || 1;
    var rangeStart = Number(config.rangeStart) || 0;
    var rowHeight = Number(config.rowHeight) || 36;
    var pred = (link && link.pred) || {};
    var succ = (link && link.succ) || {};

    function dayOf(value, explicit) {
      var day = dayNumber(value);
      if (isNaN(day)) day = dayNumber(explicit);
      return isNaN(day) ? rangeStart : day;
    }
    function endOf(task) {
      var end = dayNumber(taskEnd(task));
      if (!isNaN(end)) return end;
      var start = dayNumber(taskStart(task));
      var duration = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
      if (!isNaN(start) && isFinite(duration) && duration > 0) {
        return start + Math.round(duration) - 1;
      }
      return NaN;
    }
    function xFor(endpoint, startValue, endValue, explicitStart, explicitEnd) {
      var startDay = dayOf(startValue, explicitStart);
      var endDay = dayOf(endValue, explicitEnd);
      if (endDay < startDay) endDay = startDay;
      return endpoint === "start"
        ? (startDay - rangeStart) * pxPerDay
        : (endDay - rangeStart + 1) * pxPerDay;
    }

    var predIndex = Number(config.predIndex) || 0;
    var succIndex = Number(config.succIndex) || 0;
    var lag = Math.round(Number(link && (link.lag_days != null ? link.lag_days : link.lagDays)) || 0);
    var code = TYPE_CODES[type];
    return {
      type: type,
      code: code,
      from: endpoints.from,
      to: endpoints.to,
      lag: lag,
      label: code + (lag === 0 ? "" : " " + signedLag(lag)),
      x1: xFor(endpoints.from, taskStart(pred), endOf(pred), config.predStart, config.predEnd),
      y1: predIndex * rowHeight + rowHeight / 2,
      x2: xFor(endpoints.to, taskStart(succ), endOf(succ), config.succStart, config.succEnd),
      y2: succIndex * rowHeight + rowHeight / 2,
    };
  }

  var api = {
    TYPE_CODES: TYPE_CODES,
    ENDPOINTS: ENDPOINTS,
    dayNumber: dayNumber,
    dateFromDay: dateFromDay,
    normalizeType: normalizeType,
    linkEndpoints: linkEndpoints,
    signedLag: signedLag,
    dependencyList: dependencyList,
    createCalendar: createCalendar,
    durationOf: durationOf,
    inclusiveDurationDays: inclusiveDurationDays,
    taskDurationDays: taskDurationDays,
    schedule: schedule,
    linkGeometry: linkGeometry,
  };

  root.GBProjectSchedule = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
