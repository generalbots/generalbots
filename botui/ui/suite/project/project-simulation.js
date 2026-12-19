"use strict";

/*
 * #4088 — resource overload simulation for the project resource view.
 *
 * A planner needs to see where a person is over capacity on a dated
 * assignment. This module is pure: it reads tasks, resources and assignments
 * and returns a time-bucketed workload. The temporary move preview lives in
 * project-simulation-preview.js. It never writes to the API.
 *
 * Rules:
 * - capacity = working hours of the day * the resource's max units / 100;
 *   holidays, weekends and time off have zero capacity.
 * - dated effort is spread over the assignment's working days. A split
 *   allocation (the same task/person/day recorded more than once) is counted
 *   once: the largest row wins instead of summing duplicates.
 * - an assignment with neither work hours nor units is *unknown*, never zero.
 * - the preview re-runs the shared forward/backward pass on an isolated copy
 *   of the tasks and compares dates, float and criticality.
 */

(function (root) {
  var scheduleApi =
    (typeof window !== "undefined" && window.GBProjectSchedule) ||
    (typeof globalThis !== "undefined" && globalThis.GBProjectSchedule) ||
    null;
  if (!scheduleApi && typeof module !== "undefined" && module.exports) {
    scheduleApi = require("./project-schedule.js");
  }

  function idOf(value) {
    return value == null ? "" : String(value);
  }

  function toNumber(value, fallback) {
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : fallback;
  }

  function roundHours(value) {
    return Math.round(toNumber(value, 0) * 100) / 100;
  }

  function dateOf(day) {
    return scheduleApi.dateFromDay(day);
  }

  function dayValue(value) {
    return scheduleApi.dayNumber(value);
  }

  function createCalendar(options) {
    var opts = options || {};
    if (opts.calendar && typeof opts.calendar.isWorking === "function") return opts.calendar;
    return scheduleApi.createCalendar(opts);
  }

  function hoursPerDay(options) {
    var value = toNumber(
      options && (options.hours_per_day != null ? options.hours_per_day : options.hoursPerDay),
      8
    );
    return value > 0 ? value : 8;
  }

  function recordedPercent(value) {
    return value != null && isFinite(Number(value)) ? Math.max(0, Number(value)) : 100;
  }

  /* #4274 — internal work units are percentage points (100 = one full-time
   * person). A source payload can declare ratio provenance (MS Project XML:
   * 1 = 100%); convert only when that version is explicit, never by magnitude,
   * because a stored 1 may mean 1% or 100%. Legacy snapshots without a
   * version are already percentage points. */
  function unitsVersion(record, options) {
    var version = record && (record.units_version != null
      ? record.units_version : record.unitsVersion);
    if (version == null && options) {
      version = options.resource_units_version != null
        ? options.resource_units_version : options.resourceUnitsVersion;
    }
    return version;
  }

  function isRatioVersion(version) {
    return version === "ratio" || version === 1 || version === "1";
  }

  function percentFromStored(value, version) {
    if (value == null || value === "") return NaN;
    var parsed = Number(value);
    if (!isFinite(parsed)) return NaN;
    var percent = Math.max(0, parsed);
    if (isRatioVersion(version)) percent *= 100;
    return percent;
  }

  function resourceUnits(resource, options) {
    var raw = resource && (resource.max_units != null ? resource.max_units : resource.maxUnits);
    var percent = raw == null
      ? 100
      : percentFromStored(raw, unitsVersion(resource, options));
    if (!isFinite(percent)) percent = recordedPercent(raw);
    return Math.max(0, percent) / 100;
  }

  function isWorkResource(resource) {
    if (!resource) return true;
    var type = resource.resource_type != null ? resource.resource_type : resource.resourceType;
    if (type == null) return true;
    return String(type).toLowerCase() === "work";
  }

  function resourceHours(resource, fallback) {
    var value = toNumber(
      resource && (resource.hours_per_day != null ? resource.hours_per_day : resource.hoursPerDay),
      NaN
    );
    return value > 0 ? value : fallback;
  }

  function collectDays(value, out) {
    if (value == null) return;
    var list = Array.isArray(value) ? value : [value];
    list.forEach(function (entry) {
      var day = dayValue(entry);
      if (!isNaN(day)) out[day] = true;
    });
  }

  function unavailableDays(resource) {
    var out = {};
    if (!resource) return out;
    collectDays(resource.unavailable, out);
    collectDays(resource.unavailable_dates, out);
    collectDays(resource.unavailableDates, out);
    collectDays(resource.time_off, out);
    collectDays(resource.timeOff, out);
    return out;
  }

  function dayCapacity(calendar, resource, day, unavailable, hpd, options) {
    if (unavailable[day]) return 0;
    if (!calendar.isWorking(day)) return 0;
    return roundHours(resourceHours(resource, hpd) * resourceUnits(resource, options));
  }

  function dayReason(calendar, day, unavailable) {
    if (unavailable[day]) return "time-off";
    if (calendar.isWorking(day)) return "working";
    var weekday = new Date(day * 86400000).getUTCDay();
    var working = calendar.workingDays || [];
    return working.indexOf(weekday) === -1 ? "weekend" : "holiday";
  }

  function workingSpan(calendar, start, end) {
    var days = [];
    if (isNaN(start)) return days;
    if (isNaN(end) || end < start) end = start;
    var cursor = start;
    var guard = 0;
    while (cursor <= end && guard < 3660) {
      if (calendar.isWorking(cursor)) days.push(cursor);
      cursor += 1;
      guard += 1;
    }
    if (!days.length) {
      /* Effort recorded on a holiday or weekend cannot be scheduled, but it
       * must stay visible: keep the raw day so the zero-capacity row shows it
       * instead of silently moving the hours to another day. */
      days.push(start);
    }
    return days;
  }

  function workingDelta(calendar, from, to) {
    if (isNaN(from) || isNaN(to) || from === to) return 0;
    if (to > from) return calendar.countWorkingDays(from, to);
    return -calendar.countWorkingDays(to, from);
  }

  function taskName(task, fallback) {
    return (task && (task.name || task.title)) || fallback || idOf(task && task.id);
  }

  function buildAllocations(assignments, resources, calendar, hpd, options) {
    var byId = {};
    resources.forEach(function (resource) {
      var id = idOf(resource && resource.id);
      if (id) byId[id] = resource;
    });
    var out = [];
    assignments.forEach(function (assignment, index) {
      if (!assignment) return;
      var resourceId = idOf(
        assignment.resource_id != null ? assignment.resource_id : assignment.resourceId
      );
      var taskId = idOf(assignment.task_id != null ? assignment.task_id : assignment.taskId);
      if (!resourceId || !taskId) return;
      var start = dayValue(
        assignment.start_date != null ? assignment.start_date : assignment.startDate
      );
      if (isNaN(start)) return;
      var end = dayValue(assignment.end_date != null ? assignment.end_date : assignment.endDate);
      var resource = byId[resourceId] || {};
      if (!isWorkResource(resource)) return;
      var days = workingSpan(calendar, start, end);
      var workRaw = assignment.work_hours != null ? assignment.work_hours : assignment.workHours;
      var work = workRaw == null || workRaw === "" ? NaN : toNumber(workRaw, NaN);
      var workPresent = assignment.work_present != null
        ? assignment.work_present : assignment.workPresent;
      var hasWork = workPresent === true
        ? isFinite(work)
        : (workPresent === false ? false : (isFinite(work) && work > 0));
      var unitsRaw = assignment.units;
      var unitsValue = unitsRaw == null || unitsRaw === ""
        ? NaN : toNumber(unitsRaw, NaN);
      var unitsPresent = assignment.units_present != null
        ? assignment.units_present : assignment.unitsPresent;
      var units = percentFromStored(unitsRaw, unitsVersion(assignment, options));
      var hasUnits = unitsPresent === true
        ? isFinite(units)
        : (unitsPresent === false ? false : (isFinite(units) && unitsValue != null));
      var knownWork = hasWork;
      var knownUnits = hasUnits;
      var perDay = 0;
      if (knownWork) {
        perDay = Math.max(0, work) / Math.max(1, days.length);
      } else if (knownUnits) {
        perDay = (Math.max(0, units) / 100) * resourceHours(resource, hpd);
      }
      out.push({
        id: idOf(assignment.id) || "assignment-" + index,
        taskId: taskId,
        resourceId: resourceId,
        start: start,
        end: isNaN(end) ? start : end,
        days: days,
        perDay: perDay,
        unknown: !knownWork && !knownUnits,
      });
    });
    return out;
  }

  /* Count each task once per person/day: a split or duplicated allocation is
   * one allocation, so the largest row wins instead of being summed twice. */
  function bucketAllocations(allocations) {
    var buckets = {};
    allocations.forEach(function (allocation) {
      allocation.days.forEach(function (day) {
        var key = allocation.resourceId + "|" + day;
        if (!buckets[key]) buckets[key] = {};
        var entry = buckets[key][allocation.taskId];
        if (!entry) {
          buckets[key][allocation.taskId] = {
            hours: allocation.perDay,
            unknown: allocation.unknown,
            assignments: [allocation.id],
          };
          return;
        }
        if (allocation.perDay > entry.hours) entry.hours = allocation.perDay;
        entry.unknown = entry.unknown || allocation.unknown;
        if (entry.assignments.indexOf(allocation.id) === -1) {
          entry.assignments.push(allocation.id);
        }
      });
    });
    return buckets;
  }

  function simulate(tasks, resources, assignments, options) {
    if (!scheduleApi) return null;
    var opts = options || {};
    var calendar = createCalendar(opts);
    var hpd = hoursPerDay(opts);
    var taskList = Array.isArray(tasks) ? tasks : [];
    var resourceList = Array.isArray(resources) ? resources : [];
    var assignmentList = Array.isArray(assignments) ? assignments : [];
    var names = {};
    taskList.forEach(function (task) {
      var id = idOf(task && task.id);
      if (id) names[id] = taskName(task, id);
    });
    var resourceById = {};
    resourceList.forEach(function (resource) {
      var id = idOf(resource && resource.id);
      if (id) resourceById[id] = resource;
    });
    var allocations = buildAllocations(assignmentList, resourceList, calendar, hpd, opts);
    var buckets = bucketAllocations(allocations);

    var orderedIds = [];
    resourceList.forEach(function (resource) {
      var id = idOf(resource && resource.id);
      if (id && orderedIds.indexOf(id) === -1) orderedIds.push(id);
    });
    allocations.forEach(function (allocation) {
      if (orderedIds.indexOf(allocation.resourceId) === -1) {
        orderedIds.push(allocation.resourceId);
      }
    });

    var rows = [];
    var unknownTasks = {};
    var totals = { capacity: 0, allocated: 0, overload: 0 };
    orderedIds.forEach(function (resourceId) {
      var resource = resourceById[resourceId] || { id: resourceId, name: resourceId };
      var unavailable = unavailableDays(resource);
      var mine = allocations.filter(function (allocation) {
        return allocation.resourceId === resourceId;
      });
      if (!mine.length) return;
      var start = Infinity;
      var end = -Infinity;
      mine.forEach(function (allocation) {
        allocation.days.forEach(function (day) {
          if (day < start) start = day;
          if (day > end) end = day;
        });
      });
      if (!isFinite(start) || !isFinite(end)) return;
      var cursor = start;
      var guard = 0;
      while (cursor <= end && guard < 3660) {
        var capacity = dayCapacity(calendar, resource, cursor, unavailable, hpd, opts);
        var reason = dayReason(calendar, cursor, unavailable);
        var bucket = buckets[resourceId + "|" + cursor] || {};
        var taskRows = [];
        var allocated = 0;
        var unknownRow = false;
        Object.keys(bucket).forEach(function (taskId) {
          var entry = bucket[taskId];
          taskRows.push({
            id: taskId,
            name: names[taskId] || taskId,
            hours: roundHours(entry.hours),
            unknown: entry.unknown,
            assignments: entry.assignments.slice(),
          });
          allocated += entry.hours;
          if (entry.unknown) {
            unknownRow = true;
            unknownTasks[taskId] = true;
          }
        });
        allocated = roundHours(allocated);
        if (capacity > 0 || allocated > 0 || unknownRow) {
          var overload = roundHours(Math.max(0, allocated - capacity));
          rows.push({
            resource_id: resourceId,
            resource_name: taskName(resource, resourceId),
            day: cursor,
            date: dateOf(cursor),
            capacity: capacity,
            allocated: allocated,
            overload: overload,
            remaining: roundHours(Math.max(0, capacity - allocated)),
            reason: reason,
            unknown: unknownRow,
            tasks: taskRows.sort(function (a, b) { return b.hours - a.hours; }),
          });
          totals.capacity += capacity;
          totals.allocated += allocated;
          totals.overload += overload;
        }
        cursor += 1;
        guard += 1;
      }
    });

    return {
      revision: opts.revision != null ? idOf(opts.revision) : null,
      hours_per_day: hpd,
      calendar: calendar,
      rows: rows,
      allocations: allocations,
      sums: {
        capacity: roundHours(totals.capacity),
        allocated: roundHours(totals.allocated),
        overload: roundHours(totals.overload),
      },
      overload_days: rows.filter(function (row) { return row.overload > 0; }).length,
      unknown_tasks: Object.keys(unknownTasks),
    };
  }

  function contributors(model) {
    var list = [];
    var seen = {};
    ((model && model.rows) || []).forEach(function (row) {
      if (!(row.overload > 0)) return;
      row.tasks.forEach(function (task) {
        if (!(task.hours > 0)) return;
        var key = row.resource_id + "|" + task.id + "|" + row.day;
        if (seen[key]) return;
        seen[key] = true;
        list.push({
          task_id: task.id,
          task_name: task.name,
          resource_id: row.resource_id,
          resource_name: row.resource_name,
          day: row.day,
          date: row.date,
          hours: task.hours,
          overload: row.overload,
          unknown: task.unknown,
        });
      });
    });
    return list;
  }

  var api = {
    simulate: simulate,
    contributors: contributors,
    roundHours: roundHours,
    workingSpan: workingSpan,
    workingDelta: workingDelta,
    dayCapacity: dayCapacity,
    resourceUnits: resourceUnits,
  };

  root.GBProjectSimulation = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
