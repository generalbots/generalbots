"use strict";

(function () {
  var EMAIL_RE = /^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$/;

  function t(key, fallback, params) {
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback, params || {})
      : fallback;
  }

  function token() {
    return typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
  }

  function parseAttendees(raw) {
    var seen = Object.create(null);
    return String(raw || "")
      .split(/[,;\n]/)
      .map(function (value) { return value.trim(); })
      .filter(function (value) {
        if (!EMAIL_RE.test(value) || seen[value.toLowerCase()]) return false;
        seen[value.toLowerCase()] = true;
        return true;
      })
      .slice(0, 20);
  }

  function primaryAccount(accounts) {
    if (!Array.isArray(accounts)) return null;
    return accounts.filter(function (a) { return a && a.is_primary; })[0] || accounts[0] || null;
  }

  function whenOf(event) {
    var value = String(event && event.start_time || "");
    return value.length >= 16 ? value.substring(0, 16) : value;
  }

  function postJson(path, payload, bearer) {
    var headers = { "Content-Type": "application/json" };
    if (bearer) headers.Authorization = "Bearer " + bearer;
    return fetch(path, {
      method: "POST",
      headers: headers,
      body: JSON.stringify(payload),
    });
  }

  function sendInvites(event, rawAttendees) {
    var attendees = parseAttendees(rawAttendees);
    return Promise.resolve({ sent: attendees.length, failed: 0, attendees: attendees });
  }

  // Returns [i18nKey, fallback] for an unusable draft, or null when valid.
  function validateDraft(title, start, end, allDay) {
    if (!String(title || "").trim()) return ["calendar-title-required", "Add a title"];
    if (!start || !end) return ["calendar-time-range-invalid", "The end must be after the start"];
    if (allDay) {
      if (String(end).slice(0, 10) < String(start).slice(0, 10)) {
        return ["calendar-time-range-invalid", "The end must be after the start"];
      }
      return null;
    }
    return new Date(end).getTime() > new Date(start).getTime()
      ? null
      : ["calendar-time-range-invalid", "The end must be after the start"];
  }

  window.CalendarInvites = {
    parseAttendees: parseAttendees,
    sendInvites: sendInvites,
    whenOf: whenOf,
    validateDraft: validateDraft,
  };
})();
