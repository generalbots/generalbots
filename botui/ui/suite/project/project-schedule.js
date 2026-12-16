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
  var taskMeta = calendarApi.taskMeta;
  var taskMode = calendarApi.taskMode;
  var constraintType = calendarApi.constraintType;
  var constraintDate = calendarApi.constraintDate;
  var deadlineOf = calendarApi.deadlineOf;
  function isManualMode(task) { return taskMode(task) === "manual"; }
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
  /* #4268 — inclusive work-day span: a zero-duration milestone occupies no
   * working day, while a milestone with an explicit positive duration keeps
   * it. Rendering keeps its own minimum diamond width. */
  function finishOffset(duration) {
    return Math.max(0, Math.round(Number(duration) || 0) - 1);
  }
  function fsStartOffset(successorDuration) {
    return successorDuration > 0 ? 1 : 0;
  }
  function durationOf(task) {
    var value = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
    if (isFinite(value) && value > 0) return Math.max(1, Math.round(value));
    if (isMilestone(task)) return 0;
    var start = dayNumber(taskStart(task));
    var end = dayNumber(taskEnd(task));
    if (!isNaN(start) && !isNaN(end) && end >= start) return end - start + 1;
    return 1;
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
    var value = Number(task.duration_days != null ? task.duration_days : task.durationDays);
    if (isFinite(value) && value > 0) return Math.max(1, Math.round(value));
    if (isMilestone(task)) return 0;
    var start = dayNumber(taskStart(task));
    var end = dayNumber(taskEnd(task));
    if (!isNaN(start) && !isNaN(end) && end >= start) return end - start + 1;
    return null;
  }

  function signedGap(calendar, from, to) {
    if (from === to) return 0;
    return to > from ? calendar.countWorkingDays(from, to) : -calendar.countWorkingDays(to, from);
  }
  function snapUnlessFixed(calendar, day, fixed) {
    return fixed ? day : calendar.snap(day);
  }

  /*
   * Forward pass (early dates), backward pass (late dates), signed total/free
   * float, constraints, deadlines and the critical set. Auto ASAP tasks are
   * driven by the project start, calendars and links; only an explicit
   * constraint (SNET/SNLT/FNET/FNLT/MSO/MFO) or manual mode pins a date.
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

    var conflicts = [];
    function addConflict(task, code, detail, required, limit) {
      var row = {
        task_id: taskId(task),
        task_name: task && (task.name || task.title) || taskId(task),
        code: code,
        detail: detail,
        required_date: required != null ? dateFromDay(required) : null,
        limit_date: limit != null ? dateFromDay(limit) : null,
      };
      conflicts.push(row);
      return row;
    }

    function initialEarly(task) {
      var duration = durationOf(task);
      var stored = dayNumber(taskStart(task));
      var mode = taskMode(task);
      var kind = constraintType(task);
      var cDate = constraintDate(task);
      var fixed = mode === "manual" || kind === "must_start_on" || kind === "must_finish_on";
      var start;
      if (mode === "manual") {
        start = !isNaN(stored) ? stored : origin;
      } else if (kind === "must_start_on" && !isNaN(cDate)) {
        start = cDate;
      } else if (kind === "must_finish_on" && !isNaN(cDate)) {
        start = calendar.shift(cDate, -finishOffset(duration));
      } else if (kind === "start_no_earlier_than" && !isNaN(cDate)) {
        start = Math.max(origin, cDate);
      } else if (kind === "finish_no_earlier_than" && !isNaN(cDate)) {
        start = Math.max(origin, calendar.shift(cDate, -finishOffset(duration)));
      } else {
        start = origin;
      }
      start = snapUnlessFixed(calendar, start, fixed);
      var finish = calendar.shift(start, finishOffset(duration));
      if (!fixed && taskMode(task) !== "manual") {
        if ((kind === "start_no_later_than" || kind === "must_start_on") && !isNaN(cDate) &&
            start > cDate) {
          addConflict(task, "START_NO_LATER_CONFLICT", "Start exceeds latest start constraint", start, cDate);
        }
        if ((kind === "finish_no_later_than" || kind === "must_finish_on") && !isNaN(cDate) &&
            finish > cDate) {
          addConflict(task, "FINISH_NO_LATER_CONFLICT", "Finish exceeds latest finish constraint", finish, cDate);
        }
      }
      var deadline = deadlineOf(task);
      if (!isNaN(deadline) && finish > deadline) {
        addConflict(task, "DEADLINE_MISSED", "Task finishes after its deadline", finish, deadline);
      }
      return {
        earlyStart: start, earlyFinish: finish, duration: duration,
        isMilestone: isMilestone(task), fixed: fixed,
      };
    }

    function applyEdge(succTask, base, needStart) {
      if (isManualMode(succTask)) return base;
      var kind = constraintType(succTask);
      var fixed = kind === "must_start_on" || kind === "must_finish_on";
      if (fixed) {
        if (needStart > base.earlyStart) {
          addConflict(succTask, "CONSTRAINT_CONFLICT",
            "Dependency requires a later date than the fixed task constraint",
            needStart, base.earlyStart);
        }
        return base;
      }
      var start = snapUnlessFixed(calendar, Math.max(base.earlyStart, needStart), false);
      return {
        earlyStart: start,
        earlyFinish: calendar.shift(start, finishOffset(base.duration)),
        duration: base.duration,
        isMilestone: base.isMilestone,
        fixed: false,
      };
    }

    var early = {};
    var queue = order.filter(function (id) { return inDegree[id] === 0; });
    var processed = [];
    while (queue.length) {
      var id = queue.shift();
      if (!early[id]) early[id] = initialEarly(byId[id]);
      processed.push(id);
      outgoing[id].forEach(function (edge) {
        var pred = early[id];
        var succTask = byId[edge.succId];
        var succDuration = durationOf(succTask);
        var needStart;
        if (edge.type === "start_to_start") {
          needStart = calendar.shift(pred.earlyStart, edge.lag);
        } else if (edge.type === "finish_to_finish") {
          needStart = calendar.shift(calendar.shift(pred.earlyFinish, edge.lag), -finishOffset(succDuration));
        } else if (edge.type === "start_to_finish") {
          needStart = calendar.shift(calendar.shift(pred.earlyStart, edge.lag), -finishOffset(succDuration));
        } else {
          needStart = calendar.shift(pred.earlyFinish, fsStartOffset(succDuration) + edge.lag);
        }
        var candidate = early[edge.succId]
          ? applyEdge(succTask, early[edge.succId], needStart)
          : applyEdge(succTask, initialEarly(succTask), needStart);
        if (!early[edge.succId] || candidate.earlyStart > early[edge.succId].earlyStart ||
            (candidate.earlyStart === early[edge.succId].earlyStart &&
             candidate.earlyFinish > early[edge.succId].earlyFinish)) {
          early[edge.succId] = candidate;
        }
        inDegree[edge.succId] -= 1;
        if (inDegree[edge.succId] === 0) queue.push(edge.succId);
      });
    }

    var hasCycle = processed.length !== order.length;
    var cycleIds = order.filter(function (id) { return processed.indexOf(id) === -1; });
    cycleIds.forEach(function (id) {
      var task = byId[id];
      addConflict(task, "DEPENDENCY_CYCLE", "Task is part of a dependency cycle", null, null);
      early[id] = initialEarly(task);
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
      var bound = projectEnd;
      var kind = constraintType(task);
      if (!isManualMode(task)) {
        var cDate = constraintDate(task);
        if (!isNaN(cDate)) {
          if (kind === "finish_no_later_than" || kind === "must_finish_on") {
            bound = Math.min(bound, cDate);
          } else if (kind === "start_no_later_than" || kind === "must_start_on") {
            bound = Math.min(bound, calendar.shift(cDate, finishOffset(duration)));
          }
        }
        var deadline = deadlineOf(task);
        if (!isNaN(deadline)) bound = Math.min(bound, deadline);
      }
      late[id] = {
        lateFinish: bound,
        lateStart: calendar.shift(bound, -finishOffset(duration)),
      };
    });

    processed.slice().reverse().forEach(function (succId) {
      var succLate = late[succId];
      if (!succLate) return;
      var succDuration = durationOf(byId[succId]);
      incoming[succId].forEach(function (edge) {
        var predLate = late[edge.predId];
        if (!predLate) return;
        var predDuration = durationOf(byId[edge.predId]);
        var predSpan = finishOffset(predDuration);
        var boundFinish;
        if (edge.type === "start_to_start") {
          boundFinish = calendar.shift(
            calendar.shift(succLate.lateStart, -edge.lag), predSpan);
        } else if (edge.type === "finish_to_finish") {
          boundFinish = calendar.shift(succLate.lateFinish, -edge.lag);
        } else if (edge.type === "start_to_finish") {
          boundFinish = calendar.shift(
            calendar.shift(succLate.lateFinish, -edge.lag), predSpan);
        } else {
          boundFinish = calendar.shift(
            succLate.lateStart, -(fsStartOffset(succDuration) + edge.lag));
        }
        if (boundFinish < predLate.lateFinish) {
          predLate.lateFinish = boundFinish;
          predLate.lateStart = calendar.shift(boundFinish, -predSpan);
        } else {
          var candidateStart = calendar.shift(boundFinish, -predSpan);
          if (candidateStart < predLate.lateStart) predLate.lateStart = candidateStart;
        }
      });
    });

    /* ALAP work is placed at its late start when that does not move successors. */
    order.forEach(function (id) {
      if (isManualMode(byId[id]) || constraintType(byId[id]) !== "as_late_as_possible") return;
      var e = early[id];
      var l = late[id];
      if (!e || !l || isNaN(l.lateStart)) return;
      if (l.lateStart > e.earlyStart) {
        early[id] = {
          earlyStart: l.lateStart,
          earlyFinish: l.lateFinish,
          duration: e.duration,
          isMilestone: e.isMilestone,
          fixed: false,
        };
      }
    });

    var result = {};
    order.forEach(function (id) {
      var e = early[id];
      var l = late[id];
      var totalFloat = signedGap(calendar, e.earlyStart, l.lateStart);
      var freeFloat = totalFloat;
      var edges = outgoing[id] || [];
      if (edges.length) {
        freeFloat = Infinity;
        edges.forEach(function (edge) {
          var succ = early[edge.succId];
          if (!succ) return;
          var allowedFinish;
          var predSpan = finishOffset(e.duration);
          if (edge.type === "start_to_start") {
            allowedFinish = calendar.shift(
              calendar.shift(succ.earlyStart, -edge.lag), predSpan);
          } else if (edge.type === "finish_to_finish") {
            allowedFinish = calendar.shift(succ.earlyFinish, -edge.lag);
          } else if (edge.type === "start_to_finish") {
            allowedFinish = calendar.shift(
              calendar.shift(succ.earlyFinish, -edge.lag), predSpan);
          } else {
            allowedFinish = calendar.shift(
              succ.earlyStart, -(fsStartOffset(succ.duration) + edge.lag));
          }
          var gap = signedGap(calendar, e.earlyFinish + 1, allowedFinish + 1);
          if (gap < freeFloat) freeFloat = gap;
        });
        if (!isFinite(freeFloat)) freeFloat = totalFloat;
      }
      var mine = conflicts.filter(function (row) { return row.task_id === id; });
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
        isCritical: cycleIds.indexOf(id) === -1 && totalFloat <= 0,
        negativeFloat: totalFloat < 0,
        taskMode: taskMode(byId[id]),
        constraintType: constraintType(byId[id]),
        conflict: mine.length > 0,
        conflicts: mine,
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
      conflicts: conflicts,
      calendar: calendar,
    };
  }

  function workingDurationDays(startValue, endValue, options) {
    var cal = options && options.calendar && typeof options.calendar.isWorking === "function"
      ? options.calendar : createCalendar(options || {});
    return cal.workingDurationDays(startValue, endValue);
  }
  function endDateForWorkingDays(startValue, durationDays, options) {
    var cal = options && options.calendar && typeof options.calendar.isWorking === "function"
      ? options.calendar : createCalendar(options || {});
    var start = dayNumber(startValue);
    if (isNaN(start)) return startValue;
    return dateFromDay(cal.shift(cal.snap(start), Math.max(1, Math.round(durationDays)) - 1));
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
    workingDurationDays: workingDurationDays,
    endDateForWorkingDays: endDateForWorkingDays,
    schedule: schedule,
    linkGeometry: calendarApi.linkGeometry,
  };

  root.GBProjectSchedule = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
