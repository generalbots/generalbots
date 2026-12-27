"use strict";

/*
 * #3745 — civil-day and working-calendar arithmetic for the project schedule.
 * Days are integers (UTC midnight / 86400000) so weekends and holidays can be
 * skipped without DST drift.
 */
(function (root) {
  var WEEKDAY_NAMES = {
    sun: 0, sunday: 0,
    mon: 1, monday: 1,
    tue: 2, tues: 2, tuesday: 2,
    wed: 3, wednesday: 3,
    thu: 4, thur: 4, thurs: 4, thursday: 4,
    fri: 5, friday: 5,
    sat: 6, saturday: 6,
  };

  function dayNumber(value) {
    if (value == null || value === "") return NaN;
    if (typeof value === "number") return Math.floor(value);
    if (typeof value === "object" && typeof value.getTime === "function") {
      return Math.floor(value.getTime() / 86400000);
    }
    if (typeof window !== "undefined" && window.GBDateTime &&
        typeof window.GBDateTime.dayNumber === "function") {
      var shared = window.GBDateTime.dayNumber(value);
      if (!isNaN(shared)) return shared;
    }
    var parsed = Date.parse(String(value));
    return isNaN(parsed) ? NaN : Math.floor(parsed / 86400000);
  }

  function dateFromDay(day) {
    return new Date(day * 86400000).toISOString().slice(0, 10);
  }

  function weekdayOf(day) {
    return new Date(day * 86400000).getUTCDay();
  }

  function normalizeWorkingDays(input) {
    var source = Array.isArray(input) ? input : [];
    var out = [];
    source.forEach(function (entry) {
      var day = NaN;
      if (typeof entry === "number" && isFinite(entry)) {
        day = entry === 7 ? 0 : entry;
      } else if (typeof entry === "string") {
        var key = entry.trim().toLowerCase();
        if (Object.prototype.hasOwnProperty.call(WEEKDAY_NAMES, key)) {
          day = WEEKDAY_NAMES[key];
        } else if (/^\d$/.test(key)) {
          day = key === "7" ? 0 : Number(key);
        }
      }
      if (day >= 0 && day <= 6 && out.indexOf(day) === -1) out.push(day);
    });
    // An empty/invalid declaration must not produce a calendar with no days.
    if (!out.length) out = [0, 1, 2, 3, 4, 5, 6];
    return out.sort(function (a, b) { return a - b; });
  }

  function parseClock(value) {
    if (typeof value === "number" && isFinite(value)) return Math.round(value);
    var match = String(value == null ? "" : value).trim().match(/^(\d{1,2}):(\d{2})$/);
    if (!match) return NaN;
    var hour = Number(match[1]);
    var minute = Number(match[2]);
    if (minute > 59 || hour > 24 || (hour === 24 && minute !== 0)) return NaN;
    return hour * 60 + minute;
  }

  function windowList(options) {
    var source = options && (options.working_windows || options.workingWindows);
    if (!Array.isArray(source)) return [];
    var out = [];
    source.forEach(function (entry) {
      if (!entry) return;
      var days = normalizeWorkingDays(
        Array.isArray(entry.weekday) ? entry.weekday
          : (entry.weekday != null ? [entry.weekday] : [entry.day_type != null ? entry.day_type : entry.dayType])
      );
      var start = parseClock(entry.start_minute != null ? entry.start_minute : entry.start);
      var end = parseClock(entry.end_minute != null ? entry.end_minute : entry.end);
      if (!isFinite(start) || !isFinite(end) || end === start) return;
      if (end < start) end += 1440;
      days.forEach(function (day) { out.push({ day: day, start: start, end: end }); });
    });
    return out;
  }

  function spanList(source) {
    var out = [];
    if (!Array.isArray(source)) return out;
    source.forEach(function (entry) {
      if (!entry) return;
      var start = parseClock(entry.start_minute != null ? entry.start_minute : entry.start);
      var end = parseClock(entry.end_minute != null ? entry.end_minute : entry.end);
      if (!isFinite(start) || !isFinite(end) || end === start) return;
      if (end < start) end += 1440;
      out.push({ start: start, end: end });
    });
    return out.sort(function (a, b) { return a.start - b.start; });
  }

  function createCalendar(options) {
    var opts = options || {};
    var declared = opts.working_days != null ? opts.working_days : opts.workingDays;
    var workingDays = normalizeWorkingDays(declared == null ? [1, 2, 3, 4, 5] : declared);
    var holidays = {};
    var holidayList = opts.holidays || opts.holiday_dates || [];
    if (Array.isArray(holidayList)) {
      holidayList.forEach(function (entry) {
        var day = dayNumber(entry);
        if (!isNaN(day)) holidays[day] = true;
      });
    }
    var exceptions = {};
    var exceptionList = opts.calendar_exceptions || opts.calendarExceptions || [];
    if (Array.isArray(exceptionList)) {
      exceptionList.forEach(function (entry) {
        if (!entry) return;
        var day = dayNumber(entry.date != null ? entry.date : entry.day);
        if (isNaN(day)) return;
        exceptions[day] = {
          working: !!entry.working,
          windows: spanList(entry.windows || entry.working_windows || entry.workingWindows),
        };
      });
    }
    var declaredWindows = windowList(opts);
    var declaredHours = Number(opts.hours_per_day != null ? opts.hours_per_day : opts.hoursPerDay);
    var hoursPerDay = isFinite(declaredHours) && declaredHours > 0 ? declaredHours : 8;

    function isWorking(day) {
      if (Object.prototype.hasOwnProperty.call(exceptions, day)) {
        return exceptions[day].working;
      }
      return workingDays.indexOf(weekdayOf(day)) !== -1 && !holidays[day];
    }
    function nextWorking(day) {
      var cursor = day;
      var guard = 0;
      while (!isWorking(cursor) && guard < 7320) {
        cursor += 1;
        guard += 1;
      }
      return cursor;
    }
    function prevWorking(day) {
      var cursor = day;
      var guard = 0;
      while (!isWorking(cursor) && guard < 7320) {
        cursor -= 1;
        guard += 1;
      }
      return cursor;
    }
    function shift(day, delta) {
      var step = delta >= 0 ? 1 : -1;
      var cursor = isWorking(day)
        ? day
        : (step > 0 ? nextWorking(day) : prevWorking(day));
      var remaining = Math.abs(Math.round(delta));
      var guard = 0;
      while (remaining > 0 && guard < 7320) {
        cursor += step;
        cursor = step > 0 ? nextWorking(cursor) : prevWorking(cursor);
        remaining -= 1;
        guard += 1;
      }
      return cursor;
    }
    function countWorkingDays(from, to) {
      if (!isFinite(from) || !isFinite(to) || to <= from) return 0;
      var count = 0;
      var cursor = from;
      var guard = 0;
      while (cursor < to && guard < 7320) {
        if (isWorking(cursor)) count += 1;
        cursor += 1;
        guard += 1;
      }
      return count;
    }
    function windowsForDay(day) {
      if (!isWorking(day)) return [];
      var weekday = weekdayOf(day);
      if (Object.prototype.hasOwnProperty.call(exceptions, day)) {
        var override = exceptions[day];
        if (override.windows.length) return override.windows.slice();
      }
      var explicit = declaredWindows.filter(function (win) { return win.day === weekday; });
      if (explicit.length) return explicit.slice().sort(function (a, b) { return a.start - b.start; });
      var total = Math.round(hoursPerDay * 60);
      if (total <= 0) return [];
      if (total <= 240) return [{ day: weekday, start: 480, end: 480 + total }];
      var morning = Math.max(1, Math.floor(total / 2));
      var afternoon = Math.max(1, total - morning);
      return [
        { day: weekday, start: 480, end: 480 + morning },
        { day: weekday, start: 480 + morning + 60, end: 480 + morning + 60 + afternoon },
      ];
    }
    function isWorkingTime(day, minute) {
      if (isNaN(day)) return false;
      var minuteOfDay = Number(minute) || 0;
      var wins = windowsForDay(day);
      for (var i = 0; i < wins.length; i += 1) {
        if (minuteOfDay >= wins[i].start && minuteOfDay <= wins[i].end) return true;
      }
      var previous = day - 1;
      if (isWorking(previous)) {
        var prevWins = windowsForDay(previous);
        for (var j = 0; j < prevWins.length; j += 1) {
          if (prevWins[j].end > 1440 && minuteOfDay + 1440 >= prevWins[j].start &&
              minuteOfDay + 1440 <= prevWins[j].end) return true;
        }
      }
      return false;
    }
    function workingMinutesBetween(startDay, startMinute, endDay, endMinute) {
      var startTotal = startDay * 1440 + (Number(startMinute) || 0);
      var endTotal = endDay * 1440 + (Number(endMinute) || 0);
      if (!isFinite(startTotal) || !isFinite(endTotal) || endTotal <= startTotal) return 0;
      var total = 0;
      for (var day = startDay - 1; day <= endDay; day += 1) {
        if (!isWorking(day)) continue;
        var wins = windowsForDay(day);
        for (var i = 0; i < wins.length; i += 1) {
          var windowStart = day * 1440 + wins[i].start;
          var windowEnd = day * 1440 + wins[i].end;
          var low = Math.max(windowStart, startTotal);
          var high = Math.min(windowEnd, endTotal);
          if (high > low) total += high - low;
        }
      }
      return total;
    }
    function addWorkingMinutes(day, minute, minutes, elapsed) {
      var remaining = Math.max(0, Math.round(Number(minutes) || 0));
      var startMinute = isFinite(minute) ? Math.round(minute) : 0;
      if (elapsed) {
        var total = startMinute + remaining;
        return { day: day + Math.floor(total / 1440), minute: ((total % 1440) + 1440) % 1440 };
      }
      var cursorDay = day;
      var cursorMinute = startMinute;
      var guard = 0;
      while (remaining > 0 && guard < 7320) {
        guard += 1;
        if (!isWorking(cursorDay)) {
          cursorDay = nextWorking(cursorDay);
          cursorMinute = 0;
          continue;
        }
        var wins = windowsForDay(cursorDay);
        var consumed = false;
        for (var i = 0; i < wins.length && remaining > 0; i += 1) {
          var win = wins[i];
          var from = Math.max(win.start, cursorMinute);
          if (from >= win.end) continue;
          var available = win.end - from;
          if (remaining <= available) {
            var endMinute = from + remaining;
            remaining = 0;
            cursorMinute = endMinute;
            consumed = true;
            break;
          }
          remaining -= available;
          cursorMinute = win.end;
          consumed = true;
        }
        if (remaining > 0 || !consumed) {
          cursorDay += 1;
          cursorMinute = 0;
          if (!consumed && remaining > 0 && cursorDay > day + 7320) break;
        }
      }
      var extraDays = Math.floor(cursorMinute / 1440);
      return { day: cursorDay + extraDays, minute: cursorMinute % 1440 };
    }
    function workingDurationDays(startValue, endValue) {
      var start = dayNumber(startValue);
      var end = dayNumber(endValue);
      if (isNaN(start) || isNaN(end) || end < start) return start === end ? 1 : 0;
      if (!isWorking(start) && !isWorking(end) && countWorkingDays(start, end + 1) === 0) return 0;
      var count = 0;
      for (var cursor = start; cursor <= end; cursor += 1) {
        if (isWorking(cursor)) count += 1;
      }
      return count;
    }

    return {
      workingDays: workingDays,
      holidays: holidays,
      exceptions: exceptions,
      windowList: declaredWindows,
      windowsForDay: windowsForDay,
      isWorking: isWorking,
      isWorkingTime: isWorkingTime,
      workingMinutesBetween: workingMinutesBetween,
      nextWorking: nextWorking,
      prevWorking: prevWorking,
      shift: shift,
      snap: function (day) { return isWorking(day) ? day : nextWorking(day); },
      countWorkingDays: countWorkingDays,
      workingDurationDays: workingDurationDays,
      addWorkingMinutes: addWorkingMinutes,
    };
  }

  function taskMeta(task, key, alt) {
    if (!task) return undefined;
    if (task[key] != null) return task[key];
    if (alt && task[alt] != null) return task[alt];
    var meta = task.meta;
    if (meta && typeof meta === "object") {
      if (meta[key] != null) return meta[key];
      if (alt && meta[alt] != null) return meta[alt];
    }
    return undefined;
  }
  function taskMode(task) {
    var explicit = taskMeta(task, "task_mode", "taskMode");
    if (explicit != null) {
      var key = String(explicit).trim().toLowerCase().replace(/[\s-]+/g, "_");
      return key === "manual" || key === "manually_scheduled" ? "manual" : "auto";
    }
    if (task && (task.is_manual === true || task.isManual === true || task.manual === true)) return "manual";
    return "auto";
  }
  function constraintType(task) {
    var raw = taskMeta(task, "constraint_type", "constraintType");
    var key = String(raw == null ? "as_soon_as_possible" : raw).trim().toLowerCase().replace(/[\s-]+/g, "_");
    var map = {
      asap: "as_soon_as_possible", auto: "as_soon_as_possible", start_asap: "as_soon_as_possible",
      alap: "as_late_as_possible", start_alap: "as_late_as_possible",
      snet: "start_no_earlier_than", start_no_earlier: "start_no_earlier_than",
      snlt: "start_no_later_than", start_no_later: "start_no_later_than",
      fnet: "finish_no_earlier_than", finish_no_earlier: "finish_no_earlier_than",
      fnlt: "finish_no_later_than", finish_no_later: "finish_no_later_than",
      mso: "must_start_on", must_start: "must_start_on",
      mfo: "must_finish_on", must_finish: "must_finish_on"
    };
    return map[key] || key;
  }
  function constraintDate(task) { return dayNumber(taskMeta(task, "constraint_date", "constraintDate")); }
  function deadlineOf(task) { return dayNumber(taskMeta(task, "deadline")); }
  function signedWorkingDelta(calendar, from, to) {
    if (from === to) return 0;
    return to > from ? calendar.countWorkingDays(from, to) : -calendar.countWorkingDays(to, from);
  }
  function normalizeLinkType(value) {
    var key = String(value == null ? "" : value).trim().toLowerCase().replace(/[\s-]+/g, "_");
    if (key === "ss" || key === "startstart") return "start_to_start";
    if (key === "ff" || key === "finishfinish") return "finish_to_finish";
    if (key === "sf" || key === "startfinish") return "start_to_finish";
    if (key === "fs" || key === "finishstart") return "finish_to_start";
    if (key === "start_to_start" || key === "finish_to_finish" || key === "start_to_finish") return key;
    return "finish_to_start";
  }
  function linkGeometry(link, layout) {
    var codes = { finish_to_start: "FS", start_to_start: "SS", finish_to_finish: "FF", start_to_finish: "SF" };
    var ends = { FS: ["finish", "start"], SS: ["start", "start"], FF: ["finish", "finish"], SF: ["start", "finish"] };
    var type = normalizeLinkType(link && (link.dependency_type || link.dependencyType || link.type));
    var code = codes[type];
    var cfg = layout || {};
    var px = Number(cfg.pxPerDay) || 1;
    var rangeStart = Number(cfg.rangeStart) || 0;
    var rowHeight = Number(cfg.rowHeight) || 36;
    var pred = (link && link.pred) || {};
    var succ = (link && link.succ) || {};
    function d(v) { return dayNumber(v); }
    function startOf(t) { return d(t && (t.start_date || t.startDate)); }
    function endOf(t) {
      var end = d(t && (t.end_date || t.endDate));
      if (!isNaN(end)) return end;
      var start = startOf(t);
      var dur = Number(t && (t.duration_days != null ? t.duration_days : t.durationDays));
      return !isNaN(start) && isFinite(dur) && dur > 0 ? start + Math.round(dur) - 1 : NaN;
    }
    function x(endpoint, a, b, ea, eb) {
      var s = d(a); if (isNaN(s)) s = d(ea); if (isNaN(s)) s = rangeStart;
      var e = d(b); if (isNaN(e)) e = d(eb); if (isNaN(e)) e = s;
      if (e < s) e = s;
      return endpoint === "start" ? (s - rangeStart) * px : (e - rangeStart + 1) * px;
    }
    var lag = Math.round(Number(link && (link.lag_days != null ? link.lag_days : link.lagDays)) || 0);
    return {
      type: type, code: code, from: ends[code][0], to: ends[code][1], lag: lag,
      label: code + (lag === 0 ? "" : (lag > 0 ? " +" + lag : " " + lag)),
      x1: x(ends[code][0], startOf(pred), endOf(pred), cfg.predStart, cfg.predEnd),
      y1: (Number(cfg.predIndex) || 0) * rowHeight + rowHeight / 2,
      x2: x(ends[code][1], startOf(succ), endOf(succ), cfg.succStart, cfg.succEnd),
      y2: (Number(cfg.succIndex) || 0) * rowHeight + rowHeight / 2
    };
  }
  var api = {
    dayNumber: dayNumber,
    dateFromDay: dateFromDay,
    weekdayOf: weekdayOf,
    normalizeWorkingDays: normalizeWorkingDays,
    parseClock: parseClock,
    taskMeta: taskMeta,
    taskMode: taskMode,
    constraintType: constraintType,
    constraintDate: constraintDate,
    deadlineOf: deadlineOf,
    signedWorkingDelta: signedWorkingDelta,
    linkGeometry: linkGeometry,
    createCalendar: createCalendar,
  };

  root.GBProjectCalendar = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
