"use strict";

/*
 * #4717 — typed read-only drag-preview refusal contract mirrored from
 * botooxml::gantt::preview_drag. Unsupported constraints, invalid spans and
 * non-working starts are refused without mutating the task or issuing a write.
 */
(function (root) {
  var MAX_U32 = 4294967295;
  var MAX_DAY = 100000000;

  function isObject(value) {
    return !!value && typeof value === "object" && !Array.isArray(value);
  }
  function finite(value) {
    return typeof value === "number" && isFinite(value);
  }
  function integerIn(value, min, max) {
    return finite(value) && Math.floor(value) === value &&
      value >= min && value <= max;
  }
  function taskDate(task, names) {
    for (var i = 0; i < names.length; i += 1) {
      var name = names[i];
      if (task && task[name] != null) return task[name];
      if (task && task.meta && task.meta[name] != null) return task.meta[name];
    }
    return null;
  }
  function dateToGanttDay(value) {
    if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}/.test(value)) return null;
    var ms = Date.parse(value.slice(0, 10) + "T00:00:00Z");
    if (!isFinite(ms)) return null;
    return Math.round((ms - Date.UTC(1970, 0, 5)) / 86400000);
  }
  function signedLag(lag) {
    var value = Math.round(Number(lag) || 0);
    return value === 0 ? "0" : (value > 0 ? "+" + value : String(value));
  }

  function constraintInfo(task) {
    var raw = taskDate(task, ["constraint_type", "constraintType"]);
    if (raw === undefined || raw === null || raw === "") {
      return { supported: true, kind: "as_soon_as_possible" };
    }
    var kind = String(raw);
    if (kind === "as_soon_as_possible") return { supported: true, kind: kind };
    if (kind === "must_start_on") {
      var date = taskDate(task, ["constraint_date", "constraintDate"]);
      if (typeof date === "string" && /^\d{4}-\d{2}-\d{2}/.test(date) && isFinite(Date.parse(date.slice(0, 10)))) {
        return { supported: true, kind: kind };
      }
      return { supported: false, kind: kind, reason: "MustStartOn without constraint_date" };
    }
    return { supported: false, kind: kind, reason: kind };
  }
  function refusal(code, uid, reason, startDay, endDay) {
    var result = {
      ok: false,
      refused: true,
      code: code,
      uid: uid,
      reason: reason || "",
      preview_only: true,
      requires_explicit_commit: true,
      applied: false
    };
    if (startDay != null) result.start_day = startDay;
    if (endDay != null) result.end_day = endDay;
    result.refusal = { kind: code, uid: uid, reason: result.reason };
    return result;
  }
  function isWorkingDay(calendar, day) {
    if (!calendar) return true;
    if (typeof calendar.isWorkingDay === "function") return !!calendar.isWorkingDay(day);
    var weekdays = calendar.working_weekdays || calendar.workingWeekdays;
    if (!Array.isArray(weekdays) || weekdays.length !== 7) return true;
    var weekday = ((day % 7) + 7) % 7;
    if (!weekdays[weekday]) return false;
    var holidays = calendar.holidays;
    if (!holidays) return true;
    if (typeof holidays.has === "function") return !holidays.has(day);
    if (Array.isArray(holidays)) return holidays.indexOf(day) === -1;
    return true;
  }
  function previewDrag(task, proposedStartDay, proposedEndDay, options) {
    options = options || {};
    var uid = integerIn(options.uid, 1, MAX_U32) ? options.uid : 0;
    if (!isObject(task)) return refusal("invalid_task", uid, "Task is missing");
    var constraint = constraintInfo(task);
    if (!constraint.supported) {
      return refusal("unsupported_constraint", uid, constraint.reason);
    }
    if (!integerIn(proposedStartDay, -MAX_DAY, MAX_DAY) ||
        !integerIn(proposedEndDay, -MAX_DAY, MAX_DAY) ||
        proposedEndDay < proposedStartDay) {
      return refusal("invalid_range", uid, "Proposed drag span is invalid", proposedStartDay, proposedEndDay);
    }
    var check = typeof options.isWorkingDay === "function" ? options.isWorkingDay : null;
    if (check && !check(proposedStartDay)) {
      return refusal("non_working_start", uid, "Drag cannot start on a non-working day",
        proposedStartDay, proposedEndDay);
    }
    if (!check && options.calendar && !isWorkingDay(options.calendar, proposedStartDay)) {
      return refusal("non_working_start", uid, "Drag cannot start on a non-working day",
        proposedStartDay, proposedEndDay);
    }
    var preview = {
      task_uid: uid,
      start_day: proposedStartDay,
      end_day: proposedEndDay,
      preview_only: true,
      requires_explicit_commit: true,
      applied: false
    };
    return {
      ok: true,
      refused: false,
      task_uid: uid,
      start_day: proposedStartDay,
      end_day: proposedEndDay,
      preview_only: true,
      requires_explicit_commit: true,
      applied: false,
      preview: preview
    };
  }
  function refusalMessage(result) {
    if (!result || !result.refused) return "";
    if (result.code === "unsupported_constraint") {
      return "Cannot move this task: its scheduling constraint (" +
        (result.reason || "unsupported") +
        ") is not supported for drag preview. No dates were changed.";
    }
    if (result.code === "non_working_start") {
      return "Cannot move this task: the proposed start is a non-working day. No dates were changed.";
    }
    if (result.code === "invalid_range") {
      return "Cannot move this task: the proposed span is invalid. No dates were changed.";
    }
    return "Cannot move this task: " + (result.reason || "the preview was refused") +
      ". No dates were changed.";
  }

  var api = root.ProjectGanttGeometry;
  if (!api) return;
  api.dateToGanttDay = dateToGanttDay;
  api.constraintInfo = constraintInfo;
  api.previewDrag = previewDrag;
  api.refusalMessage = refusalMessage;
  api.signedLag = signedLag;
})(typeof window !== "undefined" ? window : globalThis);
