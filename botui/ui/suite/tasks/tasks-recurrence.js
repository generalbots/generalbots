// #4087 — manual recurring tasks: schedule model, occurrence preview and
// per-date exceptions.
//
// The task engine already has a Recurring schedule type, but it is the
// automated autotask scheduler. A manual series is different: every occurrence
// is an ordinary task with its own progress, owner and discussion, and creating
// the series must not start an automated run. This file owns the pure
// occurrence math (time zones, DST, monthly gaps, end rules) so it can be
// regression-tested offline; the store and requests live in
// tasks-recurrence-store.js.
"use strict";

(function (root) {
  var DAY_MS = 86400000;

  function t(key, fallback, params) {
    if (typeof root.gbT === "function") {
      try {
        return root.gbT(key, fallback, params);
      } catch (_error) {
        return fallback;
      }
    }
    var text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  }

  function pad2(value) {
    return (value < 10 ? "0" : "") + value;
  }

  function parseDate(value) {
    var match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(value || ""));
    if (!match) return null;
    return { y: +match[1], m: +match[2] - 1, d: +match[3] };
  }

  function parseTime(value) {
    var match = /^(\d{1,2}):(\d{2})/.exec(String(value || ""));
    if (!match) return null;
    return { h: Math.min(23, +match[1]), mi: Math.min(59, +match[2]) };
  }

  function dateKey(parts) {
    return parts.y + "-" + pad2(parts.m + 1) + "-" + pad2(parts.d);
  }

  function addDays(parts, days) {
    var shifted = new Date(Date.UTC(parts.y, parts.m, parts.d + days));
    return {
      y: shifted.getUTCFullYear(),
      m: shifted.getUTCMonth(),
      d: shifted.getUTCDate(),
    };
  }

  function weekdayOf(parts) {
    return new Date(Date.UTC(parts.y, parts.m, parts.d)).getUTCDay();
  }

  function daysInMonth(year, month) {
    return new Date(Date.UTC(year, month + 1, 0)).getUTCDate();
  }

  function compareDates(a, b) {
    return Date.UTC(a.y, a.m, a.d) - Date.UTC(b.y, b.m, b.d);
  }

  function zoneParts(date, timezone) {
    var formatter = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone || "UTC",
      hourCycle: "h23",
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
    var out = {};
    formatter.formatToParts(date).forEach(function (part) {
      if (part.type !== "literal") out[part.type] = part.value;
    });
    return {
      y: +out.year,
      m: +out.month,
      d: +out.day,
      h: +out.hour === 24 ? 0 : +out.hour,
      mi: +out.minute,
      s: +out.second,
    };
  }

  function zoneOffsetMs(timezone, date) {
    var parts = zoneParts(date, timezone);
    var asUtc = Date.UTC(parts.y, parts.m - 1, parts.d, parts.h, parts.mi, parts.s);
    return asUtc - Math.floor(date.getTime() / 1000) * 1000;
  }

  // Resolves a wall-clock time in a named zone to an instant. A wall time that
  // does not exist (spring-forward gap) moves forward to the next valid wall
  // time and is marked as shifted; an ambiguous repeated time resolves to its
  // first occurrence.
  function wallToInstant(year, month, day, hour, minute, timezone) {
    var target = Date.UTC(year, month, day, hour, minute, 0, 0);
    var resolved = solveOffset(target, timezone, year, month, day, hour, minute);
    if (resolved) return { date: new Date(resolved), shifted: false };
    for (var add = 1; add <= 3; add += 1) {
      var shiftedTarget = target + add * 3600000;
      var shifted = solveOffset(shiftedTarget, timezone, year, month, day, hour, minute);
      if (shifted) return { date: new Date(shifted), shifted: true };
    }
    return { date: new Date(target), shifted: true };
  }

  function solveOffset(target, timezone, year, month, day, hour, minute) {
    var stamp = target;
    for (var step = 0; step < 5; step += 1) {
      var next = target - zoneOffsetMs(timezone, new Date(stamp));
      if (next === stamp) break;
      stamp = next;
    }
    var parts = zoneParts(new Date(stamp), timezone);
    if (
      parts.y === year &&
      parts.m - 1 === month &&
      parts.d === day &&
      parts.h === hour &&
      parts.mi === minute
    ) {
      return stamp;
    }
    return null;
  }

  function todayInZone(timezone) {
    var parts = zoneParts(new Date(), timezone || "UTC");
    return { y: parts.y, m: parts.m - 1, d: parts.d };
  }

  function normaliseSchedule(input) {
    var schedule = Object.assign({}, input || {});
    schedule.timezone = schedule.timezone || "UTC";
    schedule.repeat = ["daily", "weekly", "monthly"].indexOf(schedule.repeat) >= 0
      ? schedule.repeat
      : "none";
    var start = parseDate(schedule.startDate) || todayInZone(schedule.timezone);
    schedule.startDate = dateKey(start);
    var time = parseTime(schedule.time) || { h: 9, mi: 0 };
    schedule.time = pad2(time.h) + ":" + pad2(time.mi);
    schedule.weekday = typeof schedule.weekday === "number"
      ? ((schedule.weekday % 7) + 7) % 7
      : weekdayOf(start);
    schedule.monthday = typeof schedule.monthday === "number"
      ? schedule.monthday
      : start.d;
    schedule.monthday = Math.max(1, Math.min(31, schedule.monthday));
    schedule.end = ["never", "until", "count"].indexOf(schedule.end) >= 0
      ? schedule.end
      : "never";
    schedule.count = Math.max(1, Math.min(366, parseInt(schedule.count, 10) || 1));
    schedule.endDate = parseDate(schedule.endDate) ? schedule.endDate : "";
    return schedule;
  }

  // Generates the next `limit` occurrences that survive the exceptions. The
  // original slot is always the identity of an occurrence, even after a move.
  function generate(schedule, limit, options) {
    var normalized = normaliseSchedule(schedule);
    if (normalized.repeat === "none") return [];
    var opts = options || {};
    var wanted = Math.max(1, limit || 3);
    var start = parseDate(normalized.startDate);
    var clock = parseTime(normalized.time);
    var exceptions = opts.exceptions || {};
    var horizonDays = opts.horizonDays || 366;
    var fromMs = opts.fromUtc ? new Date(opts.fromUtc).getTime() : null;
    var endCount = normalized.end === "count" ? normalized.count : Infinity;
    var horizonMs = Date.UTC(start.y, start.m, start.d) + horizonDays * DAY_MS;
    var out = [];
    var sequence = 0;
    var cursor = start;
    var monthIndex = start.y * 12 + start.m;
    var guard = 0;

    while (out.length < wanted && sequence < endCount && guard < 5000) {
      guard += 1;
      var candidate;
      if (normalized.repeat === "daily") {
        candidate = cursor;
        cursor = addDays(cursor, 1);
      } else if (normalized.repeat === "weekly") {
        while (weekdayOf(cursor) !== normalized.weekday) cursor = addDays(cursor, 1);
        candidate = cursor;
        cursor = addDays(cursor, 7);
      } else {
        var year = Math.floor(monthIndex / 12);
        var month = monthIndex % 12;
        monthIndex += 1;
        if (normalized.monthday > daysInMonth(year, month)) continue;
        candidate = { y: year, m: month, d: normalized.monthday };
        if (compareDates(candidate, start) < 0) continue;
      }

      var localDate = dateKey(candidate);
      if (normalized.end === "until" && normalized.endDate && localDate > normalized.endDate) break;
      if (Date.UTC(candidate.y, candidate.m, candidate.d) > horizonMs) break;

      var instant = wallToInstant(
        candidate.y,
        candidate.m,
        candidate.d,
        clock.h,
        clock.mi,
        normalized.timezone,
      );
      var originalStartUtc = instant.date.toISOString();
      sequence += 1;
      if (fromMs !== null && instant.date.getTime() < fromMs) continue;

      var exception = exceptions[originalStartUtc] || exceptions[localDate];
      if (exception && exception.skipped) continue;
      var startUtc = exception && exception.movedToUtc
        ? new Date(exception.movedToUtc).toISOString()
        : originalStartUtc;

      out.push({
        originalStartUtc: originalStartUtc,
        startUtc: startUtc,
        localDate: localDate,
        localTime: normalized.time,
        timezone: normalized.timezone,
        weekday: weekdayOf(candidate),
        shifted: instant.shifted,
        moved: Boolean(exception && exception.movedToUtc),
      });
    }
    return out;
  }

  function preview(schedule, exceptions, count, fromUtc, horizonDays) {
    return generate(schedule, count || 3, {
      exceptions: exceptions || {},
      fromUtc: fromUtc || Date.now(),
      horizonDays: horizonDays || 366,
    });
  }

  function occurrenceKey(seriesId, originalStartUtc) {
    return String(seriesId) + "/" + String(originalStartUtc);
  }

  function localDateTimeParts(iso, timezone) {
    var parts = zoneParts(new Date(iso), timezone || "UTC");
    return {
      date: parts.y + "-" + pad2(parts.m) + "-" + pad2(parts.d),
      time: pad2(parts.h) + ":" + pad2(parts.mi),
    };
  }

  function wallTimeToUtcIso(value, timezone) {
    var match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(String(value || ""));
    if (!match) return null;
    var instant = wallToInstant(
      +match[1],
      +match[2] - 1,
      +match[3],
      +match[4],
      +match[5],
      timezone || "UTC",
    );
    return instant.date.toISOString();
  }

  function weekdayNames(locale) {
    var names = [];
    for (var day = 0; day < 7; day += 1) {
      var date = new Date(Date.UTC(2024, 0, 7 + day));
      try {
        names.push(new Intl.DateTimeFormat(locale || "en", {
          weekday: "long",
          timeZone: "UTC",
        }).format(date));
      } catch (_error) {
        names.push(String(day));
      }
    }
    return names;
  }

  function describeSchedule(schedule, locale) {
    var normalized = normaliseSchedule(schedule);
    if (normalized.repeat === "none") {
      return t("tasks-repeat-none", "Does not repeat");
    }
    var names = weekdayNames(locale || (typeof root.GB_LOCALE === "string" ? root.GB_LOCALE : "en"));
    var rule;
    if (normalized.repeat === "daily") {
      rule = t("tasks-repeat-rule-daily", "Repeats every day at { $time } ({ $tz }).", {
        time: normalized.time,
        tz: normalized.timezone,
      });
    } else if (normalized.repeat === "monthly") {
      rule = t(
        "tasks-repeat-rule-monthly",
        "Repeats on day { $day } of every month at { $time } ({ $tz }). Months without day { $day } are skipped.",
        { day: normalized.monthday, time: normalized.time, tz: normalized.timezone },
      );
    } else {
      rule = t(
        "tasks-repeat-rule-weekly",
        "Repeats every { $weekday } at { $time } ({ $tz }).",
        { weekday: names[normalized.weekday], time: normalized.time, tz: normalized.timezone },
      );
    }
    if (normalized.end === "until" && normalized.endDate) {
      rule += " " + t("tasks-repeat-rule-end-until", "Ends on { $date }.", { date: normalized.endDate });
    } else if (normalized.end === "count") {
      rule += " " + t("tasks-repeat-rule-end-count", "Ends after { $count } occurrences.", {
        count: normalized.count,
      });
    } else {
      rule += " " + t("tasks-repeat-rule-end-never", "No end date.");
    }
    return rule;
  }

  root.TasksRecurrence = {
    t: t,
    normaliseSchedule: normaliseSchedule,
    preview: preview,
    generate: generate,
    occurrenceKey: occurrenceKey,
    localDateTimeParts: localDateTimeParts,
    wallTimeToUtcIso: wallTimeToUtcIso,
    weekdayNames: weekdayNames,
    describeSchedule: describeSchedule,
  };
})(typeof window !== "undefined" ? window : globalThis);
