"use strict";

/* #3680 — shared Calendar helpers that resolve real event data and the
   recorded timezone for the review inspector, recurrence scope writes and
   undo. Pure helpers only: no fetch happens here. */
(function (window) {
  if (window.CalendarRecurrence) return;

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

  function calendarRecord(calendarId) {
    if (!calendarId) return null;
    var calendars = state().calendars;
    if (Array.isArray(calendars)) {
      var found = calendars.filter(function (row) {
        return row && String(row.id) === String(calendarId);
      })[0];
      if (found) return found;
    }
    if (window.CalendarSelect && typeof window.CalendarSelect.calendar === "function") {
      return window.CalendarSelect.calendar(calendarId);
    }
    return null;
  }

  function calendarTimezone(calendarId) {
    if (!calendarId) return "";
    if (window.CalendarSelect && typeof window.CalendarSelect.timezoneFor === "function") {
      var fromSelect = window.CalendarSelect.timezoneFor(calendarId);
      if (fromSelect) return String(fromSelect);
    }
    var record = calendarRecord(calendarId);
    return record && record.timezone ? String(record.timezone) : "";
  }

  function eventTimezone(event, options) {
    var actual = resolveEvent(options || { event: event });
    var candidates = [
      actual && actual.timezone,
      event && event.timezone,
      options && options.timezone,
      calendarTimezone((actual && actual.calendar_id) || (event && event.calendar_id) ||
        (options && options.calendarId))
    ];
    for (var i = 0; i < candidates.length; i += 1) {
      if (candidates[i] && String(candidates[i]).trim()) return String(candidates[i]).trim();
    }
    return resolvedTimeZone();
  }

  function resolveEvent(options) {
    options = options || {};
    var id = (options.event && options.event.id) || options.eventId || "";
    var actual = eventById(id);
    if (actual) return actual;
    return options.event || null;
  }

  function attendeesFor(options) {
    options = options || {};
    var actual = resolveEvent(options);
    var raw = null;
    if (actual && Array.isArray(actual.attendees)) raw = actual.attendees;
    else if (Array.isArray(options.attendees)) raw = options.attendees;
    else if (options.event && Array.isArray(options.event.attendees)) raw = options.event.attendees;
    if (typeof raw === "string") {
      raw = raw.split(/[,;\n]/);
    }
    if (!Array.isArray(raw)) return [];
    var seen = {};
    var out = [];
    raw.forEach(function (value) {
      var email = String(value == null ? "" : value).trim().toLowerCase();
      if (!email || seen[email]) return;
      seen[email] = true;
      out.push(email);
    });
    return out;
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

  function isRecurring(event) {
    if (!event) return false;
    if (event.recurrence_id) return true;
    var rule = event.recurrence || event.recurrence_rule;
    return !!(rule && String(rule).trim());
  }

  function conflictsFor(start, end, excludeId) {
    var s = new Date(start).getTime();
    var e = new Date(end).getTime();
    if (!isFinite(s) || !isFinite(e) || e <= s) return [];
    var events = Array.isArray(state().events) ? state().events : [];
    return events.filter(function (row) {
      if (!row || (excludeId && String(row.id) === String(excludeId))) return false;
      if (String(row.status || "").toLowerCase() === "cancelled") return false;
      var rs = new Date(row.start_time).getTime();
      var re = new Date(row.end_time).getTime();
      if (!isFinite(rs) || !isFinite(re)) return false;
      return s < re && e > rs;
    });
  }

  function decoratePayload(payload, event, originalStart, scope) {
    if (!payload) return payload;
    var tz = eventTimezone(event || {}, { event: event });
    if (tz) payload.timezone = tz;
    if (isRecurring(event)) {
      var chosen = scope || "series";
      payload.recurrence_scope = chosen;
      if (chosen === "instance") {
        payload.recurrence_original_start = (event && event.recurrence_original_start) ||
          originalStart || (event && event.start_time);
      }
    }
    return payload;
  }

  window.CalendarRecurrence = {
    eventById: eventById,
    resolveEvent: resolveEvent,
    attendeesFor: attendeesFor,
    organizerFor: organizerFor,
    isRecurring: isRecurring,
    conflictsFor: conflictsFor,
    resolvedTimeZone: resolvedTimeZone,
    eventTimezone: eventTimezone,
    calendarTimezone: calendarTimezone,
    decoratePayload: decoratePayload
  };
})(window);
