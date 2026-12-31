"use strict";

/*
 * #4828 — pure helpers and bounded preview transport for Project Gantt.
 * Calendar/warning rules mirror the Rust Gantt preview; WASM preview is
 * preferred when available and falls back fail-closed to the local parity
 * preview. No task mutation or network request occurs here.
 */
(function (root) {
  var DEFAULT_TIMEOUT_MS = 1500;
  var WORKER_URL = "/suite/project/project-gantt-wasm-worker.js";
  var WASM_URL = "/suite/js/botooxml.wasm";
  var config = {
    timeoutMs: DEFAULT_TIMEOUT_MS,
    workerUrl: WORKER_URL,
    wasmUrl: WASM_URL
  };
  var wasmState = {
    init: null,
    client: null,
    failed: false
  };

  function doc() {
    return root.document || (typeof document !== "undefined" ? document : null);
  }
  function geometry() { return root.ProjectGanttGeometry || null; }
  function t(key, fallback, params) {
    var text = typeof root.gbT === "function" ? root.gbT(key, fallback, params) : fallback;
    if (text == null || text === "") text = fallback == null ? key : fallback;
    return String(text).replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
      return params && Object.prototype.hasOwnProperty.call(params, name)
        ? String(params[name]) : token;
    });
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function errorWith(code) {
    var error = new Error(code);
    error.code = code;
    return error;
  }
  function clone(value) {
    return value == null ? value : JSON.parse(JSON.stringify(value));
  }
  function taskList() {
    if (Array.isArray(root.currentTasks)) return root.currentTasks;
    var sheet = root.ProjectTaskSheet;
    if (sheet && sheet.state && Array.isArray(sheet.state.tasks)) return sheet.state.tasks;
    return [];
  }
  function findTask(taskId) {
    var id = String(taskId);
    var list = taskList();
    for (var i = 0; i < list.length; i += 1) {
      if (String(list[i] && list[i].id) === id) return list[i];
    }
    return null;
  }
  function projectId() {
    if (root.currentProjectId != null && root.currentProjectId !== "") {
      return String(root.currentProjectId);
    }
    var project = root.currentProjectData;
    return project && project.id != null ? String(project.id) : "";
  }
  function baseRevision() {
    var project = root.currentProjectData;
    if (!project || project.revision == null) return undefined;
    var value = Number(project.revision);
    return isFinite(value) ? value : undefined;
  }
  function dateOnly(value) {
    if (typeof value !== "string") return "";
    var match = value.match(/^\d{4}-\d{2}-\d{2}/);
    return match ? match[0] : "";
  }
  function dateToGanttDay(value) {
    var api = geometry();
    if (api && typeof api.dateToGanttDay === "function") {
      return api.dateToGanttDay(value);
    }
    var text = dateOnly(value);
    if (!text) return null;
    var ms = Date.parse(text + "T00:00:00Z");
    if (!isFinite(ms)) return null;
    return Math.round((ms - Date.UTC(1970, 0, 5)) / 86400000);
  }
  function dateFromGanttDay(day) {
    if (typeof day !== "number" || !isFinite(day)) return "";
    return new Date(Date.UTC(1970, 0, 5) + Math.round(day) * 86400000)
      .toISOString().slice(0, 10);
  }
  var WEEKDAY_NAMES = {
    sun: 0, sunday: 0, mon: 1, monday: 1, tue: 2, tues: 2, tuesday: 2,
    wed: 3, wednesday: 3, thu: 4, thur: 4, thurs: 4, thursday: 4,
    fri: 5, friday: 5, sat: 6, saturday: 6
  };
  function weekdayIndex(entry) {
    if (typeof entry === "number" && isFinite(entry)) {
      var number = Math.round(entry);
      return number === 7 ? 0 : (number >= 0 && number <= 6 ? number : null);
    }
    if (typeof entry !== "string") return null;
    var key = entry.trim().toLowerCase();
    if (Object.prototype.hasOwnProperty.call(WEEKDAY_NAMES, key)) return WEEKDAY_NAMES[key];
    if (/^\d$/.test(key)) return key === "7" ? 0 : Number(key);
    return null;
  }
  function ganttCalendar() {
    var project = root.currentProjectData || {};
    var settings = project.settings || {};
    var declared = settings.working_days != null ? settings.working_days
      : settings.workingDays;
    var weekdays = [false, false, false, false, false, false, false];
    if (declared == null) {
      for (var i = 0; i < 5; i += 1) weekdays[i] = true;
    } else {
      var list = Array.isArray(declared) ? declared : [];
      var any = false;
      list.forEach(function (entry) {
        var jsDay = weekdayIndex(entry);
        if (jsDay == null) return;
        weekdays[(jsDay + 6) % 7] = true;
        any = true;
      });
      if (!any) weekdays = [true, true, true, true, true, true, true];
    }
    var holidays = [];
    var rawHolidays = settings.holidays || [];
    if (Array.isArray(rawHolidays)) {
      rawHolidays.forEach(function (entry) {
        var day = typeof entry === "number" ? entry : dateToGanttDay(entry);
        if (typeof day === "number" && isFinite(day) && holidays.indexOf(day) < 0) {
          holidays.push(day);
        }
      });
    }
    var exceptions = settings.calendar_exceptions || settings.calendarExceptions || [];
    if (Array.isArray(exceptions)) {
      exceptions.forEach(function (entry) {
        if (!entry) return;
        var day = dateToGanttDay(entry.date != null ? entry.date : entry.day);
        if (day == null) return;
        var index = ((day % 7) + 7) % 7;
        if (entry.working) {
          holidays = holidays.filter(function (item) { return item !== day; });
          if (!weekdays[index]) weekdays[index] = true;
        } else if (holidays.indexOf(day) < 0) {
          holidays.push(day);
        }
      });
    }
    holidays.sort(function (a, b) { return a - b; });
    return { working_weekdays: weekdays, holidays: holidays };
  }
  function isWorkingDay(calendar, day) {
    if (!calendar) return true;
    var weekdays = calendar.working_weekdays || calendar.workingWeekdays;
    if (!Array.isArray(weekdays) || weekdays.length !== 7) return true;
    var index = ((day % 7) + 7) % 7;
    if (!weekdays[index]) return false;
    var holidays = calendar.holidays || [];
    return typeof holidays.indexOf !== "function" || holidays.indexOf(day) < 0;
  }
  function taskValue(task, names) {
    for (var i = 0; i < names.length; i += 1) {
      var name = names[i];
      if (task && task[name] != null) return task[name];
      if (task && task.meta && task.meta[name] != null) return task.meta[name];
    }
    return null;
  }
  function taskDays(task, uid) {
    var render = root.ProjectGanttGeometryRender;
    var current = render && typeof render.currentGeometry === "function"
      ? render.currentGeometry() : null;
    if (current && current._rowUids && current._rowUids[uid]) {
      var row = current._rowUids[uid];
      if (row.bar) return { start: row.bar.start_day, end: row.bar.end_day };
      if (row.milestone) return { start: row.milestone.day, end: row.milestone.day };
    }
    var start = dateToGanttDay(taskValue(task, ["start_date", "startDate"]));
    var end = dateToGanttDay(taskValue(task, ["end_date", "endDate", "start_date", "startDate"]));
    if (start == null || end == null || end < start) return null;
    return { start: start, end: end };
  }
  function uidForTask(taskId) {
    var api = geometry();
    var list = taskList();
    var uids = api && typeof api.taskUids === "function" ? api.taskUids(list) : null;
    var uid = uids && uids.byTaskId && uids.byTaskId[String(taskId)];
    if (uid == null) return 0;
    var value = Number(uid);
    return isFinite(value) && value > 0 ? value : 0;
  }
  function warningsFor(task, startDay, endDay, calendar) {
    var warnings = [];
    if (!isWorkingDay(calendar, endDay)) warnings.push("end_day_non_working");
    var kind = taskValue(task, ["constraint_type", "constraintType"]);
    if (String(kind || "") === "must_start_on") {
      var constraintDay = dateToGanttDay(
        taskValue(task, ["constraint_date", "constraintDate"])
      );
      if (constraintDay != null && constraintDay !== startDay) {
        warnings.push("must_start_on_date_differs");
      }
    }
    return warnings;
  }
  function refusalText(code, reason, fallback) {
    var api = geometry();
    if (api && typeof api.refusalMessage === "function" && code) {
      return api.refusalMessage({ refused: true, code: code, reason: reason || "" });
    }
    return reason || fallback || code || t("project-task-update-failed", "Could not save the task change.");
  }
  function codesText(warnings) {
    return (warnings || []).join(", ");
  }
  function shiftedDates(task, days) {
    var startValue = taskValue(task, ["start_date", "startDate"]);
    var endValue = taskValue(task, ["end_date", "endDate", "start_date", "startDate"]);
    var project = root.currentProjectData || {};
    var settings = project.settings || {};
    var calendarApi = root.GBProjectCalendar;
    var scheduleApi = root.GBProjectSchedule;
    if (calendarApi && typeof calendarApi.createCalendar === "function" &&
        scheduleApi && typeof scheduleApi.dayNumber === "function" &&
        typeof scheduleApi.dateFromDay === "function") {
      var calendar = calendarApi.createCalendar({
        working_days: settings.working_days || settings.workingDays,
        holidays: settings.holidays,
        working_windows: settings.working_windows || settings.workingWindows,
        calendar_exceptions: settings.calendar_exceptions || settings.calendarExceptions,
        hours_per_day: settings.hours_per_day || settings.hoursPerDay
      });
      var startDay = scheduleApi.dayNumber(startValue);
      var endDay = scheduleApi.dayNumber(endValue);
      if (isFinite(startDay) && isFinite(endDay)) {
        var duration = Math.max(1, endDay - startDay + 1);
        var newStart = calendar.shift(startDay, days);
        var newEnd = calendar.shift(newStart, duration - 1);
        return {
          startDate: scheduleApi.dateFromDay(newStart),
          endDate: scheduleApi.dateFromDay(newEnd)
        };
      }
    }
    var oldStart = dateToGanttDay(startValue);
    var oldEnd = dateToGanttDay(endValue);
    if (oldStart == null || oldEnd == null) return null;
    return {
      startDate: dateFromGanttDay(oldStart + days),
      endDate: dateFromGanttDay(oldEnd + days)
    };
  }
  function localPreview(task, uid, start, end, calendar) {
    var api = geometry();
    if (!api || typeof api.previewDrag !== "function") {
      return {
        ok: false, refused: true, code: "worker_unavailable",
        uid: uid, reason: "Preview engine is unavailable", applied: false,
        preview_only: true, requires_explicit_commit: true
      };
    }
    return api.previewDrag(task, start, end, { uid: uid, calendar: calendar });
  }
  function wasmReady() {
    if (wasmState.failed) return Promise.reject(errorWith("worker_unavailable"));
    if (wasmState.init) return wasmState.init;
    var clientApi = root.ProjectGanttWasmClient;
    if (!clientApi || typeof clientApi.createWorkerClient !== "function") {
      wasmState.failed = true;
      return Promise.reject(errorWith("worker_unavailable"));
    }
    try {
      wasmState.init = Promise.resolve().then(function () {
        var client = clientApi.createWorkerClient(config.workerUrl, {
          timeoutMs: config.timeoutMs,
          terminateWorker: true
        });
        wasmState.client = client;
        return client.init({ wasmUrl: config.wasmUrl }).then(function () {
          return client;
        });
      }).catch(function (error) {
        wasmState.failed = true;
        wasmState.init = null;
        wasmState.client = null;
        throw error;
      });
    } catch (error) {
      wasmState.failed = true;
      return Promise.reject(error);
    }
    return wasmState.init;
  }
  function bounded(promise) {
    var setTimer = root.setTimeout ||
      (typeof setTimeout === "function" ? setTimeout : null);
    var clearTimer = root.clearTimeout ||
      (typeof clearTimeout === "function" ? clearTimeout : null);
    if (!setTimer || !clearTimer) return Promise.resolve(promise);
    return new Promise(function (resolve, reject) {
      var done = false;
      var timer = setTimer(function () {
        if (done) return;
        done = true;
        reject(errorWith("timeout"));
      }, config.timeoutMs);
      Promise.resolve(promise).then(function (value) {
        if (done) return;
        done = true;
        clearTimer(timer);
        resolve(value);
      }, function (error) {
        if (done) return;
        done = true;
        clearTimer(timer);
        reject(error);
      });
    });
  }
  function previewWithEngine(task, uid, start, end, calendar) {
    var local = localPreview(task, uid, start, end, calendar);
    var clientApi = root.ProjectGanttWasmClient;
    if (!clientApi || typeof clientApi.createWorkerClient !== "function") {
      return Promise.resolve({ result: local, engine: "local" });
    }
    var wasm = bounded(wasmReady().then(function (client) {
      if (!client || typeof client.previewDrag !== "function") {
        throw errorWith("worker_unavailable");
      }
      return client.previewDrag(task, start, end, {
        uid: uid,
        calendar: calendar
      });
    })).then(function (result) {
      if (!result || typeof result !== "object" || result.applied === true) {
        throw errorWith("malformed_encoding");
      }
      return { result: result, engine: "wasm" };
    });
    return wasm.catch(function () {
      return { result: local, engine: "local" };
    });
  }
  function renderWithEngine(schedule, viewRequest) {
    var clientApi = root.ProjectGanttWasmClient;
    if (!clientApi || typeof clientApi.createWorkerClient !== "function") {
      return Promise.reject(errorWith("worker_unavailable"));
    }
    return bounded(wasmReady().then(function (client) {
      if (!client || typeof client.render !== "function") {
        throw errorWith("worker_unavailable");
      }
      return client.render(schedule, viewRequest);
    })).then(function (result) {
      if (!result || typeof result !== "object" || result.ok !== true ||
          !Array.isArray(result.rows)) {
        throw errorWith("malformed_encoding");
      }
      return result;
    });
  }
  function configure(options) {
    var opts = options || {};
    if (opts.timeoutMs != null && isFinite(Number(opts.timeoutMs)) &&
        Number(opts.timeoutMs) > 0) {
      config.timeoutMs = Math.round(Number(opts.timeoutMs));
    }
    if (typeof opts.workerUrl === "string" && opts.workerUrl) {
      config.workerUrl = opts.workerUrl;
    }
    if (typeof opts.wasmUrl === "string" && opts.wasmUrl) {
      config.wasmUrl = opts.wasmUrl;
    }
    wasmState.init = null;
    wasmState.client = null;
    wasmState.failed = false;
    return {
      timeoutMs: config.timeoutMs,
      workerUrl: config.workerUrl,
      wasmUrl: config.wasmUrl
    };
  }
  function resetWasm() {
    wasmState.init = null;
    wasmState.client = null;
    wasmState.failed = false;
  }

  root.ProjectGanttScheduleCore = {
    DEFAULT_TIMEOUT_MS: DEFAULT_TIMEOUT_MS,
    WORKER_URL: WORKER_URL,
    WASM_URL: WASM_URL,
    doc: doc,
    geometry: geometry,
    t: t,
    esc: esc,
    errorWith: errorWith,
    clone: clone,
    taskList: taskList,
    findTask: findTask,
    projectId: projectId,
    baseRevision: baseRevision,
    dateOnly: dateOnly,
    dateToGanttDay: dateToGanttDay,
    dateFromGanttDay: dateFromGanttDay,
    ganttCalendar: ganttCalendar,
    isWorkingDay: isWorkingDay,
    taskValue: taskValue,
    taskDays: taskDays,
    uidForTask: uidForTask,
    warningsFor: warningsFor,
    refusalText: refusalText,
    codesText: codesText,
    shiftedDates: shiftedDates,
    previewWithEngine: previewWithEngine,
    renderWithEngine: renderWithEngine,
    configure: configure,
    resetWasm: resetWasm,
    config: function () {
      return { timeoutMs: config.timeoutMs, workerUrl: config.workerUrl, wasmUrl: config.wasmUrl };
    }
  };
})(typeof window !== "undefined" ? window : globalThis);
