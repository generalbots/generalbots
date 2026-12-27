// #4303 — one explicit deadline contract for New task, Edit task, read and list.
//
// Wire states of a task deadline:
// * no deadline: `due_date` is null/omitted, `due_all_day` false,
//   `due_date_only` null;
// * all-day: `due_date` is the end of the civil day in `due_timezone`, plus
//   `due_all_day = true` and `due_date_only = "YYYY-MM-DD"`;
// * timed: `due_date` is a UTC instant, `due_all_day = false`, no date-only.
//
// The server stores instants unambiguously; the UI keeps the civil date for
// all-day work and the local wall-clock input for timed work, sending the IANA
// zone with every deadline write so the end-of-day boundary is explicit.
"use strict";

(function (global) {
  function T(key, fallback, params) {
    return typeof global.gbT === "function" ? global.gbT(key, fallback, params || {}) : fallback;
  }

  function pad(value) {
    return value < 10 ? "0" + value : String(value);
  }

  function dt() {
    return global.GBDateTime || {};
  }

  function currentZone() {
    try {
      return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    } catch (_error) {
      return "UTC";
    }
  }

  function dateInZone(iso, timeZone) {
    var date = new Date(iso);
    if (isNaN(date.getTime())) return "";
    try {
      var parts = new Intl.DateTimeFormat("en-US", {
        timeZone: timeZone || currentZone(),
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
      }).formatToParts(date);
      var out = {};
      parts.forEach(function (part) {
        if (part.type !== "literal") out[part.type] = part.value;
      });
      if (out.year && out.month && out.day) return out.year + "-" + out.month + "-" + out.day;
    } catch (_error) {
      // Fall through to the date-only helper below.
    }
    if (typeof dt().dateOnly === "function") return dt().dateOnly(iso);
    return String(iso).slice(0, 10);
  }

  function toDatetimeLocal(iso) {
    if (!iso) return "";
    if (typeof dt().kindOf === "function" && dt().kindOf(iso) === "date") return toDateInput(iso);
    if (typeof dt().toInputValue === "function") {
      var value = dt().toInputValue(iso);
      if (value) return value;
    }
    var date = new Date(iso);
    if (isNaN(date.getTime())) return "";
    return (
      date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
      "T" + pad(date.getHours()) + ":" + pad(date.getMinutes())
    );
  }

  function toDateInput(value) {
    if (!value) return "";
    if (typeof dt().dateOnly === "function") {
      var direct = dt().dateOnly(value);
      if (direct) return direct;
    }
    var date = new Date(value);
    if (isNaN(date.getTime())) return "";
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate());
  }

  function normalizeDateOnly(value) {
    if (typeof value !== "string") return null;
    var raw = value.trim();
    if (!/^\d{4}-\d{2}-\d{2}$/.test(raw)) return null;
    var parts = raw.split("-").map(Number);
    var probe = new Date(parts[0], parts[1] - 1, parts[2], 12, 0, 0, 0);
    if (
      probe.getFullYear() !== parts[0] ||
      probe.getMonth() !== parts[1] - 1 ||
      probe.getDate() !== parts[2]
    ) {
      return null;
    }
    return raw;
  }

  function normalizeLocalInstant(value) {
    if (typeof value !== "string") return null;
    var text = value.trim();
    var match = /^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2}))?$/.exec(text);
    if (!match) return null;
    var year = Number(match[1]);
    var month = Number(match[2]);
    var day = Number(match[3]);
    var hour = Number(match[4]);
    var minute = Number(match[5]);
    var second = Number(match[6] || 0);
    if (hour > 23 || minute > 59 || second > 59) return null;
    if (!normalizeDateOnly(match[1] + "-" + match[2] + "-" + match[3])) return null;
    var date = new Date(year, month - 1, day, hour, minute, second, 0);
    if (isNaN(date.getTime())) return null;
    // Local datetime inputs can name a wall time skipped by a daylight-saving
    // transition. Date normalizes those values forward; reject them instead
    // of silently saving a different deadline than the user entered.
    if (date.getFullYear() !== year || date.getMonth() !== month - 1 || date.getDate() !== day ||
        date.getHours() !== hour || date.getMinutes() !== minute || date.getSeconds() !== second) return null;
    return date.toISOString();
  }

  function serializeDueInput(value, kind) {
    if (!value) return null;
    if (kind === "date") {
      var dateOnly = normalizeDateOnly(value);
      if (dateOnly) return dateOnly;
      if (typeof dt().fromInputValue === "function") return dt().fromInputValue(value, "date");
      return null;
    }
    if (typeof dt().kindOf === "function" && dt().kindOf(value) === "wall") {
      return normalizeLocalInstant(value);
    }
    if (typeof dt().fromInputValue === "function") {
      var fromHelper = dt().fromInputValue(value, "instant");
      if (fromHelper) return fromHelper;
    }
    return normalizeLocalInstant(value);
  }

  function deadlineFromTask(task) {
    if (!task) return { kind: "", value: "", allDay: false, timezone: "" };
    var timezone = task.due_timezone || "";
    var dateOnly = task.due_date_only || "";
    var allDay = task.due_all_day === true || (!task.due_date && !!dateOnly);
    if (!allDay && task.due_date && typeof dt().kindOf === "function" && dt().kindOf(task.due_date) === "date") {
      allDay = true;
    }
    if (allDay) {
      var date = dateOnly || (task.due_date ? dateInZone(task.due_date, timezone || currentZone()) : "");
      return { kind: date ? "date" : "", value: date, allDay: true, timezone: timezone };
    }
    if (task.due_date) {
      return { kind: "instant", value: toDatetimeLocal(task.due_date), allDay: false, timezone: timezone };
    }
    return { kind: "", value: "", allDay: false, timezone: timezone };
  }

  function deadlinePayload(value, allDay) {
    if (!value) return { due_date: null };
    if (allDay) {
      var date = serializeDueInput(value, "date");
      if (!date) return null;
      return { due_date: date, due_all_day: true, due_timezone: currentZone() };
    }
    var instant = serializeDueInput(value, "instant");
    if (!instant) return null;
    return { due_date: instant, due_all_day: false, due_timezone: currentZone() };
  }

  function syncDueInputKind(dueId, allDayId) {
    var field = document.getElementById(dueId || "task-edit-due");
    var allDay = document.getElementById(allDayId || "task-edit-all-day");
    if (!field || !allDay) return;
    if (allDay.checked) {
      var day = field.value ? toDateInput(field.value) : toDateInput(new Date());
      field.type = "date";
      field.value = day;
      return;
    }
    var previous = field.value;
    field.type = "datetime-local";
    if (previous && previous.length === 10) field.value = previous + "T09:00";
  }

  function bindAllDayToggle(dueId, allDayId) {
    var allDay = document.getElementById(allDayId || "task-edit-all-day");
    if (!allDay || allDay.dataset.gbDeadlineBound === "1") return;
    allDay.dataset.gbDeadlineBound = "1";
    allDay.addEventListener("change", function () {
      syncDueInputKind(dueId, allDayId);
    });
  }

  function applyToForm(task, dueId, allDayId) {
    var due = document.getElementById(dueId || "task-edit-due");
    var allDay = document.getElementById(allDayId || "task-edit-all-day");
    var state = deadlineFromTask(task);
    if (allDay) allDay.checked = state.kind === "date";
    if (due) {
      due.type = state.kind === "date" ? "date" : "datetime-local";
      due.value = state.value || "";
      due.removeAttribute("aria-invalid");
    }
    bindAllDayToggle(dueId, allDayId);
  }

  function resetForm(dueId, allDayId) {
    var due = document.getElementById(dueId || "task-edit-due");
    var allDay = document.getElementById(allDayId || "task-edit-all-day");
    if (allDay) {
      allDay.checked = false;
      allDay.removeAttribute("aria-invalid");
    }
    if (due) {
      due.type = "datetime-local";
      due.value = "";
      due.removeAttribute("aria-invalid");
    }
    bindAllDayToggle(dueId, allDayId);
  }

  function bodyOf(source) {
    return source && source.body ? source.body : (source || {});
  }

  function fieldOf(source) {
    return bodyOf(source).field || "";
  }

  function errorMessage(source, fallback) {
    var body = bodyOf(source);
    var field = body.field || "";
    var raw = body.error || body.message || body.detail;
    if (raw && typeof raw === "object") raw = raw.message || raw.error || "";
    var detail = typeof raw === "string" ? raw : "";
    if (field === "due_date" || /invalid due date|unknown time zone/i.test(detail)) {
      return T("tasks-due-date-invalid", "Enter a valid due date.");
    }
    if (field === "assignee_id" || /assignee/i.test(detail)) {
      return T("tasks-assignee-invalid", "Choose an active person from this workspace.");
    }
    if (detail) return detail;
    if (source && source.status) return (fallback || "") + " (" + source.status + ")";
    return fallback || "";
  }

  function describeTaskDeadline(task) {
    var state = deadlineFromTask(task);
    if (!state.kind) return T("tasks-no-due-date", "No due date");
    if (state.kind === "date") return state.value;
    if (typeof dt().formatInstant === "function") return dt().formatInstant(task.due_date);
    return String(task && task.due_date ? task.due_date : state.value);
  }

  global.GBTasksDeadline = {
    applyToForm: applyToForm,
    describeTaskDeadline: describeTaskDeadline,
    deadlineFromTask: deadlineFromTask,
    errorMessage: errorMessage,
    fieldOf: fieldOf,
    payload: deadlinePayload,
    resetForm: resetForm,
    serializeDueInput: serializeDueInput,
    syncDueInputKind: syncDueInputKind,
    toDateInput: toDateInput,
    toDatetimeLocal: toDatetimeLocal,
  };
  global.toDatetimeLocal = toDatetimeLocal;
  global.toDateInput = toDateInput;
  global.syncDueInputKind = syncDueInputKind;
  global.serializeDueInput = serializeDueInput;
})(typeof window !== "undefined" ? window : globalThis);
