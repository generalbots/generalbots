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

  function sendInvites(event, rawAttendees) {
    var attendees = parseAttendees(rawAttendees);
    if (!attendees.length) return Promise.resolve({ sent: 0, failed: 0, attendees: [] });
    var bearer = token();
    if (!bearer) return Promise.resolve({ sent: 0, failed: attendees.length, attendees: attendees });
    var title = String(event && event.title || "Meeting");
    var when = whenOf(event);
    var subject = t("calendar-invite-subject", "Meeting: " + title, { title: title });
    var body = t(
      "calendar-invite-body",
      "You are invited to " + title + ".\nWhen: " + when + "\nLocation: " + (event.location || "") + "\nEvent ID: " + (event.id || "") + "\n\nPlease accept or decline this invitation.",
      { title: title, when: when, location: event.location || "", id: event.id || "" }
    );

    return fetch("/api/email/accounts", {
      headers: { Authorization: "Bearer " + bearer },
    })
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (result) {
        var account = primaryAccount(result && (result.data || result.accounts));
        if (!account) return { sent: 0, failed: attendees.length, attendees: attendees };
        var failed = 0;
        return attendees
          .reduce(function (chain, address) {
            return chain.then(function () {
              return postJson("/api/email/send", {
                account_id: String(account.id || ""),
                to: address,
                subject: subject,
                body: body,
                is_html: false,
              }, bearer)
                .then(function (response) { if (!response.ok) failed += 1; })
                .catch(function () { failed += 1; });
            });
          }, Promise.resolve())
          .then(function () {
            return { sent: attendees.length - failed, failed: failed, attendees: attendees };
          });
      })
      .catch(function () {
        return { sent: 0, failed: attendees.length, attendees: attendees };
      });
  }

  window.CalendarInvites = {
    parseAttendees: parseAttendees,
    sendInvites: sendInvites,
    whenOf: whenOf,
  };
})();
