// #4087 — manual recurring tasks: create form, next-three preview, per-date
// exceptions and the series controls in the task editor.
//
// This module decorates the existing New task and Edit task dialogs instead of
// duplicating them. It delegates the one-off path to the original handlers, so
// creating a single task stays one step.
"use strict";

(function (root) {
  var R = root.TasksRecurrence;
  if (!R) return;
  var exceptions = Object.create(null);
  var S = {};
  var FALLBACK_ZONES = [
    "UTC", "America/New_York", "America/Chicago", "America/Denver",
    "America/Los_Angeles", "America/Sao_Paulo", "Europe/London", "Europe/Lisbon",
    "Europe/Paris", "Europe/Berlin", "Europe/Madrid", "Europe/Rome",
    "Africa/Johannesburg", "Asia/Dubai", "Asia/Kolkata", "Asia/Shanghai",
    "Asia/Tokyo", "Asia/Seoul", "Australia/Sydney", "Pacific/Auckland",
  ];

  function T(key, fallback, params) {
    return R.t(key, fallback, params);
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function value(id) {
    var element = byId(id);
    return element ? element.value : "";
  }

  function esc(text) {
    return String(text == null ? "" : text)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function locale() {
    return (document.documentElement && document.documentElement.lang) || root.GB_LOCALE || "en";
  }

  function timezoneList() {
    var zones = [];
    try {
      if (typeof Intl.supportedValuesOf === "function") zones = Intl.supportedValuesOf("timeZone");
    } catch (_error) {
      zones = [];
    }
    if (!zones.length) zones = FALLBACK_ZONES.slice();
    var local = "UTC";
    try {
      local = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    } catch (_error) {
      local = "UTC";
    }
    zones = zones.filter(function (zone, index) {
      return zones.indexOf(zone) === index;
    });
    if (zones.indexOf(local) < 0) zones.unshift(local);
    if (zones.indexOf("UTC") < 0) zones.push("UTC");
    zones.sort(function (a, b) {
      if (a === local) return -1;
      if (b === local) return 1;
      return a.localeCompare(b);
    });
    return zones;
  }

  function fillTimezones() {
    var select = byId("task-create-repeat-timezone");
    if (!select) return;
    select.innerHTML = timezoneList()
      .map(function (zone) {
        return '<option value="' + esc(zone) + '">' + esc(zone) + "</option>";
      })
      .join("");
  }

  function fillWeekdays() {
    var select = byId("task-create-repeat-weekday");
    if (!select) return;
    select.innerHTML = R.weekdayNames(locale())
      .map(function (name, index) {
        return '<option value="' + index + '">' + esc(name) + "</option>";
      })
      .join("");
  }

  function todayLocal() {
    var now = new Date();
    function pad(number) {
      return (number < 10 ? "0" : "") + number;
    }
    return now.getFullYear() + "-" + pad(now.getMonth() + 1) + "-" + pad(now.getDate());
  }

  function isRepeatOn() {
    return value("task-create-repeat") !== "none";
  }

  function toggleRepeatFields() {
    var fields = byId("task-create-repeat-fields");
    if (!fields) return;
    fields.hidden = !isRepeatOn();
    var weekday = byId("task-create-repeat-weekday");
    var monthday = byId("task-create-repeat-monthday");
    var repeat = value("task-create-repeat");
    if (weekday) weekday.closest(".task-repeat-field").hidden = repeat !== "weekly";
    if (monthday) monthday.closest(".task-repeat-field").hidden = repeat !== "monthly";
    var endDate = byId("task-create-repeat-end-date");
    var count = byId("task-create-repeat-count");
    var end = value("task-create-repeat-end");
    if (endDate) endDate.closest(".task-repeat-field").hidden = end !== "until";
    if (count) count.closest(".task-repeat-field").hidden = end !== "count";
  }

  function currentSchedule() {
    return R.normaliseSchedule({
      repeat: value("task-create-repeat"),
      startDate: value("task-create-repeat-start"),
      time: value("task-create-repeat-time"),
      timezone: value("task-create-repeat-timezone"),
      weekday: parseInt(value("task-create-repeat-weekday"), 10),
      monthday: parseInt(value("task-create-repeat-monthday"), 10),
      end: value("task-create-repeat-end"),
      endDate: value("task-create-repeat-end-date"),
      count: parseInt(value("task-create-repeat-count"), 10),
    });
  }

  function formatSlot(slot) {
    try {
      return new Intl.DateTimeFormat(locale(), {
        weekday: "short",
        year: "numeric",
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
        timeZone: slot.timezone,
        timeZoneName: "short",
      }).format(new Date(slot.startUtc));
    } catch (_error) {
      return slot.localDate + " " + slot.localTime + " " + slot.timezone;
    }
  }

  function moveValue(slot) {
    var exception = exceptions[slot.originalStartUtc];
    if (!exception || !exception.movedToUtc) return "";
    var parts = R.localDateTimeParts(exception.movedToUtc, slot.timezone);
    return parts.date + "T" + parts.time;
  }

  function setRule(schedule) {
    var rule = byId("task-create-repeat-rule");
    if (rule) rule.textContent = schedule.repeat === "none" ? "" : R.describeSchedule(schedule, locale());
  }

  function occurrenceRow(slot) {
    var skip = exceptions[slot.originalStartUtc] && exceptions[slot.originalStartUtc].skipped;
    var moved = slot.moved
      ? '<span class="task-occurrence-moved">' +
        esc(T("tasks-repeat-moved", "Moved from { $date }", {
          date: formatSlot({ startUtc: slot.originalStartUtc, timezone: slot.timezone }),
        })) +
        "</span>"
      : "";
    return (
      '<div class="task-occurrence" data-occurrence="' + esc(slot.originalStartUtc) + '">' +
        '<div class="task-occurrence-when">' + esc(formatSlot(slot)) + moved + "</div>" +
        '<label class="task-occurrence-skip">' +
          '<input type="checkbox" data-skip="' + esc(slot.originalStartUtc) + '"' +
          (skip ? " checked" : "") + " /> " +
          esc(T("tasks-repeat-skip", "Skip")) +
        "</label>" +
        '<label class="task-occurrence-move">' +
          "<span>" + esc(T("tasks-repeat-move", "Move to")) + "</span>" +
          '<input type="datetime-local" data-move="' + esc(slot.originalStartUtc) + '" value="' +
          esc(moveValue(slot)) + '" />' +
        "</label>" +
      "</div>"
    );
  }

  function bindOccurrenceRows(schedule) {
    var container = byId("task-create-occurrences");
    if (!container) return;
    container.querySelectorAll("[data-skip]").forEach(function (checkbox) {
      checkbox.addEventListener("change", function () {
        var key = checkbox.getAttribute("data-skip");
        var current = exceptions[key] || {};
        current.skipped = checkbox.checked;
        if (checkbox.checked) delete current.movedToUtc;
        exceptions[key] = current;
        updatePreview();
      });
    });
    container.querySelectorAll("[data-move]").forEach(function (input) {
      input.addEventListener("change", function () {
        var key = input.getAttribute("data-move");
        var movedToUtc = input.value
          ? R.wallTimeToUtcIso(input.value, schedule.timezone)
          : null;
        var current = exceptions[key] || {};
        if (movedToUtc) {
          current.movedToUtc = movedToUtc;
          current.skipped = false;
        } else {
          delete current.movedToUtc;
        }
        exceptions[key] = current;
        updatePreview();
      });
    });
  }

  function updatePreview() {
    var container = byId("task-create-occurrences");
    if (!container) return;
    if (!isRepeatOn()) {
      container.innerHTML = "";
      setRule({ repeat: "none" });
      return;
    }
    var schedule = currentSchedule();
    setRule(schedule);
    if (!schedule.startDate) {
      container.innerHTML = "";
      return;
    }
    var slots = R.preview(schedule, exceptions, 3, Date.now(), 366);
    container.innerHTML = slots.length
      ? slots.map(occurrenceRow).join("")
      : '<div class="task-occurrence-empty">' +
        esc(T("tasks-repeat-empty", "No occurrences in the planning horizon. Check the start date and ending rule.")) +
        "</div>";
    bindOccurrenceRows(schedule);
  }

  function hint(text) {
    var element = byId("task-create-repeat-hint");
    if (element) element.textContent = text || "";
  }

  function resetCreate() {
    exceptions = Object.create(null);
    var start = byId("task-create-repeat-start");
    var time = byId("task-create-repeat-time");
    var weekday = byId("task-create-repeat-weekday");
    var monthday = byId("task-create-repeat-monthday");
    var timezone = byId("task-create-repeat-timezone");
    var end = byId("task-create-repeat-end");
    var repeat = byId("task-create-repeat");
    var today = new Date();
    if (repeat) repeat.value = "none";
    if (start) start.value = todayLocal();
    if (time) time.value = "09:00";
    if (weekday) weekday.value = String(today.getDay());
    if (monthday) monthday.value = String(today.getDate());
    if (timezone) {
      try {
        timezone.value = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
      } catch (_error) {
        timezone.value = "UTC";
      }
    }
    if (end) end.value = "never";
    hint("");
    toggleRepeatFields();
    updatePreview();
  }

  function submitRecurring() {
    var titleInput = byId("task-create-title");
    var button = byId("task-create-submit");
    var title = titleInput ? titleInput.value.trim() : "";
    if (!title) {
      hint(T("tasks-new-task-title-required", "Give the task a title."));
      if (titleInput) titleInput.focus();
      return;
    }
    var schedule = currentSchedule();
    var preview = R.preview(schedule, exceptions, 3, Date.now(), 366);
    if (!preview.length) {
      hint(T("tasks-repeat-required", "Choose at least one occurrence to create."));
      return;
    }
    var assignee = value("task-create-assignee");
    var due = value("task-create-due");
    var allDayField = byId("task-create-all-day");
    var deadlineFields = null;
    if (due) {
      deadlineFields = root.GBTasksDeadline && typeof root.GBTasksDeadline.payload === "function"
        ? root.GBTasksDeadline.payload(due, !!(allDayField && allDayField.checked))
        : null;
      if (!deadlineFields) {
        var dueHint = byId("task-create-due-hint");
        if (dueHint) dueHint.textContent = T("tasks-due-date-invalid", "Enter a valid due date.");
        var dueInput = byId("task-create-due");
        if (dueInput) {
          dueInput.setAttribute("aria-invalid", "true");
          dueInput.focus();
        }
        return;
      }
    }
    if (button) button.disabled = true;
    hint("");
    var dueHintEl = byId("task-create-due-hint");
    if (dueHintEl) dueHintEl.textContent = "";
    R.submitCreate({
      title: title,
      assigneeId: assignee,
      schedule: schedule,
      exceptions: exceptions,
      horizonDays: 90,
      deadlineFields: deadlineFields,
    })
      .then(function (result) {
        if (typeof root.closeTaskCreate === "function") root.closeTaskCreate();
        if (typeof root.showToast === "function") {
          root.showToast(
            T("tasks-repeat-created", "Recurring tasks created: { $count }", { count: result.created }),
            "success",
          );
        }
        if (root.htmx && root.htmx.trigger) root.htmx.trigger(document.body, "taskCreated");
        var keys = Object.keys(result.series.occurrences || {}).sort();
        var first = keys.length ? result.series.occurrences[keys[0]].taskId : null;
        if (first && typeof root.selectTask === "function") root.selectTask(first);
      })
      .catch(function (error) {
        var message = error.created
          ? T("tasks-repeat-partial", "Created { $count } of { $total } occurrences. Retry to finish; created occurrences are not duplicated.", {
            count: error.created,
            total: error.planned || 0,
          })
          : T("tasks-repeat-save-failed", "Could not update the recurring series: { $message }", {
            message: error.message || "",
          });
        hint(message);
      })
      .then(function () {
        if (button) button.disabled = false;
      });
  }

  function wrapCreateFlow() {
    var baseOpen = root.openTaskCreate;
    if (typeof baseOpen === "function" && !baseOpen.__taskRecurrence) {
      var open = function () {
        var result = baseOpen.apply(this, arguments);
        resetCreate();
        return result;
      };
      open.__taskRecurrence = true;
      root.openTaskCreate = open;
    }
    var baseSubmit = root.submitTaskCreate;
    if (typeof baseSubmit === "function" && !baseSubmit.__taskRecurrence) {
      var submit = function () {
        if (!isRepeatOn()) return baseSubmit.apply(this, arguments);
        return submitRecurring();
      };
      submit.__taskRecurrence = true;
      root.submitTaskCreate = submit;
    }
  }

  function bindFields() {
    [
      "task-create-repeat",
      "task-create-repeat-start",
      "task-create-repeat-time",
      "task-create-repeat-weekday",
      "task-create-repeat-monthday",
      "task-create-repeat-timezone",
      "task-create-repeat-end",
      "task-create-repeat-end-date",
      "task-create-repeat-count",
    ].forEach(function (id) {
      var element = byId(id);
      if (!element) return;
      element.addEventListener("change", function () {
        toggleRepeatFields();
        updatePreview();
      });
      element.addEventListener("input", function () {
        if (id !== "task-create-repeat") updatePreview();
      });
    });
  }

  function init() {
    fillTimezones();
    fillWeekdays();
    bindFields();
    wrapCreateFlow();
    toggleRepeatFields();
  }

  S.init = init;
  S.updatePreview = updatePreview;
  S.resetCreate = resetCreate;
  S.T = T;
  S.byId = byId;
  S.value = value;
  S.esc = esc;
  root.TaskRecurrenceUI = S;

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})(typeof window !== "undefined" ? window : globalThis);
