"use strict";

/* #3680 — shared review/confirm inspector for Calendar direct manipulation
   (drag, resize, keyboard, edit form, quick create). Opening it only renders
   a narrow local-time/timezone/organizer/participant-impact summary; no PUT,
   POST or invitation is sent until the person confirms. Recurring events get
   an explicit instance-vs-series choice, and the recorded timezone drives the
   old/proposed local times. */
(function (window, document) {
  if (window.CalendarReview) return;
  var pending = null;
  var lastOptions = null;
  var lastScopeValue = null;
  var lastDecision = null;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    return fallback;
  }

  function state() {
    return window.__calCS || {};
  }

  function eventById(id) {
    if (!id) return null;
    var events = state().events;
    if (!Array.isArray(events)) return null;
    return events.filter(function (row) {
      return row && String(row.id) === String(id);
    })[0] || null;
  }

  function resolveEvent(options) {
    options = options || {};
    var id = (options.event && options.event.id) || options.eventId || "";
    return eventById(id) || options.event || null;
  }

  function localTime(value, timeZone) {
    if (!value) return "—";
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    try {
      return new Intl.DateTimeFormat(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
        timeZone: timeZone || undefined
      }).format(date);
    } catch (error) {
      return date.toLocaleString();
    }
  }

  function timeRange(start, end, zone, viewerZone) {
    var primary = localTime(start, zone) + " – " + localTime(end, zone);
    if (!viewerZone || viewerZone === zone) return primary;
    return primary + " (" + viewerZone + ": " +
      localTime(start, viewerZone) + " – " + localTime(end, viewerZone) + ")";
  }

  function resolvedTimeZone() {
    try {
      if (window.GBDateTime && typeof window.GBDateTime.timeZoneName === "function") {
        var zone = window.GBDateTime.timeZoneName(new Date());
        if (zone) return zone;
      }
      if (window.Intl && Intl.DateTimeFormat) {
        var name = Intl.DateTimeFormat().resolvedOptions().timeZone;
        if (name) return name;
      }
    } catch (error) { /* fall through */ }
    return "UTC";
  }

  function calendarTimezone(calendarId) {
    if (!calendarId) return "";
    if (window.CalendarSelect && typeof window.CalendarSelect.timezoneFor === "function") {
      var fromSelect = window.CalendarSelect.timezoneFor(calendarId);
      if (fromSelect) return String(fromSelect);
    }
    if (window.CalendarPermissions && typeof window.CalendarPermissions.timezoneFor === "function") {
      var fromPermissions = window.CalendarPermissions.timezoneFor(calendarId);
      if (fromPermissions) return String(fromPermissions);
    }
    var calendars = state().calendars;
    if (Array.isArray(calendars)) {
      var found = calendars.filter(function (row) {
        return row && String(row.id) === String(calendarId);
      })[0];
      if (found && found.timezone) return String(found.timezone);
    }
    return "";
  }

  function timezoneFor(options) {
    options = options || {};
    var actual = resolveEvent(options);
    var candidates = [
      actual && actual.timezone,
      options.event && options.event.timezone,
      options.timezone,
      calendarTimezone((actual && actual.calendar_id) ||
        (options.event && options.event.calendar_id) || options.calendarId)
    ];
    for (var i = 0; i < candidates.length; i += 1) {
      if (candidates[i] && String(candidates[i]).trim()) {
        return String(candidates[i]).trim();
      }
    }
    return resolvedTimeZone();
  }

  function organizerFor(options) {
    options = options || {};
    var actual = resolveEvent(options);
    var candidates = [
      actual && actual.organizer,
      options.organizer,
      options.event && options.event.organizer
    ];
    for (var i = 0; i < candidates.length; i += 1) {
      var value = String(candidates[i] == null ? "" : candidates[i]).trim();
      if (value && value.toLowerCase() !== "user") return value;
    }
    return t("calendar-review-organizer-unknown", "Not specified");
  }

  function attendeesFor(options) {
    options = options || {};
    var actual = resolveEvent(options);
    var raw = null;
    if (actual && Array.isArray(actual.attendees)) raw = actual.attendees;
    else if (Array.isArray(options.attendees)) raw = options.attendees;
    else if (options.event && Array.isArray(options.event.attendees)) raw = options.event.attendees;
    if (typeof raw === "string") raw = raw.split(/[,;\n]/);
    if (!Array.isArray(raw)) return [];
    var seen = {};
    var list = [];
    raw.forEach(function (value) {
      var email = String(value == null ? "" : value).trim().toLowerCase();
      if (!email || seen[email]) return;
      seen[email] = true;
      list.push(email);
    });
    return list;
  }

  function isRecurring(options) {
    var actual = resolveEvent(options);
    var event = actual || (options && options.event) || null;
    if (!event) return false;
    if (event.recurrence_id) return true;
    var rule = event.recurrence || event.recurrence_rule;
    return !!(rule && String(rule).trim());
  }

  function conflictCount(options) {
    var after = options && options.after;
    if (!after || !after.start || !after.end) return 0;
    var start = new Date(after.start).getTime();
    var end = new Date(after.end).getTime();
    if (!isFinite(start) || !isFinite(end) || end <= start) return 0;
    var actual = resolveEvent(options);
    var excludeId = actual && actual.id;
    var events = Array.isArray(state().events) ? state().events : [];
    return events.filter(function (row) {
      if (!row || (excludeId && String(row.id) === String(excludeId))) return false;
      if (String(row.status || "").toLowerCase() === "cancelled") return false;
      var rowStart = new Date(row.start_time).getTime();
      var rowEnd = new Date(row.end_time).getTime();
      if (!isFinite(rowStart) || !isFinite(rowEnd)) return false;
      return start < rowEnd && end > rowStart;
    }).length;
  }

  function close(result) {
    var overlay = document.getElementById("calendar-review-inspector");
    if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
    var resolve = pending;
    pending = null;
    if (resolve) resolve(!!result);
  }

  function open(options) {
    if (!options) return Promise.resolve(false);
    lastOptions = options;
    lastScopeValue = null;
    lastDecision = null;
    if (pending) close(false);
    var overlay = document.getElementById("calendar-review-inspector");
    if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
    overlay = document.createElement("div");
    overlay.id = "calendar-review-inspector";
    overlay.className = "calendar-review-inspector";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-labelledby", "calendar-review-title");
    overlay.setAttribute("data-action", String(options.action || "change"));

    var card = document.createElement("div");
    card.className = "calendar-review-card";
    var title = document.createElement("h3");
    title.id = "calendar-review-title";
    title.textContent = t("calendar-review-title", "Review calendar change");
    var hint = document.createElement("p");
    hint.className = "calendar-review-hint";
    hint.textContent = t("calendar-review-no-send", "Nothing is saved or sent until you confirm.");

    var list = document.createElement("dl");
    list.className = "calendar-review-times";
    var zone = timezoneFor(options);
    var viewerZone = resolvedTimeZone();
    var before = options.before || null;
    var after = options.after || null;
    var rows = [];
    var zoneSuffix = viewerZone && viewerZone !== zone
      ? " · " + t("calendar-review-viewer-timezone", "Viewer: {timezone}", { timezone: viewerZone })
      : "";
    if (before && (before.start || before.end)) {
      rows.push([
        t("calendar-review-old-time", "Previous time"),
        timeRange(before.start, before.end, zone, viewerZone)
      ]);
    }
    if (after && (after.start || after.end)) {
      rows.push([
        t("calendar-review-proposed-time", "Proposed time"),
        timeRange(after.start, after.end, zone, viewerZone)
      ]);
    }
    rows.push([
      t("calendar-review-timezone", "Time zone: {timezone}", { timezone: zone }),
      zone + zoneSuffix
    ]);
    rows.push([
      t("calendar-review-organizer", "Organizer: {organizer}", { organizer: organizerFor(options) }),
      organizerFor(options)
    ]);
    var attendees = attendeesFor(options);
    var guests = attendees.length;
    if (guests > 0) {
      rows.push([
        t("calendar-review-participants", "Participants"),
        attendees.join(", ")
      ]);
    }
    rows.push([
      t("calendar-review-attendees-label", "Attendee impact"),
      guests > 0
        ? t("calendar-review-attendees", "Attendee impact: {count} guest(s) will be notified if you choose to send.", { count: guests })
        : t("calendar-review-attendees-none", "No guests are affected.")
    ]);
    var conflicts = conflictCount(options);
    if (conflicts > 0) {
      rows.push([
        t("calendar-review-conflicts-label", "Conflicts"),
        t("calendar-review-conflicts", "Overlaps with {count} existing event(s).", { count: conflicts })
      ]);
    }
    var actual = resolveEvent(options);
    overlay.setAttribute("data-event-id", String((actual && actual.id) || ""));
    overlay.setAttribute("data-timezone", zone);
    overlay.setAttribute("data-attendee-count", String(guests));
    overlay.setAttribute("data-conflict-count", String(conflicts));
    rows.forEach(function (row) {
      var dt = document.createElement("dt");
      dt.textContent = row[0];
      var dd = document.createElement("dd");
      dd.textContent = row[1];
      list.appendChild(dt);
      list.appendChild(dd);
    });
    card.appendChild(title);
    card.appendChild(hint);
    card.appendChild(list);

    var scopeSelect = null;
    if (options.action !== "create" && isRecurring(options)) {
      var scopeField = document.createElement("label");
      scopeField.className = "calendar-review-scope-field";
      var scopeLabel = document.createElement("span");
      scopeLabel.textContent = t("calendar-review-scope", "Apply change to");
      scopeSelect = document.createElement("select");
      scopeSelect.className = "calendar-review-scope";
      scopeSelect.setAttribute("data-recurrence-scope", "1");
      var instanceOption = document.createElement("option");
      instanceOption.value = "instance";
      instanceOption.textContent = t("calendar-review-scope-instance", "This occurrence only");
      var seriesOption = document.createElement("option");
      seriesOption.value = "series";
      seriesOption.textContent = t("calendar-review-scope-series", "All occurrences in the series");
      scopeSelect.appendChild(instanceOption);
      scopeSelect.appendChild(seriesOption);
      scopeSelect.value = options.recurrenceScope === "series" ? "series" : "instance";
      scopeField.appendChild(scopeLabel);
      scopeField.appendChild(scopeSelect);
      card.appendChild(scopeField);
    }

    var actions = document.createElement("div");
    actions.className = "calendar-review-actions";
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn-secondary calendar-review-cancel";
    cancel.textContent = t("calendar-review-cancel", "Keep current");
    var confirm = document.createElement("button");
    confirm.type = "button";
    confirm.className = "btn-primary calendar-review-confirm";
    confirm.textContent = t("calendar-review-confirm", "Confirm change");
    cancel.addEventListener("click", function () {
      lastScopeValue = null;
      lastDecision = null;
      close(false);
    });
    confirm.addEventListener("click", function () {
      lastScopeValue = scopeSelect ? scopeSelect.value : "series";
      lastDecision = {
        scope: lastScopeValue,
        timezone: zone,
        attendees: attendees,
        organizer: organizerFor(options),
        conflicts: conflicts
      };
      close(true);
    });
    actions.appendChild(cancel);
    actions.appendChild(confirm);

    card.appendChild(actions);
    overlay.appendChild(card);
    (document.body || document.documentElement).appendChild(overlay);
    overlay.addEventListener("click", function (event) {
      if (event.target === overlay) {
        lastScopeValue = null;
        lastDecision = null;
        close(false);
      }
    });
    overlay.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        lastScopeValue = null;
        lastDecision = null;
        close(false);
      }
    });
    if (typeof confirm.focus === "function") confirm.focus();
    return new Promise(function (resolve) { pending = resolve; });
  }

  function request(options) {
    var event = options && options.event;
    if (event && window.CalendarPermissions &&
        typeof window.CalendarPermissions.isReadOnly === "function" &&
        window.CalendarPermissions.isReadOnly(event.calendar_id)) {
      var message = window.CalendarPermissions.reason
        ? window.CalendarPermissions.reason()
        : t("calendar-read-only-reason", "This calendar is shared read-only. You can view events but not change them.");
      var status = document.getElementById("calendar-a11y-status");
      if (status) status.textContent = message;
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(t("nav-calendar", "Calendar"), message, "warning");
      }
      return Promise.resolve(false);
    }
    return open(options);
  }

  window.CalendarReview = {
    open: open,
    request: request,
    confirm: request,
    close: close,
    isOpen: function () { return !!pending; },
    lastOptions: function () { return lastOptions; },
    lastScope: function () { return lastScopeValue; },
    lastDecision: function () { return lastDecision; },
    timezoneFor: timezoneFor,
    attendeesFor: attendeesFor,
    conflictCount: conflictCount
  };
})(window, document);
