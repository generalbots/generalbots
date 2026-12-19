"use strict";

/*
 * #4292 — whole-schedule resource leveling for the project resource view.
 * Pure client-side proposal: shifts flexible work within float, considers
 * qualified substitutes only when reassignment is allowed, recalculates the
 * schedule/load after every candidate and never writes to the API.
 */

(function (root) {
  var core =
    root.GBProjectSimulation ||
    (typeof globalThis !== "undefined" && globalThis.GBProjectSimulation) ||
    null;
  if (!core && typeof module !== "undefined" && module.exports) {
    core = require("./project-simulation.js");
  }
  if (!core) return;
  var scheduleApi =
    root.GBProjectSchedule ||
    (typeof globalThis !== "undefined" && globalThis.GBProjectSchedule) ||
    (typeof module !== "undefined" && module.exports ? require("./project-schedule.js") : null);

  function idOf(value) { return value == null ? "" : String(value); }
  function toNumber(value, fallback) {
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : fallback;
  }
  function roundHours(value) { return Math.round(toNumber(value, 0) * 100) / 100; }
  function dateOf(day) { return scheduleApi.dateFromDay(day); }
  function dayValue(value) { return scheduleApi.dayNumber(value); }
  function taskName(task, fallback) {
    return (task && (task.name || task.title)) || fallback || idOf(task && task.id);
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function t(key, fallback, params) {
    if (typeof root.gbT === "function") return root.gbT(key, fallback, params);
    return String(fallback).replace(/\{\s*\$?([\w]+)\s*\}/g, function (token, name) {
      return params && params[name] != null ? params[name] : token;
    });
  }
  function hours(value) { return t("project-load-hours", "{ $hours }h", { hours: roundHours(value) }); }
  function days(value) { return t("project-days-value", "{ $days }d", { days: Math.round(Number(value) || 0) }); }
  function cloneTask(task) {
    var copy = {};
    Object.keys(task || {}).forEach(function (key) { copy[key] = task[key]; });
    return copy;
  }
  function shiftAssignments(assignments, taskId, calendar, delta) {
    return assignments.map(function (assignment) {
      var id = idOf(assignment.task_id != null ? assignment.task_id : assignment.taskId);
      if (id !== taskId) return assignment;
      var copy = {};
      Object.keys(assignment).forEach(function (key) { copy[key] = assignment[key]; });
      var start = dayValue(assignment.start_date != null ? assignment.start_date : assignment.startDate);
      var end = dayValue(assignment.end_date != null ? assignment.end_date : assignment.endDate);
      if (!isNaN(start)) {
        var shiftedStart = calendar.shift(start, delta);
        if (assignment.start_date != null || assignment.startDate != null) copy.start_date = dateOf(shiftedStart);
      }
      if (!isNaN(end)) {
        var shiftedEnd = calendar.shift(end, delta);
        if (assignment.end_date != null || assignment.endDate != null) copy.end_date = dateOf(shiftedEnd);
      }
      return copy;
    });
  }
  function moveTask(tasks, assignments, calendar, taskId, targetDay) {
    var moved = false;
    var nextTasks = tasks.map(function (task) {
      if (idOf(task.id) !== taskId) return task;
      moved = true;
      var copy = cloneTask(task);
      var duration = scheduleApi.durationOf(task);
      if (copy.start_date != null || copy.startDate != null) copy.start_date = dateOf(targetDay);
      if (copy.startDate != null) copy.startDate = dateOf(targetDay);
      if (copy.end_date != null || copy.endDate != null) {
        copy.end_date = dateOf(calendar.shift(targetDay, Math.max(0, duration - 1)));
      }
      if (copy.endDate != null) copy.endDate = dateOf(calendar.shift(targetDay, Math.max(0, duration - 1)));
      copy.constraint_type = "start_no_earlier_than";
      copy.constraintType = "start_no_earlier_than";
      copy.constraint_date = dateOf(targetDay);
      copy.constraintDate = dateOf(targetDay);
      return copy;
    });
    var oldTask = tasks.find(function (task) { return idOf(task.id) === taskId; });
    var oldStart = oldTask ? dayValue(oldTask.start_date != null ? oldTask.start_date : oldTask.startDate) : targetDay;
    var delta = core.workingDelta(calendar, isNaN(oldStart) ? targetDay : oldStart, targetDay);
    return { tasks: moved ? nextTasks : tasks, assignments: shiftAssignments(assignments, taskId, calendar, delta) };
  }
  function reassignTask(assignments, tasks, taskId, resourceId) {
    var changed = false;
    var next = assignments.map(function (assignment) {
      var id = idOf(assignment.task_id != null ? assignment.task_id : assignment.taskId);
      if (id !== taskId) return assignment;
      var copy = {};
      Object.keys(assignment).forEach(function (key) { copy[key] = assignment[key]; });
      copy.resource_id = resourceId;
      changed = true;
      return copy;
    });
    if (!changed) {
      var task = tasks.find(function (item) { return idOf(item.id) === taskId; });
      var start = task ? dayValue(task.start_date != null ? task.start_date : task.startDate) : NaN;
      if (task && !isNaN(start)) {
        var end = dayValue(task.end_date != null ? task.end_date : task.endDate);
        next.push({
          id: "level-" + taskId,
          task_id: taskId,
          resource_id: resourceId,
          start_date: dateOf(start),
          end_date: dateOf(isNaN(end) ? start : end),
          work_hours: task.effort ? ((task.effort.low_hours || 0) + (task.effort.high_hours || 0)) / 2 : 0,
          units: 100,
          units_version: 2,
        });
      }
    }
    return next;
  }
  function scopedTotal(model, options) {
    if (!model) return 0;
    var start = dayValue(options && options.interval_start);
    var end = dayValue(options && options.interval_end);
    var total = 0;
    model.rows.forEach(function (row) {
      if (!isNaN(start) && row.day < start) return;
      if (!isNaN(end) && row.day > end) return;
      total += row.overload;
    });
    return roundHours(total);
  }
  function qualified(resource, task) {
    if (!resource || resource.excluded) return false;
    var quals = Array.isArray(resource.qualifications) ? resource.qualifications : [];
    var skills = Array.isArray(resource.skills) ? resource.skills : [];
    var required = Array.isArray(task.required_qualifications) ? task.required_qualifications : [];
    var tokens = quals.concat(skills).map(function (item) { return String(item).toLowerCase(); });
    if (tokens.indexOf(String(resource.role || "").toLowerCase()) === -1) tokens.push(String(resource.role || "").toLowerCase());
    for (var i = 0; i < required.length; i += 1) {
      if (tokens.indexOf(String(required[i]).toLowerCase()) === -1) return false;
    }
    var disciplines = Array.isArray(task.required_disciplines) ? task.required_disciplines : [];
    if (!disciplines.length) return true;
    return disciplines.some(function (needle) {
      var wanted = String(needle).toLowerCase();
      return tokens.some(function (token) { return token === wanted || token.indexOf(wanted) !== -1 || wanted.indexOf(token) !== -1; });
    });
  }
  function isLocked(task, lockedIds) {
    if (!task) return true;
    if (lockedIds[idOf(task.id)]) return true;
    if (task.locked || task.pinned || Number(task.percent_complete || task.percentComplete || 0) > 0) return true;
    if (task.actual_start || task.actualStart || task.actual_finish || task.actualFinish) return true;
    if (task.is_approval_gate || task.isApprovalGate) return true;
    return String(task.kind || "").toLowerCase() === "milestone";
  }
  function nextSignature(tasks) {
    return tasks.map(function (task) {
      var start = task.start_date != null ? task.start_date : task.startDate;
      var constraint = task.constraint_date != null ? task.constraint_date : task.constraintDate;
      return idOf(task.id) + ":" + idOf(start) + ":" + idOf(constraint);
    }).join("|");
  }
  function levelResources(tasks, resources, assignments, options, controls) {
    if (!scheduleApi) return null;
    var opts = options || {};
    var cfg = controls || {};
    var taskList = Array.isArray(tasks) ? tasks.slice() : [];
    var resourceList = Array.isArray(resources) ? resources : [];
    var assignmentList = Array.isArray(assignments) ? assignments.slice() : [];
    var calendar = opts.calendar && typeof opts.calendar.isWorking === "function"
      ? opts.calendar : scheduleApi.createCalendar(opts);
    var preserveDeadlines = cfg.preserve_deadlines !== false;
    var allowReassign = cfg.allow_reassignment === true;
    var lockedIds = {};
    (cfg.locked_task_ids || []).forEach(function (id) { lockedIds[idOf(id)] = true; });
    (cfg.rejected_task_ids || []).forEach(function (id) { lockedIds[idOf(id)] = true; });
    var beforeModel = core.simulate(taskList, resourceList, assignmentList, opts);
    var beforeTotal = scopedTotal(beforeModel, opts);
    var initialSchedule = scheduleApi.schedule(taskList, opts);
    var pinnedMoves = (Array.isArray(cfg.pinned) ? cfg.pinned : []).map(function (move) {
      var copy = {};
      Object.keys(move || {}).forEach(function (key) { copy[key] = move[key]; });
      copy.accepted = true;
      copy.pinned = true;
      copy.rejected = false;
      return copy;
    });
    var workingTasks = taskList;
    var workingAssignments = assignmentList;
    pinnedMoves.forEach(function (move) {
      var targetDay = dayValue(move.proposed_start);
      if (isNaN(targetDay)) return;
      lockedIds[idOf(move.task_id)] = true;
      var moved = moveTask(workingTasks, workingAssignments, calendar, idOf(move.task_id), targetDay);
      workingTasks = moved.tasks;
      workingAssignments = moved.assignments;
      if (String(move.reason || "").indexOf("Reassigned") === 0) {
        workingAssignments = reassignTask(workingAssignments, workingTasks, idOf(move.task_id), idOf(move.resource_id));
      }
    });
    var moves = pinnedMoves.slice();
    var attempts = 0;
    var stopped = false;
    var visited = {};
    visited[nextSignature(workingTasks)] = true;
    var maxMoves = 64;
    for (var round = 0; round < maxMoves; round += 1) {
      var model = core.simulate(workingTasks, resourceList, workingAssignments, opts);
      var schedule = scheduleApi.schedule(workingTasks, opts);
      if (!model || !schedule) break;
      var total = scopedTotal(model, opts);
      if (total <= 0.001) break;
      var rows = model.rows.filter(function (row) {
        return row.overload > 0;
      }).sort(function (a, b) { return a.day - b.day || a.resource_id.localeCompare(b.resource_id); });
      var progressed = false;
      for (var r = 0; r < rows.length && !progressed && !stopped; r += 1) {
        var row = rows[r];
        var candidates = [];
        (row.tasks || []).forEach(function (taskRow) {
          if (taskRow.hours <= 0 || candidates.indexOf(taskRow.id) !== -1) return;
          var task = workingTasks.find(function (item) { return idOf(item.id) === idOf(taskRow.id); });
          if (!task || isLocked(task, lockedIds)) return;
          if (task.parent_id && opts.package_id && idOf(task.parent_id) !== idOf(opts.package_id) && idOf(task.id) !== idOf(opts.package_id)) return;
          candidates.push(idOf(taskRow.id));
        });
        candidates.sort(function (a, b) {
          var ea = schedule.tasks[a] || {};
          var eb = schedule.tasks[b] || {};
          if (Boolean(ea.isCritical) !== Boolean(eb.isCritical)) return ea.isCritical ? 1 : -1;
          var fa = toNumber(ea.totalFloatDays, 0);
          var fb = toNumber(eb.totalFloatDays, 0);
          if (fa !== fb) return fb - fa;
          return a.localeCompare(b);
        });
        for (var c = 0; c < candidates.length && !progressed && !stopped; c += 1) {
          var candidateId = candidates[c];
          var task = workingTasks.find(function (item) { return idOf(item.id) === candidateId; });
          var entry = schedule.tasks[candidateId];
          if (!task || !entry) continue;
          var maxShift = preserveDeadlines ? Math.max(0, toNumber(entry.totalFloatDays, 0)) : 60;
          maxShift = Math.min(maxShift, 60);
          for (var shift = 1; shift <= maxShift; shift += 1) {
            if (attempts >= 2000) { stopped = true; break; }
            attempts += 1;
            var newStart = calendar.shift(entry.earlyStart, shift);
            if (preserveDeadlines && newStart > entry.lateStart) break;
            var move = moveTask(workingTasks, workingAssignments, calendar, candidateId, newStart);
            var sig = nextSignature(move.tasks);
            if (visited[sig]) continue;
            var newSchedule = scheduleApi.schedule(move.tasks, opts);
            if (!newSchedule) continue;
            if (preserveDeadlines && newSchedule.projectEnd > schedule.projectEnd) continue;
            var newModel = core.simulate(move.tasks, resourceList, move.assignments, opts);
            var newTotal = scopedTotal(newModel, opts);
            if (newTotal + 0.001 >= total) continue;
            visited[sig] = true;
            var finalEntry = newSchedule.tasks[candidateId] || {};
            moves.push({
              id: "shift:" + candidateId + ":" + dateOf(newStart),
              task_id: candidateId,
              task_name: taskName(task),
              resource_id: row.resource_id,
              resource_name: row.resource_name,
              original_start: entry.earlyStartDate,
              proposed_start: dateOf(newStart),
              original_finish: entry.earlyFinishDate,
              proposed_finish: finalEntry.earlyFinishDate || entry.earlyFinishDate,
              daily_hours_before: roundHours((row.tasks.find(function (item) { return idOf(item.id) === candidateId; }) || {}).hours || 0),
              daily_hours_after: roundHours((row.tasks.find(function (item) { return idOf(item.id) === candidateId; }) || {}).hours || 0),
              float_before_days: toNumber(entry.totalFloatDays, 0),
              float_after_days: toNumber(finalEntry.totalFloatDays, 0),
              reason: t("project-load-level-shift-reason",
                "Moved within { $float }d float to { $date } to clear { $hours } overload on { $day}.",
                { float: toNumber(entry.totalFloatDays, 0), date: dateOf(newStart), hours: hours(row.overload), day: dateOf(row.day) }),
              accepted: true,
              pinned: false,
              rejected: false,
            });
            workingTasks = move.tasks;
            workingAssignments = move.assignments;
            progressed = true;
            break;
          }
          if (progressed || stopped || !allowReassign) continue;
          var substitutes = resourceList.filter(function (resource) {
            return idOf(resource.id) !== idOf(row.resource_id) && qualified(resource, task);
          }).sort(function (a, b) { return idOf(a.id).localeCompare(idOf(b.id)); });
          for (var s = 0; s < substitutes.length; s += 1) {
            if (attempts >= 2000) { stopped = true; break; }
            attempts += 1;
            var substitute = substitutes[s];
            var nextAssignments = reassignTask(workingAssignments, workingTasks, candidateId, idOf(substitute.id));
            var nextModel = core.simulate(workingTasks, resourceList, nextAssignments, opts);
            var nextTotal = scopedTotal(nextModel, opts);
            if (nextTotal + 0.001 >= total) continue;
            moves.push({
              id: "reassign:" + candidateId + ":" + idOf(substitute.id),
              task_id: candidateId,
              task_name: taskName(task),
              resource_id: idOf(substitute.id),
              resource_name: taskName(substitute, idOf(substitute.id)),
              original_start: entry.earlyStartDate,
              proposed_start: entry.earlyStartDate,
              original_finish: entry.earlyFinishDate,
              proposed_finish: entry.earlyFinishDate,
              daily_hours_before: roundHours((row.tasks.find(function (item) { return idOf(item.id) === candidateId; }) || {}).hours || 0),
              daily_hours_after: roundHours((row.tasks.find(function (item) { return idOf(item.id) === candidateId; }) || {}).hours || 0),
              float_before_days: toNumber(entry.totalFloatDays, 0),
              float_after_days: toNumber(entry.totalFloatDays, 0),
              reason: t("project-load-level-reassign-reason",
                "Reassigned to qualified { $resource } to clear { $hours } overload on { $day} without changing dates.",
                { resource: taskName(substitute, idOf(substitute.id)), hours: hours(row.overload), day: dateOf(row.day) }),
              accepted: true,
              pinned: false,
              rejected: false,
            });
            workingAssignments = nextAssignments;
            progressed = true;
            break;
          }
        }
      }
      if (!progressed) break;
    }
    var afterModel = core.simulate(workingTasks, resourceList, workingAssignments, opts);
    var afterTotal = scopedTotal(afterModel, opts);
    var unresolved = [];
    if (afterModel) {
      var grouped = {};
      afterModel.rows.forEach(function (row) {
        if (!(row.overload > 0)) return;
        if (!grouped[row.resource_id]) {
          grouped[row.resource_id] = {
            resource_id: row.resource_id,
            resource_name: row.resource_name,
            scarce_role: "",
            date_start: row.date,
            date_end: row.date,
            deficit_hours: 0,
            affected_gate_id: null,
            affected_gate_name: null,
            reason: "",
            alternatives: [],
          };
        }
        var item = grouped[row.resource_id];
        if (row.date < item.date_start) item.date_start = row.date;
        if (row.date > item.date_end) item.date_end = row.date;
        item.deficit_hours = roundHours(item.deficit_hours + row.overload);
      });
      Object.keys(grouped).sort().forEach(function (key) {
        var item = grouped[key];
        var resource = resourceList.find(function (entry) { return idOf(entry.id) === idOf(item.resource_id); });
        var contributor = afterModel.rows.find(function (row) {
          return idOf(row.resource_id) === idOf(item.resource_id) && row.overload > 0;
        });
        var contributorTask = null;
        if (contributor && contributor.tasks && contributor.tasks.length) {
          contributorTask = workingTasks.find(function (task) {
            return idOf(task.id) === idOf(contributor.tasks[0].id);
          });
        }
        var scarce = resource && resource.role ? resource.role : "";
        if (!scarce && contributorTask) {
          if (Array.isArray(contributorTask.required_qualifications) && contributorTask.required_qualifications.length) {
            scarce = contributorTask.required_qualifications[0];
          } else if (Array.isArray(contributorTask.required_disciplines) && contributorTask.required_disciplines.length) {
            scarce = contributorTask.required_disciplines[0];
          }
        }
        if (!scarce) scarce = (resource && resource.name) || "qualified";
        item.scarce_role = scarce;
        item.reason = t("project-load-level-unresolved-reason",
          "{resource} remains over capacity by {hours} on {start}..{end}.",
          { resource: item.resource_name, hours: hours(item.deficit_hours), start: item.date_start, end: item.date_end });
        item.alternatives = [
          t("project-load-level-alt-unlock", "Release a locked task, allow overtime, add qualified capacity or extend the deadline."),
          t("project-load-level-alt-role", "Scarce role: {role}.", { role: item.scarce_role }),
        ];
        unresolved.push(item);
      });
    }
    var finalSchedule = scheduleApi.schedule(workingTasks, opts);
    var affectedMilestones = [];
    if (initialSchedule && finalSchedule) {
      workingTasks.forEach(function (task) {
        var id = idOf(task.id);
        var beforeEntry = initialSchedule.tasks[id];
        var afterEntry = finalSchedule.tasks[id];
        if (!beforeEntry || !afterEntry) return;
        var milestone = task.is_milestone || task.isMilestone || task.is_approval_gate ||
          String(task.task_type || task.taskType || "").toLowerCase() === "milestone";
        if (milestone && beforeEntry.earlyFinishDate !== afterEntry.earlyFinishDate) {
          affectedMilestones.push({ id: id, name: taskName(task, id),
            original_date: beforeEntry.earlyFinishDate, proposed_date: afterEntry.earlyFinishDate });
        }
      });
    }
    return {
      revision: opts.revision != null ? idOf(opts.revision) : null,
      status: unresolved.length ? "overload" : "feasible",
      moves: moves,
      unresolved: unresolved,
      overloaded_hours_before: beforeTotal,
      overloaded_hours_after: afterTotal,
      affected_milestones: affectedMilestones,
      proven_infeasible: unresolved.length > 0 && !stopped,
      stopped_at_time_limit: stopped,
      explanation: unresolved.length
        ? t("project-load-level-explanation-unresolved",
          "Excess {before} → {after}; {count} unresolved bottleneck(s).",
          { before: hours(beforeTotal), after: hours(afterTotal), count: unresolved.length })
        : t("project-load-level-explanation", "Excess {before} → {after}; {count} move(s).",
          { before: hours(beforeTotal), after: hours(afterTotal), count: moves.length }),
    };
  }
  core.levelResources = levelResources;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = { levelResources: levelResources };
  }
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
