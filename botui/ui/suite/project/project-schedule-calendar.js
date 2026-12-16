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

    function isWorking(day) {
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

    return {
      workingDays: workingDays,
      holidays: holidays,
      isWorking: isWorking,
      nextWorking: nextWorking,
      prevWorking: prevWorking,
      shift: shift,
      snap: function (day) { return isWorking(day) ? day : nextWorking(day); },
      countWorkingDays: countWorkingDays,
    };
  }

  var api = {
    dayNumber: dayNumber,
    dateFromDay: dateFromDay,
    weekdayOf: weekdayOf,
    normalizeWorkingDays: normalizeWorkingDays,
    createCalendar: createCalendar,
  };

  root.GBProjectCalendar = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
