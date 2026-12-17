"use strict";

/*
 * #4088 — temporary move preview for the resource load panel.
 *
 * Re-runs the shared forward/backward pass on an isolated copy of the tasks,
 * re-simulates the workload and compares dates, float and criticality. The
 * preview is pure and carries the revision it was computed from, so the view
 * can discard it when the project reloads.
 */

(function (root) {
  var core =
    (typeof window !== "undefined" && window.GBProjectSimulation) ||
    (typeof globalThis !== "undefined" && globalThis.GBProjectSimulation) ||
    null;
  if (!core && typeof module !== "undefined" && module.exports) {
    core = require("./project-simulation.js");
  }
  if (!core) return;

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

  function taskName(task, fallback) {
    return (task && (task.name || task.title)) || fallback || idOf(task && task.id);
  }

  function isMilestoneTask(task) {
    if (!task) return false;
    if (task.is_milestone || task.isMilestone) return true;
    return String(task.task_type || task.taskType || "").toLowerCase() === "milestone";
  }

  function milestoneFor(result, tasks, milestoneId) {
    var wanted = idOf(milestoneId);
    var candidates = [];
    tasks.forEach(function (task) {
      if (wanted && idOf(task.id) !== wanted) return;
      if (!wanted && !isMilestoneTask(task)) return;
      var row = result.tasks[idOf(task.id)];
      if (row) candidates.push({ id: idOf(task.id), name: taskName(task), row: row });
    });
    var chosen = null;
    candidates.forEach(function (candidate) {
      if (!chosen || candidate.row.earlyStart > chosen.row.earlyStart) chosen = candidate;
    });
    if (!chosen) {
      return { id: null, name: null, date: dateOf(result.projectEnd) };
    }
    return { id: chosen.id, name: chosen.name, date: chosen.row.earlyStartDate };
  }

  function dependenciesOf(task) {
    if (scheduleApi && typeof scheduleApi.dependencyList === "function") {
      return scheduleApi.dependencyList(task);
    }
    return Array.isArray(task && task.dependencies) ? task.dependencies : [];
  }

  function shiftAssignment(assignment, calendar, delta) {
    var copy = {};
    Object.keys(assignment).forEach(function (key) { copy[key] = assignment[key]; });
    var start = dayValue(assignment.start_date != null ? assignment.start_date : assignment.startDate);
    var end = dayValue(assignment.end_date != null ? assignment.end_date : assignment.endDate);
    var shiftedStart = isNaN(start) ? start : calendar.shift(start, delta);
    var shiftedEnd = isNaN(end) ? end : calendar.shift(end, delta);
    if (assignment.start_date != null || assignment.startDate != null) {
      copy.start_date = isNaN(shiftedStart) ? assignment.start_date : dateOf(shiftedStart);
    }
    if (assignment.end_date != null || assignment.endDate != null) {
      copy.end_date = isNaN(shiftedEnd) ? assignment.end_date : dateOf(shiftedEnd);
    }
    return copy;
  }

  function loadOn(model, days, resourceIds) {
    var total = 0;
    var rows = [];
    if (!model) return { total: 0, rows: rows };
    model.rows.forEach(function (row) {
      if (days.indexOf(row.day) === -1) return;
      if (resourceIds.length && resourceIds.indexOf(row.resource_id) === -1) return;
      total += row.overload;
      rows.push(row);
    });
    return { total: roundHours(total), rows: rows };
  }

  function hasUnknown(model, resourceIds) {
    if (!model) return false;
    return model.rows.some(function (row) {
      if (!row.unknown) return false;
      return !resourceIds.length || resourceIds.indexOf(row.resource_id) !== -1;
    });
  }

  function describeTask(row) {
    if (!row) return null;
    return {
      earlyStart: row.earlyStartDate,
      earlyFinish: row.earlyFinishDate,
      totalFloat: row.totalFloatDays,
      freeFloat: row.freeFloatDays,
      isCritical: row.isCritical,
    };
  }

  function previewMove(tasks, resources, assignments, options, move) {
    if (!scheduleApi) return null;
    var opts = options || {};
    var request = move || {};
    var calendar = createCalendar(opts);
    var taskList = Array.isArray(tasks) ? tasks : [];
    var resourceList = Array.isArray(resources) ? resources : [];
    var assignmentList = Array.isArray(assignments) ? assignments : [];
    var movedId = idOf(request.task_id != null ? request.task_id : request.taskId);
    if (!movedId && request.assignment_id != null) {
      var found = assignmentList.find(function (assignment) {
        return idOf(assignment.id) === idOf(request.assignment_id);
      });
      if (found) movedId = idOf(found.task_id != null ? found.task_id : found.taskId);
    }
    var movedTask = taskList.find(function (task) { return idOf(task.id) === movedId; });
    if (!movedTask) return null;

    var originalStart = dayValue(
      movedTask.start_date != null ? movedTask.start_date : movedTask.startDate
    );
    if (isNaN(originalStart)) return null;
    var requestedValue =
      request.to_date != null ? request.to_date : request.toDate;
    var requestedDay = dayValue(requestedValue);
    if (isNaN(requestedDay)) {
      var shift = toNumber(
        request.shift_days != null ? request.shift_days : request.shiftDays,
        NaN
      );
      if (isNaN(shift)) return null;
      requestedDay = calendar.shift(originalStart, shift);
    }
    if (isNaN(requestedDay)) return null;
    var targetDay = calendar.snap(requestedDay);
    var duration = scheduleApi.durationOf(movedTask);
    var delta = core.workingDelta(calendar, originalStart, targetDay);

    var before = scheduleApi.schedule(taskList, opts);
    if (!before) return null;
    var candidateTasks = taskList.map(function (task) {
      if (idOf(task.id) !== movedId) return task;
      var copy = {};
      Object.keys(task).forEach(function (key) { copy[key] = task[key]; });
      copy.start_date = dateOf(targetDay);
      copy.end_date = dateOf(calendar.shift(targetDay, duration - 1));
      copy.startDate = copy.start_date;
      copy.endDate = copy.end_date;
      return copy;
    });
    var candidateAssignments = assignmentList.map(function (assignment) {
      var taskId = idOf(assignment.task_id != null ? assignment.task_id : assignment.taskId);
      return taskId === movedId ? shiftAssignment(assignment, calendar, delta) : assignment;
    });
    var after = scheduleApi.schedule(candidateTasks, opts);
    if (!after) return null;

    var resourceIds = [];
    assignmentList.concat(candidateAssignments).forEach(function (assignment) {
      var taskId = idOf(assignment.task_id != null ? assignment.task_id : assignment.taskId);
      if (taskId !== movedId) return;
      var resourceId = idOf(
        assignment.resource_id != null ? assignment.resource_id : assignment.resourceId
      );
      if (resourceId && resourceIds.indexOf(resourceId) === -1) resourceIds.push(resourceId);
    });

    var beforeModel = core.simulate(taskList, resourceList, assignmentList, opts);
    var afterModel = core.simulate(candidateTasks, resourceList, candidateAssignments, opts);

    var focus = [];
    function addDays(days) {
      days.forEach(function (day) {
        if (focus.indexOf(day) === -1) focus.push(day);
      });
    }
    [beforeModel, afterModel].forEach(function (model) {
      if (!model) return;
      model.allocations.forEach(function (allocation) {
        if (allocation.taskId === movedId) addDays(allocation.days);
      });
    });
    focus.sort(function (a, b) { return a - b; });

    var violations = [];
    dependenciesOf(movedTask).forEach(function (dep) {
      var predId = idOf(dep.predecessor_id != null ? dep.predecessor_id : dep.predecessorId);
      if (!predId) return;
      var pred = after.tasks[predId];
      if (!pred) return;
      var type = scheduleApi.normalizeType(dep.dependency_type || dep.dependencyType);
      var lag = toNumber(dep.lag_days != null ? dep.lag_days : dep.lagDays, 0);
      var needed;
      if (type === "start_to_start") {
        needed = calendar.shift(pred.earlyStart, lag);
      } else if (type === "finish_to_finish") {
        needed = calendar.shift(
          calendar.shift(pred.earlyFinish, lag), -(duration - 1));
      } else if (type === "start_to_finish") {
        needed = calendar.shift(
          calendar.shift(pred.earlyStart, lag), -(duration - 1));
      } else {
        needed = calendar.shift(pred.earlyFinish, 1 + lag);
      }
      if (needed > targetDay) {
        violations.push({
          task_id: movedId,
          task_name: taskName(movedTask),
          predecessor_id: predId,
          predecessor_name: taskName(taskList.find(function (task) {
            return idOf(task.id) === predId;
          }), predId),
          requested: dateOf(targetDay),
          required: dateOf(needed),
          type: type,
          lag: lag,
        });
      }
    });

    var impacted = [];
    var ids = [];
    before.order.forEach(function (id) { if (ids.indexOf(id) === -1) ids.push(id); });
    after.order.forEach(function (id) { if (ids.indexOf(id) === -1) ids.push(id); });
    ids.forEach(function (id) {
      var beforeRow = before.tasks[id];
      var afterRow = after.tasks[id];
      var changed = !beforeRow || !afterRow ||
        beforeRow.earlyStartDate !== afterRow.earlyStartDate ||
        beforeRow.earlyFinishDate !== afterRow.earlyFinishDate ||
        beforeRow.totalFloatDays !== afterRow.totalFloatDays ||
        beforeRow.freeFloatDays !== afterRow.freeFloatDays ||
        beforeRow.isCritical !== afterRow.isCritical;
      if (!changed && id !== movedId) return;
      var task = taskList.find(function (item) { return idOf(item.id) === id; });
      impacted.push({
        id: id,
        name: taskName(task, id),
        before: describeTask(beforeRow),
        after: describeTask(afterRow),
      });
    });

    var requestedMilestoneId = request.milestone_id || request.milestoneId ||
      opts.milestone_id || opts.milestoneId;
    var milestone = {
      before: milestoneFor(before, taskList, requestedMilestoneId),
      after: milestoneFor(after, candidateTasks, requestedMilestoneId),
    };
    milestone.id = milestone.before.id;
    milestone.name = milestone.before.name;
    milestone.contractual = !!idOf(requestedMilestoneId) &&
      milestone.id === idOf(requestedMilestoneId);
    milestone.delayed = milestone.after.date > milestone.before.date;
    milestone.advanced = milestone.after.date < milestone.before.date;

    var criticalBefore = before.order.filter(function (id) {
      return before.tasks[id] && before.tasks[id].isCritical;
    });
    var criticalAfter = after.order.filter(function (id) {
      return after.tasks[id] && after.tasks[id].isCritical;
    });

    var loadBefore = loadOn(beforeModel, focus, resourceIds);
    var loadAfter = loadOn(afterModel, focus, resourceIds);
    var status = "feasible";
    if (before.hasCycle || after.hasCycle) status = "cycle";
    else if (violations.length) status = "blocked";
    else if (hasUnknown(beforeModel, resourceIds) || hasUnknown(afterModel, resourceIds)) {
      status = "unknown";
    } else if (loadAfter.total > 0) status = "overload";
    else if (milestone.delayed) status = "delay";

    return {
      revision: opts.revision != null ? idOf(opts.revision) : null,
      status: status,
      feasible: status === "feasible",
      move: {
        task_id: movedId,
        task_name: taskName(movedTask),
        from_date: dateOf(originalStart),
        to_date: dateOf(targetDay),
        requested_date: dateOf(requestedDay),
        snapped: targetDay !== requestedDay,
        working_days: delta,
      },
      milestone: milestone,
      impacted_tasks: impacted,
      violated_dependencies: violations,
      critical_before: criticalBefore,
      critical_after: criticalAfter,
      critical_changed: criticalBefore.join("|") !== criticalAfter.join("|"),
      focus_days: focus.map(dateOf),
      load: {
        before: { total: loadBefore.total, rows: loadBefore.rows },
        after: { total: loadAfter.total, rows: loadAfter.rows },
        capacity: loadAfter.rows.length ? loadAfter.rows[0].capacity : 0,
      },
      before: { project_start: dateOf(before.projectStart), project_end: dateOf(before.projectEnd) },
      after: { project_start: dateOf(after.projectStart), project_end: dateOf(after.projectEnd) },
    };
  }

  function isStale(preview, revision) {
    if (!preview) return true;
    if (preview.revision == null) return false;
    if (revision == null) return false;
    return idOf(preview.revision) !== idOf(revision);
  }


  core.previewMove = previewMove;
  core.isStale = isStale;
  if (typeof module !== "undefined" && module.exports) module.exports = core;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
