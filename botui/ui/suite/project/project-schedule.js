"use strict";

/*
 * #3745/#4276 — project scheduling arithmetic shared by the Gantt renderer,
 * status panel, task sheet and offline tests. Dates are integer civil days so
 * a working calendar can skip weekends, holidays and exceptions without DST
 * drift. Link types follow MS Project: FS, SS, FF, SF; lag is signed working
 * days. Durations are inclusive working days.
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
  var taskMeta = calendarApi.taskMeta;
  var taskMode = calendarApi.taskMode;
  var constraintType = calendarApi.constraintType;
  var constraintDate = calendarApi.constraintDate;
  var deadlineOf = calendarApi.deadlineOf;

  function tr(key, fallback, params) {
    if (root && typeof root.gbT === "function") {
      return root.gbT(key, fallback, params);
    }
    return String(fallback).replace(/\{(\w+)\}/g, function (match, name) {
      return params && params[name] != null ? params[name] : match;
    });
  }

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
  function isManualMode(task) { return taskMode(task) === "manual"; }
  function taskStart(task) { return task && (task.start_date || task.startDate); }
  function taskEnd(task) { return task && (task.end_date || task.endDate); }
  function parseLocalDateTime(value) {
    if (value == null || value === "") return null;
    var text = String(value);
    var match = text.match(/^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2}))?)?/);
    if (!match) return null;
    var day = dayNumber(match[1] + "-" + match[2] + "-" + match[3]);
    if (isNaN(day)) return null;
    var minute = match[4] != null ? Number(match[4]) * 60 + Number(match[5] || 0) : 0;
    return { day: day, minute: minute };
  }
  function taskStartAt(task) {
    var value = taskMeta(task, "start_datetime", "startDatetime");
    var parsed = parseLocalDateTime(value);
    if (!parsed) {
      var startDay = dayNumber(taskStart(task));
      if (isNaN(startDay)) return null;
      parsed = { day: startDay, minute: 0 };
    }
    return parsed;
  }
  function taskFinishAt(task) {
    return parseLocalDateTime(taskMeta(task, "end_datetime", "endDatetime"));
  }
  function taskElapsed(task) {
    var value = taskMeta(task, "elapsed_duration", "elapsedDuration");
    return value === true || value === 1 || value === "true";
  }
  function taskWorkingMinutes(task, hoursPerDay) {
    var value = taskMeta(task, "duration_working_minutes", "durationWorkingMinutes");
    if (value != null && isFinite(Number(value)) && Number(value) >= 0) return Math.round(Number(value));
    var days = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
    if (!isFinite(days) || days <= 0) return isMilestone(task) ? 0 : null;
    return Math.round(days * (Number(hoursPerDay) || 8) * 60);
  }
  function clockTime(minute) {
    var value = ((Math.round(Number(minute) || 0) % 1440) + 1440) % 1440;
    var h = Math.floor(value / 60);
    var m = value % 60;
    return (h < 10 ? "0" : "") + h + ":" + (m < 10 ? "0" : "") + m + ":00";
  }
  function isMilestone(task) {
    if (!task) return false;
    if (task.is_milestone || task.isMilestone) return true;
    return String(task.task_type || task.taskType || "").toLowerCase() === "milestone";
  }
  function taskPercent(task) {
    return Math.max(0, Math.min(100, Number(task && (task.percent_complete != null ? task.percent_complete : task.percentComplete)) || 0));
  }
  function isCompleted(task) {
    if (!task) return false;
    var status = String(task.status || "").toLowerCase();
    return taskPercent(task) >= 100 || status === "completed" || status === "done" || task.actual_finish != null || task.actualFinish != null;
  }
  function hasStarted(task) {
    var status = String(task && task.status || "").toLowerCase();
    return taskPercent(task) > 0 || status === "in_progress" || status === "in progress" ||
      (task && (task.actual_start != null || task.actualStart != null));
  }
  function isManualOrCompleted(task) {
    return isManualMode(task) || isCompleted(task);
  }
  function dayOfTaskStart(task) {
    return dayNumber(taskStart(task));
  }
  function dayOfTaskEnd(task) { return dayNumber(taskEnd(task)); }

  /* #4268 — inclusive work-day span: a zero-duration milestone occupies no
   * working day, while a milestone with an explicit positive duration keeps it. */
  function finishOffset(duration) {
    return Math.max(0, Math.round(Number(duration) || 0) - 1);
  }
  function fsStartOffset(successorDuration) {
    var duration = successorDuration;
    return duration > 0 ? 1 : 0;
  }
  function durationOf(task) {
    var value = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
    if (isFinite(value) && value > 0) return Math.max(1, Math.round(value));
    if (isMilestone(task)) return 0;
    var start = dayOfTaskStart(task);
    var end = dayOfTaskEnd(task);
    if (!isNaN(start) && !isNaN(end) && end >= start) return end - start + 1;
    return 1;
  }
  function inclusiveDurationDays(startValue, endValue) {
    var start = dayNumber(startValue);
    var end = dayNumber(endValue);
    if (isNaN(start) || isNaN(end) || end < start) return 1;
    return end - start + 1;
  }
  function taskDurationDays(task) {
    if (!task) return null;
    var value = Number(task.duration_days != null ? task.duration_days : task.durationDays);
    if (isFinite(value) && value > 0) return Math.max(1, Math.round(value));
    if (isMilestone(task)) return 0;
    var start = dayOfTaskStart(task);
    var end = dayOfTaskEnd(task);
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
  /* #4268 — exact gate instants and working-time boundaries: a zero-duration
   * milestone inherits its predecessor's finish minute and shifted tasks start
   * at the first working window of the new day instead of midnight. */
  function hasExactTimingMetadata(task) {
    return taskMeta(task, "duration_working_minutes", "durationWorkingMinutes") != null ||
      taskMeta(task, "start_datetime", "startDatetime") != null ||
      taskMeta(task, "end_datetime", "endDatetime") != null;
  }
  function workingDayStartMinute(calendar, day) {
    if (calendar && typeof calendar.windowsForDay === "function") {
      var windows = calendar.windowsForDay(day);
      if (windows && windows.length) return windows[0].start;
    }
    return 0;
  }
  function exactFinishAt(calendar, task, startDay, startMinute, options) {
    if (!calendar || typeof calendar.addWorkingMinutes !== "function") return null;
    var hoursPerDay = options && (options.hours_per_day != null ? options.hours_per_day : options.hoursPerDay);
    var minutes = taskWorkingMinutes(task, hoursPerDay);
    if (minutes == null) return null;
    var exact = calendar.addWorkingMinutes(startDay, startMinute, minutes, taskElapsed(task));
    return { day: exact.day, minute: exact.minute };
  }
  function directionOf(options) {
    var value = options && (options.schedule_direction != null ? options.schedule_direction : options.scheduleDirection);
    if (!value && options && options.settings) {
      value = options.settings.schedule_direction != null
        ? options.settings.schedule_direction : options.settings.scheduleDirection;
    }
    var key = String(value == null ? "forward" : value).trim().toLowerCase().replace(/[\s-]+/g, "_");
    return key === "backward" || key === "backwards" || key === "finish" || key === "finish_to_start"
      ? "backward" : "forward";
  }
  function needStartFor(calendar, edge, pred, succDuration) {
    if (edge.type === "start_to_start") return calendar.shift(pred.earlyStart, edge.lag);
    if (edge.type === "finish_to_finish") {
      return calendar.shift(calendar.shift(pred.earlyFinish, edge.lag), -finishOffset(succDuration));
    }
    if (edge.type === "start_to_finish") {
      return calendar.shift(calendar.shift(pred.earlyStart, edge.lag), -finishOffset(succDuration));
    }
    return calendar.shift(pred.earlyFinish, fsStartOffset(succDuration) + edge.lag);
  }

  function schedule(tasks, options) {
    var list = Array.isArray(tasks) ? tasks : [];
    var opts = options || {};
    var calendar = opts.calendar && typeof opts.calendar.isWorking === "function"
      ? opts.calendar : createCalendar(opts);
    var direction = directionOf(opts);

    var order = [];
    var byId = {};
    list.forEach(function (task) {
      var id = taskId(task);
      if (!id || byId[id]) return;
      byId[id] = task;
      order.push(id);
    });

    var minStored = Infinity;
    var maxStored = -Infinity;
    order.forEach(function (id) {
      var stored = dayNumber(taskStart(byId[id]));
      if (!isNaN(stored) && stored < minStored) minStored = stored;
      var storedEnd = dayNumber(taskEnd(byId[id]));
      if (!isNaN(storedEnd) && storedEnd > maxStored) maxStored = storedEnd;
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
        incoming[succId].push({ predId: predId, succId: succId, type: dep.dependency_type, lag: dep.lag_days });
        outgoing[predId].push({ predId: predId, succId: succId, type: dep.dependency_type, lag: dep.lag_days });
      });
    });

    var conflicts = [];
    function addConflict(task, code, messageKey, fallback, required, limit) {
      var id = taskId(task);
      if (conflicts.some(function (row) { return row.task_id === id && row.code === code; })) return null;
      var row = {
        task_id: id,
        task_name: task && (task.name || task.title) || id,
        code: code,
        message: tr(messageKey, fallback),
        detail: tr(messageKey, fallback),
        required_date: required != null ? dateFromDay(required) : null,
        limit_date: limit != null ? dateFromDay(limit) : null,
      };
      conflicts.push(row);
      return row;
    }

    function initialEarly(task) {
      var duration = durationOf(task);
      var span = finishOffset(duration);
      var stored = dayNumber(taskStart(task));
      var storedEnd = dayNumber(taskEnd(task));
      var mode = taskMode(task);
      var kind = constraintType(task);
      var rawDate = constraintDate(task);
      var cDate = isNaN(rawDate) ? NaN : calendar.snap(rawDate);
      var deadline = deadlineOf(task);
      var needsDate = kind === "start_no_earlier_than" || kind === "start_no_later_than" ||
        kind === "finish_no_earlier_than" || kind === "finish_no_later_than" ||
        kind === "must_start_on" || kind === "must_finish_on";
      if (needsDate && isNaN(cDate)) {
        addConflict(task, "CONSTRAINT_DATE_MISSING", "project-conflict-constraint-date-missing",
          "Constraint needs a date; links and project start are used instead",
          null, null);
      }
      if (isCompleted(task) || mode === "manual") {
        var fixedStart = isCompleted(task)
          ? (function () {
              var actualStart = dayNumber(taskMeta(task, "actual_start", "actualStart"));
              return !isNaN(actualStart) ? actualStart : (!isNaN(stored) ? stored : origin);
            })()
          : (!isNaN(stored) ? stored : origin);
        var fixedFinish = isCompleted(task)
          ? (function () {
              var actualFinish = dayNumber(taskMeta(task, "actual_finish", "actualFinish"));
              if (!isNaN(actualFinish)) return actualFinish;
              return !isNaN(storedEnd) && storedEnd >= fixedStart
                ? storedEnd : calendar.shift(fixedStart, span);
            })()
          : (!isNaN(storedEnd) && storedEnd >= fixedStart ? storedEnd : calendar.shift(fixedStart, span));
        if (mode === "manual" && kind !== "as_soon_as_possible") {
          addConflict(task, "MANUAL_WITH_CONSTRAINT", "project-conflict-manual-constraint",
            "A manual task preserves its stored dates; its constraint type is not applied",
            isNaN(cDate) ? null : cDate, null);
        }
        if (mode === "manual" && dependencyList(task).length) {
          addConflict(task, "MANUAL_WITH_LINK", "project-conflict-manual-link",
            "A manual task preserves its stored dates; dependency links do not move it",
            null, null);
        }
        return {
          earlyStart: fixedStart, earlyFinish: fixedFinish, duration: duration,
          fixed: true, constraint: kind, constraintDate: cDate, deadline: deadline,
          isMilestone: isMilestone(task),
        };
      }
      var start = origin;
      var fixed = false;
      if (kind === "start_no_earlier_than" && !isNaN(cDate)) {
        start = Math.max(origin, cDate);
      } else if (kind === "finish_no_earlier_than" && !isNaN(cDate)) {
        start = Math.max(origin, calendar.shift(cDate, -span));
      } else if (kind === "must_start_on" && !isNaN(cDate)) {
        start = cDate;
        fixed = true;
      } else if (kind === "must_finish_on" && !isNaN(cDate)) {
        start = calendar.shift(cDate, -span);
        fixed = true;
      }
      if (hasStarted(task)) {
        var actualStart = dayNumber(taskMeta(task, "actual_start", "actualStart"));
        var startedAt = !isNaN(actualStart) ? actualStart : stored;
        if (!isNaN(startedAt) && start < startedAt) start = startedAt;
      }
      start = snapUnlessFixed(calendar, start, fixed);
      var finish = calendar.shift(start, span);
      var startMinute = 0;
      var finishMinute = 0;
      var hasExact = false;
      var exactMeta = hasExactTimingMetadata(task);
      var startAt = taskStartAt(task);
      var finishAt = taskFinishAt(task);
      if (startAt && startAt.day === start) startMinute = startAt.minute;
      else if (exactMeta) startMinute = workingDayStartMinute(calendar, start);
      if (exactMeta) {
        var exact = exactFinishAt(calendar, task, start, startMinute, opts);
        if (exact) {
          finish = exact.day;
          finishMinute = exact.minute;
          hasExact = true;
        }
      } else if (finishAt && finishAt.day === finish) {
        finishMinute = finishAt.minute;
        hasExact = true;
      }
      return {
        earlyStart: start, earlyFinish: finish, duration: duration,
        isMilestone: isMilestone(task), fixed: fixed,
        constraint: kind, constraintDate: cDate, deadline: deadline,
        startMinute: hasExact ? startMinute : 0,
        finishMinute: hasExact ? finishMinute : 0,
        hasExact: hasExact,
      };
    }

    function checkConstraints(task, dates) {
      if (!dates.fixed) {
        if ((dates.constraint === "start_no_later_than") && !isNaN(dates.constraintDate) &&
            dates.earlyStart > dates.constraintDate) {
          addConflict(task, "START_NO_LATER_CONFLICT", "project-conflict-start-no-later",
            "Start exceeds the latest start constraint",
            dates.earlyStart, dates.constraintDate);
        }
        if ((dates.constraint === "finish_no_later_than") && !isNaN(dates.constraintDate) &&
            dates.earlyFinish > dates.constraintDate) {
          addConflict(task, "FINISH_NO_LATER_CONFLICT", "project-conflict-finish-no-later",
            "Finish exceeds the latest finish constraint",
            dates.earlyFinish, dates.constraintDate);
        }
      }
      if (!isNaN(dates.deadline) && dates.earlyFinish > dates.deadline) {
        addConflict(task, "DEADLINE_MISSED", "project-conflict-deadline",
          "Task finishes after its deadline", dates.earlyFinish, dates.deadline);
      }
    }

    var early = {};
    var queue = order.filter(function (id) { return inDegree[id] === 0; });
    var processed = [];
    while (queue.length) {
      var id = queue.shift();
      var task = byId[id];
      var dates = initialEarly(task);
      if (!dates.fixed) {
        var maxNeed = null;
        incoming[id].forEach(function (edge) {
          var pred = early[edge.predId];
          if (!pred) return;
          var needStart = needStartFor(calendar, edge, pred, dates.duration);
          maxNeed = maxNeed == null ? needStart : Math.max(maxNeed, needStart);
        });
        if (maxNeed != null) {
          var lowerConstrained = dates.constraint === "start_no_earlier_than" ||
            dates.constraint === "finish_no_earlier_than" ||
            dates.constraint === "must_start_on" || dates.constraint === "must_finish_on" ||
            hasStarted(task);
          if (maxNeed > dates.earlyStart || (!lowerConstrained && maxNeed < dates.earlyStart)) {
            var previousStart = dates.earlyStart;
            dates.earlyStart = calendar.snap(maxNeed);
            if (dates.hasExact && dates.earlyStart !== previousStart) {
              dates.startMinute = workingDayStartMinute(calendar, dates.earlyStart);
              var moved = exactFinishAt(calendar, task, dates.earlyStart, dates.startMinute, opts);
              if (moved) {
                dates.earlyFinish = moved.day;
                dates.finishMinute = moved.minute;
              } else {
                dates.earlyFinish = calendar.shift(dates.earlyStart, finishOffset(dates.duration));
                dates.finishMinute = dates.startMinute;
              }
            }
          }
        }
        if (!dates.hasExact) {
          dates.earlyFinish = calendar.shift(dates.earlyStart, finishOffset(dates.duration));
        }
        if (dates.duration === 0) {
          var inheritedStartMinute = null;
          incoming[id].forEach(function (edge) {
            var pred = early[edge.predId];
            if (!pred || !pred.hasExact) return;
            if (edge.type !== "finish_to_start" || edge.lag !== 0) return;
            if (pred.earlyFinish !== dates.earlyStart) return;
            inheritedStartMinute = pred.finishMinute;
          });
          if (inheritedStartMinute != null) {
            dates.startMinute = inheritedStartMinute;
            dates.finishMinute = inheritedStartMinute;
            dates.hasExact = true;
          }
        }
      } else if (!isManualOrCompleted(task)) {
        incoming[id].forEach(function (edge) {
          var pred = early[edge.predId];
          if (!pred) return;
          var needStart = needStartFor(calendar, edge, pred, dates.duration);
          if (needStart > dates.earlyStart) {
            addConflict(task, "CONSTRAINT_CONFLICT", "project-conflict-constraint",
              "Dependency requires a later date than the fixed task constraint",
              needStart, dates.earlyStart);
          }
        });
      }
      checkConstraints(task, dates);
      early[id] = dates;
      processed.push(id);
      outgoing[id].forEach(function (edge) {
        inDegree[edge.succId] -= 1;
        if (inDegree[edge.succId] === 0) queue.push(edge.succId);
      });
    }

    var hasCycle = processed.length !== order.length;
    var cycleIds = order.filter(function (id) { return processed.indexOf(id) === -1; });
    var cycleNames = cycleIds.map(function (id) { return byId[id].name || id; }).join(" → ");
    cycleIds.forEach(function (id) {
      var task = byId[id];
      addConflict(task, "DEPENDENCY_CYCLE", "project-conflict-cycle",
        "Task is part of a dependency cycle: {cycle}", null, null);
      var last = conflicts[conflicts.length - 1];
      if (last && last.code === "DEPENDENCY_CYCLE") {
        last.message = tr("project-conflict-cycle", "Task is part of a dependency cycle: {cycle}", { cycle: cycleNames });
        last.detail = last.message;
      }
      var cycleDates = initialEarly(task);
      checkConstraints(task, cycleDates);
      early[id] = cycleDates;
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

    var explicitFinish = dayNumber(opts.project_finish != null ? opts.project_finish : opts.projectFinish);
    var targetFinish = projectEnd;
    if (direction === "backward") {
      if (!isNaN(explicitFinish)) targetFinish = calendar.prevWorking ? calendar.prevWorking(explicitFinish) : explicitFinish;
      else if (isFinite(maxStored)) targetFinish = calendar.prevWorking ? calendar.prevWorking(maxStored) : maxStored;
    }

    var late = {};
    order.forEach(function (id) {
      var task = byId[id];
      var e = early[id];
      var duration = e ? e.duration : durationOf(task);
      if (e && e.fixed) {
        late[id] = { lateFinish: e.earlyFinish, lateStart: e.earlyStart };
        return;
      }
      var kind = constraintType(task);
      var rawDate = constraintDate(task);
      var cDate = isNaN(rawDate) ? NaN : calendar.snap(rawDate);
      var bound = targetFinish;
      if (kind === "finish_no_later_than" || kind === "must_finish_on") {
        if (!isNaN(cDate)) bound = Math.min(bound, cDate);
      } else if (kind === "start_no_later_than" || kind === "must_start_on") {
        if (!isNaN(cDate)) bound = Math.min(bound, calendar.shift(cDate, finishOffset(duration)));
      }
      var deadline = deadlineOf(task);
      if (!isNaN(deadline)) bound = Math.min(bound, deadline);
      if (calendar.prevWorking && !calendar.isWorking(bound)) bound = calendar.prevWorking(bound);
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
        var predEarly = early[edge.predId];
        if (!predLate || !predEarly) return;
        if (predEarly.fixed) return;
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

    var scheduled = {};
    order.forEach(function (id) {
      var e = early[id];
      var l = late[id];
      var chosen = {
        earlyStart: e.earlyStart, earlyFinish: e.earlyFinish, duration: e.duration,
        isMilestone: e.isMilestone, fixed: e.fixed,
        startMinute: e.startMinute, finishMinute: e.finishMinute, hasExact: e.hasExact,
      };
      var useLate = !e.fixed && (direction === "backward" || constraintType(byId[id]) === "as_late_as_possible");
      if (useLate && l.lateStart >= e.earlyStart) {
        chosen.earlyStart = l.lateStart;
        chosen.earlyFinish = l.lateFinish;
        chosen.startMinute = 0;
        chosen.finishMinute = 0;
        chosen.hasExact = false;
      } else if (useLate) {
        addConflict(byId[id], direction === "backward" ? "PROJECT_FINISH_CONFLICT" : "CONSTRAINT_CONFLICT",
          direction === "backward" ? "project-conflict-project-finish" : "project-conflict-constraint",
          "Scheduling wants a later-stage date than links or constraints allow",
          e.earlyStart, l.lateStart);
      }
      scheduled[id] = chosen;
    });

    var scheduledStart = Infinity;
    var scheduledEnd = -Infinity;
    order.forEach(function (id) {
      var e = scheduled[id];
      if (!e) return;
      if (e.earlyStart < scheduledStart) scheduledStart = e.earlyStart;
      if (e.earlyFinish > scheduledEnd) scheduledEnd = e.earlyFinish;
    });
    if (isFinite(scheduledStart)) projectStart = scheduledStart;
    if (isFinite(scheduledEnd)) projectEnd = scheduledEnd;

    var result = {};
    order.forEach(function (id) {
      var task = byId[id];
      var orig = early[id];
      var e = scheduled[id];
      var l = late[id];
      var totalFloat = signedGap(calendar, orig.earlyStart, l.lateStart);
      var freeFloat = totalFloat;
      var edges = outgoing[id] || [];
      if (edges.length) {
        freeFloat = Infinity;
        edges.forEach(function (edge) {
          var succ = scheduled[edge.succId];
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
      if (totalFloat < 0) {
        addConflict(task, "NEGATIVE_FLOAT", "project-conflict-negative-float",
          "Total float is negative: earliest start is after the latest allowed start",
          orig.earlyStart, l.lateStart);
      }
      var mine = conflicts.filter(function (row) { return row.task_id === id; });
      result[id] = {
        id: task.id != null ? task.id : id,
        durationDays: e.duration,
        isMilestone: e.isMilestone,
        earlyStart: e.earlyStart,
        earlyFinish: e.earlyFinish,
        lateStart: l.lateStart,
        lateFinish: l.lateFinish,
        earlyStartDate: dateFromDay(e.earlyStart),
        earlyFinishDate: dateFromDay(e.earlyFinish),
        earlyStartMinute: e.hasExact ? e.startMinute : 0,
        earlyFinishMinute: e.hasExact ? e.finishMinute : 0,
        earlyStartDateTime: dateFromDay(e.earlyStart) + "T" + clockTime(e.hasExact ? e.startMinute : 0),
        earlyFinishDateTime: dateFromDay(e.earlyFinish) + "T" + clockTime(e.hasExact ? e.finishMinute : 0),
        elapsedDuration: taskElapsed(task),
        lateStartDate: dateFromDay(l.lateStart),
        lateFinishDate: dateFromDay(l.lateFinish),
        totalFloatDays: totalFloat,
        freeFloatDays: freeFloat,
        isCritical: cycleIds.indexOf(id) === -1 && !isManualOrCompleted(task) && totalFloat <= 0,
        negativeFloat: totalFloat < 0,
        taskMode: taskMode(task),
        constraintType: constraintType(task),
        conflict: mine.length > 0,
        conflicts: mine,
      };
    });

    var blockers = [];
    order.forEach(function (succId) {
      var task = byId[succId];
      dependencyList(task).forEach(function (dep) {
        var pred = byId[dep.predecessor_id];
        if (!pred) return;
        var state = "upcoming";
        var reason = "predecessor-not-started";
        if (!isCompleted(task) && String(task.status || "").toLowerCase() !== "cancelled") {
          if (isCompleted(pred)) {
            state = "satisfied";
            reason = "predecessor-complete";
          } else if (dep.dependency_type === "start_to_start" || dep.dependency_type === "start_to_finish") {
            if (hasStarted(pred)) {
              state = "satisfied";
              reason = "predecessor-started";
            } else if (hasStarted(task)) {
              state = "blocking";
              reason = "successor-started-before-predecessor";
            }
          } else if (hasStarted(task) || hasStarted(pred)) {
            state = "blocking";
            reason = "predecessor-not-finished";
          }
        } else {
          state = "satisfied";
          reason = "task-complete";
        }
        blockers.push({
          task_id: task.id != null ? task.id : succId,
          predecessor_id: pred.id != null ? pred.id : dep.predecessor_id,
          dependency_type: dep.dependency_type,
          state: state,
          reason: reason,
        });
      });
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
      notices: conflicts.filter(function (row) {
        return row.code === "MANUAL_WITH_CONSTRAINT" || row.code === "MANUAL_WITH_LINK" ||
          row.code === "SCHEDULE_COMBINATION_UNSUPPORTED";
      }),
      blockers: blockers,
      direction: direction,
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
  function endDateTimeForWorkingMinutes(startValue, minutes, options, elapsed) {
    var cal = options && options.calendar && typeof options.calendar.isWorking === "function"
      ? options.calendar : createCalendar(options || {});
    var parsed = parseLocalDateTime(startValue);
    if (!parsed) return startValue;
    var end = cal.addWorkingMinutes(parsed.day, parsed.minute, Math.max(0, Math.round(Number(minutes) || 0)), !!elapsed);
    return dateFromDay(end.day) + "T" + clockTime(end.minute);
  }
  function workingMinutesBetween(startValue, endValue, options) {
    var cal = options && options.calendar && typeof options.calendar.isWorking === "function"
      ? options.calendar : createCalendar(options || {});
    var start = parseLocalDateTime(startValue);
    var end = parseLocalDateTime(endValue);
    if (!start || !end) return 0;
    return cal.workingMinutesBetween(start.day, start.minute, end.day, end.minute);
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
    endDateTimeForWorkingMinutes: endDateTimeForWorkingMinutes,
    workingMinutesBetween: workingMinutesBetween,
    parseLocalDateTime: parseLocalDateTime,
    schedule: schedule,
    linkGeometry: calendarApi.linkGeometry,
  };

  root.GBProjectSchedule = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
