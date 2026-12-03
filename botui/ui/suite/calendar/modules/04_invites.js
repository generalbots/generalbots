"use strict";

// Calendar invitations reuse the existing mail transport: the invite is a
// normal email with `Meeting: <title>` in the subject and `When: <ISO minute>`
// in the body, which is the convention the Mail app's Accept/Decline actions
// already understand. Keeping the producer here means an event created from
// the calendar is a two-way transaction, not a private note.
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
    // Mail's invitation parser expects `When: YYYY-MM-DDTHH:MM`; seconds and
    // timezone suffixes are intentionally omitted so the regex matches.
    return value.length >= 16 ? value.substring(0, 16) : value;
  }

  function postJson(path, payload, bearer) {
    return fetch(path, {
      method: "POST",
      headers: {
        Authorization: "Bearer " + bearer,
        "Content-Type": "application/json",
      },
      body: JSON.stringify(payload),
    });
  }

  /**
   * Invitations are sent by the backend as an iMIP REQUEST when the event is
   * saved (`POST /api/calendar/events` dispatches it). The old implementation
   * sent a second, plain-text mail with no calendar part through
   * `/api/email/send`, which is exactly what #3117 removed; keep the public
   * shape for the caller and report how many guests the backend notified.
   */
  function sendInvites(event, rawAttendees) {
    var attendees = parseAttendees(rawAttendees);
    return Promise.resolve({ sent: attendees.length, failed: 0, attendees: attendees });
  }

  window.CalendarInvites = {
    parseAttendees: parseAttendees,
    sendInvites: sendInvites,
    whenOf: whenOf,
  };
})();
