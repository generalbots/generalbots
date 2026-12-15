// #4111 — pure weekly capacity model for the Tasks assignee picker.
//
// Working calendar, approved leave, blocked work, unknown estimates, carryover
// and multi-week proposals are arithmetic here. No DOM, no fetch and no
// assignment write lives in this file; the view module renders its result.
(function (window) {
  "use strict";

  var DEFAULT_WORKING_HOURS = 40;
  var DONE_STATUS = ["done", "complete", "completed", "resolved", "canceled", "cancelled"];
  var BLOCKED_STATUS = ["blocked", "failed", "error", "awaiting", "waiting", "pending_approval"];
  var MAX_WEEKS = 4;

  function n(value, fallback) {
    var parsed = Number(value);
    return Number.isFinite(parsed) ? parsed : fallback;
  }

  function clamp(value, low, high) {
    return Math.max(low, Math.min(high, value));
  }

  function roundHours(value) {
    return Math.round(n(value, 0) * 10) / 10;
  }

  function toDate(value) {
    if (value instanceof Date) return new Date(value.getTime());
    if (typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value)) {
      var parts = value.split("-").map(Number);
      return new Date(parts[0], parts[1] - 1, parts[2]);
    }
    var parsed = new Date(value);
    return Number.isNaN(parsed.getTime()) ? null : parsed;
  }

  function startOfWeek(value) {
    var date = toDate(value) || new Date();
    var day = (date.getDay() + 6) % 7; // Monday = 0
    date.setHours(0, 0, 0, 0);
    date.setDate(date.getDate() - day);
    return date;
  }

  function addDays(date, days) {
    var out = new Date(date.getTime());
    out.setDate(out.getDate() + days);
    return out;
  }

  function dayKey(date) {
    return [
      date.getFullYear(),
      String(date.getMonth() + 1).padStart(2, "0"),
      String(date.getDate()).padStart(2, "0"),
    ].join("-");
  }

  function statusOf(task) {
    return String((task && (task.status || task.state)) || "").toLowerCase();
  }

  function isDone(task) {
    return DONE_STATUS.indexOf(statusOf(task)) !== -1;
  }

  function isBlocked(task) {
    return BLOCKED_STATUS.indexOf(statusOf(task)) !== -1;
  }

  // Manually estimated remaining effort, never execution duration. `null`
  // means the effort is unknown and must not be presented as available time.
  function remainingHours(task) {
    var estimated = n(task && task.estimated_hours, NaN);
    if (!Number.isFinite(estimated) || estimated <= 0) return null;
    var actual = clamp(n(task && task.actual_hours, 0), 0, estimated);
    return roundHours(estimated - actual);
  }

  // A recurrence occurrence counts once: repeated rows for the same occurrence
  // (same id, or same series + due day) are collapsed before summing effort.
  function taskIdentity(task) {
    if (!task) return "";
    var occurrence = task.occurrence_id || task.occurrenceId;
    if (occurrence) return "occ:" + occurrence;
    var due = toDate(task.due_date);
    var series = task.recurrence_id || task.recurrenceId || task.series_id || task.seriesId;
    if (series) return "series:" + series + ":" + (due ? dayKey(due) : "");
    if (task.id) return "id:" + task.id;
    return "title:" + String(task.title || "") + ":" + (due ? dayKey(due) : "");
  }

  function dedupe(tasks) {
    var seen = {};
    var out = [];
    (Array.isArray(tasks) ? tasks : []).forEach(function (task) {
      var identity = taskIdentity(task);
      if (!identity || seen[identity]) return;
      seen[identity] = true;
      out.push(task);
    });
    return out;
  }

  function weeklyHoursFor(person) {
    var fields = person && person.custom_fields;
    var value = fields && (fields.weekly_hours || fields.working_hours || fields.hours_per_week);
    var hours = n(value, NaN);
    return Number.isFinite(hours) && hours > 0 && hours <= 168
      ? roundHours(hours)
      : DEFAULT_WORKING_HOURS;
  }

  function businessDays(from, to) {
    var days = 0;
    for (var day = new Date(from); day <= to; day = addDays(day, 1)) {
      if (day.getDay() !== 0 && day.getDay() !== 6) days += 1;
    }
    return days;
  }

  function timeOffForWeek(timeOff, personId, weekStart, weeklyHours) {
    var total = 0;
    if (!Array.isArray(timeOff) || !personId) return total;
    var end = addDays(weekStart, 7);
    timeOff.forEach(function (entry) {
      if (!entry) return;
      if (entry.person_id && String(entry.person_id) !== String(personId)) return;
      var status = String(entry.status || "").toLowerCase();
      if (status && status !== "approved") return;
      var hours = n(entry.hours_requested, NaN);
      var start = toDate(entry.start_date) || toDate(entry.date);
      var finish = toDate(entry.end_date) || start;
      if (start && finish) {
        var from = start < weekStart ? weekStart : start;
        var to = finish >= end ? addDays(end, -1) : finish;
        if (to >= from) {
          var totalDays = businessDays(start, finish);
          var overlapDays = businessDays(from, to);
          if (Number.isFinite(hours) && hours > 0) {
            // Prorate a multi-week leave so a two-week preview never counts
            // the same requested hours twice.
            total += totalDays > 0 ? hours * (overlapDays / totalDays) : hours;
          } else {
            total += overlapDays * (weeklyHours / 5);
          }
          return;
        }
      }
      if (entry.weekStart && dayKey(weekStart) === String(entry.weekStart)) {
        total += n(entry.hours, 0);
      } else if (entry.date && dayKey(weekStart) === dayKey(startOfWeek(entry.date))) {
        total += n(entry.hours, 0);
      }
    });
    return roundHours(Math.max(0, total));
  }

  function buildWeeks(input) {
    var source = input || {};
    var base = startOfWeek(source.weekStart || new Date());
    var count = clamp(Math.round(n(source.weeks, 1)), 1, MAX_WEEKS);
    var workingHours = Math.max(0, n(source.workingHours, DEFAULT_WORKING_HOURS));
    var perWeek = Array.isArray(source.workingHoursByWeek) ? source.workingHoursByWeek : [];
    var weeks = [];
    for (var index = 0; index < count; index += 1) {
      var start = addDays(base, index * 7);
      var hours = Math.max(0, n(perWeek[index], workingHours));
      var off = index === 0 ? Math.max(0, n(source.timeOffHours, 0)) : 0;
      off += timeOffForWeek(source.timeOff, source.personId, start, hours);
      weeks.push({
        index: index,
        start: start,
        end: addDays(start, 7),
        workingHours: roundHours(hours),
        timeOffHours: roundHours(Math.min(off, hours)),
        capacity: roundHours(Math.max(0, hours - off)),
        carryoverHours: index === 0 ? Math.max(0, n(source.carryoverHours, 0)) : 0,
      });
    }
    return weeks;
  }

  function weekIndexFor(task, weeks) {
    if (!weeks.length) return -1;
    var due = toDate(task && task.due_date);
    if (!due) return 0;
    if (due < weeks[0].start) return 0;
    for (var index = 0; index < weeks.length; index += 1) {
      if (due < weeks[index].end) return index;
    }
    return -1;
  }

  function emptyWeek(week) {
    return {
      start: week.start,
      end: week.end,
      capacity: week.capacity,
      timeOffHours: week.timeOffHours,
      committed: week.carryoverHours,
      blocked: 0,
      blockedCount: 0,
      unknownCount: 0,
      proposed: 0,
      projected: week.carryoverHours,
      free: 0,
      freeAfter: 0,
      over: 0,
    };
  }

  function proposalPerWeek(proposal, weeks) {
    var out = weeks.map(function () { return 0; });
    if (!proposal) return out;
    var hours = Math.max(0, n(proposal.hours, 0));
    var explicit = Array.isArray(proposal.perWeek) ? proposal.perWeek : null;
    if (explicit) {
      explicit.forEach(function (value, index) {
        if (index < out.length) out[index] = Math.max(0, n(value, 0));
      });
      return out;
    }
    if (!hours) return out;
    var span = clamp(Math.round(n(proposal.weeks, 1)), 1, out.length);
    var share = hours / span;
    for (var index = 0; index < span; index += 1) out[index] = share;
    return out;
  }

  function compute(input) {
    var source = input || {};
    var weeks = buildWeeks(source);
    var rows = weeks.map(emptyWeek);
    var policy = source.blockedPolicy === "exclude" ? "exclude" : "reserve";
    dedupe(source.tasks).forEach(function (task) {
      if (isDone(task)) return;
      var index = weekIndexFor(task, weeks);
      if (index < 0) return;
      var row = rows[index];
      var remaining = remainingHours(task);
      if (remaining === null) {
        row.unknownCount += 1;
        return;
      }
      var blocked = isBlocked(task);
      if (blocked) {
        row.blocked = roundHours(row.blocked + remaining);
        row.blockedCount += 1;
        if (policy === "exclude") return;
      }
      row.committed = roundHours(row.committed + remaining);
    });

    var proposed = proposalPerWeek(source.proposal, weeks);
    rows.forEach(function (row, index) {
      row.committed = roundHours(row.committed);
      row.proposed = roundHours(proposed[index]);
      row.projected = roundHours(row.committed + row.proposed);
      row.free = roundHours(Math.max(0, row.capacity - row.committed));
      row.freeAfter = roundHours(Math.max(0, row.capacity - row.projected));
      row.over = roundHours(Math.max(0, row.projected - row.capacity));
    });

    var totals = {
      capacity: roundHours(rows.reduce(function (sum, row) { return sum + row.capacity; }, 0)),
      committed: roundHours(rows.reduce(function (sum, row) { return sum + row.committed; }, 0)),
      blocked: roundHours(rows.reduce(function (sum, row) { return sum + row.blocked; }, 0)),
      blockedCount: rows.reduce(function (sum, row) { return sum + row.blockedCount; }, 0),
      unknownCount: rows.reduce(function (sum, row) { return sum + row.unknownCount; }, 0),
      proposed: roundHours(rows.reduce(function (sum, row) { return sum + row.proposed; }, 0)),
      projected: roundHours(rows.reduce(function (sum, row) { return sum + row.projected; }, 0)),
      free: roundHours(rows.reduce(function (sum, row) { return sum + row.free; }, 0)),
      freeAfter: roundHours(rows.reduce(function (sum, row) { return sum + row.freeAfter; }, 0)),
      over: roundHours(rows.reduce(function (sum, row) { return sum + row.over; }, 0)),
    };

    var unassigned = { count: 0, hours: 0, unknownCount: 0 };
    dedupe(source.unassignedTasks).forEach(function (task) {
      if (isDone(task)) return;
      if (weekIndexFor(task, weeks) < 0) return;
      unassigned.count += 1;
      var remaining = remainingHours(task);
      if (remaining === null) unassigned.unknownCount += 1;
      else unassigned.hours = roundHours(unassigned.hours + remaining);
    });

    return { weeks: rows, totals: totals, unassigned: unassigned, blockedPolicy: policy };
  }

  function formatHours(value) {
    return roundHours(value) + "h";
  }

  window.GBTasksCapacity = {
    compute: compute,
    buildWeeks: buildWeeks,
    remainingHours: remainingHours,
    taskIdentity: taskIdentity,
    weeklyHoursFor: weeklyHoursFor,
    formatHours: formatHours,
  };
})(window);
