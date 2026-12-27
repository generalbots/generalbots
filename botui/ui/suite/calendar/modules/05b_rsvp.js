"use strict";

// #3212 — attendee/RSVP state for the event popup.
//
// The event list (`GET /api/calendar/events`) carries the guest addresses and
// the organizer, but not each person's answer; that lives in
// `calendar_event_attendees` and is read per event. Everything below is pure
// except the two cached reads (`currentEmail`, `loadCalendars`), so the popup
// state is testable without a browser.
(function () {
  var STATUS_KEYS = {
    accepted: ["calendar-rsvp-accepted", "Accepted"],
    declined: ["calendar-rsvp-declined", "Declined"],
    tentative: ["calendar-rsvp-tentative", "Maybe"],
    pending: ["calendar-rsvp-pending", "Pending"],
  };
  var identity = null;
  var calendars = null;

  function t(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function token() {
    try {
      if (window.GBSession && typeof window.GBSession.token === "function") {
        var live = window.GBSession.token();
        if (live) return live;
      }
    } catch (e) { /* core session unavailable */ }
    return typeof window.getGBAccessToken === "function" ? (window.getGBAccessToken() || "") : "";
  }

  function normalizeStatus(raw) {
    var value = String(raw || "").trim().toLowerCase();
    if (value === "accepted" || value === "yes") return "accepted";
    if (value === "declined" || value === "no") return "declined";
    if (value === "tentative" || value === "maybe") return "tentative";
    return "pending";
  }

  function statusLabel(status) {
    var keys = STATUS_KEYS[normalizeStatus(status)] || STATUS_KEYS.pending;
    return t(keys[0], keys[1]);
  }

  function emailFromToken(raw) {
    var parts = String(raw || "").split(".");
    if (parts.length < 2) return "";
    try {
      var claims = JSON.parse(decodeURIComponent(escape(atob(
        parts[1].replace(/-/g, "+").replace(/_/g, "/")))));
      var claim = claims.email || claims.preferred_username || "";
      return claim ? String(claim).trim().toLowerCase() : "";
    } catch (err) {
      console.debug("[calendar] token has no readable email claim", err);
      return "";
    }
  }

  /** The signed-in address: JWT claim first, `/api/auth/me` as the fallback. */
  function currentEmail() {
    if (identity) return identity;
    var fromToken = emailFromToken(token());
    if (fromToken) {
      identity = Promise.resolve(fromToken);
      return identity;
    }
    identity = fetch("/api/auth/me", { headers: authHeaders() })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (user) {
        return String((user && user.email) || "").trim().toLowerCase();
      })
      .catch(function (err) {
        console.debug("[calendar] current user unavailable", err);
        return "";
      });
    return identity;
  }

  function authHeaders() {
    var token = token();
    return token ? { Authorization: "Bearer " + token } : {};
  }

  /** Calendar display name; "" while unknown so the popup never shows a UUID. */
  function calendarName(id) {
    if (!calendars || !id) return "";
    return calendars[String(id).toLowerCase()] || "";
  }

  function loadCalendars() {
    if (calendars) return Promise.resolve(calendars);
    return fetch("/api/calendar/calendars", { headers: authHeaders() })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        calendars = {};
        var list = Array.isArray(data) ? data
            : ((data && Array.isArray(data.calendars)) ? data.calendars : []);
        list.forEach(function (cal) {
          if (cal && cal.id) calendars[String(cal.id).toLowerCase()] = cal.name || "";
        });
        return calendars;
      })
      .catch(function (err) {
        console.debug("[calendar] calendar list unavailable", err);
        calendars = {};
        return calendars;
      });
  }

  /** One row per guest: invited addresses first, then stored-only rows. */
  function rows(event, stored, me) {
    var mine = String(me || "").trim().toLowerCase();
    var byEmail = {};
    (Array.isArray(stored) ? stored : []).forEach(function (row) {
      var email = String((row && row.email) || "").trim().toLowerCase();
      if (email) byEmail[email] = row;
    });
    var invited = (event && Array.isArray(event.attendees)) ? event.attendees : [];
    var order = [];
    invited.forEach(function (raw) {
      var email = String(raw || "").trim().toLowerCase();
      if (email && order.indexOf(email) < 0) order.push(email);
    });
    Object.keys(byEmail).forEach(function (email) {
      if (order.indexOf(email) < 0) order.push(email);
    });
    return order.map(function (email) {
      var row = byEmail[email] || {};
      return {
        email: email,
        name: String(row.name || ""),
        status: normalizeStatus(row.status),
        isSelf: !!mine && email === mine,
      };
    });
  }

  /**
   * Popup state for one event: the guest rows, whether the viewer is a guest,
   * and that guest's own answer. The organizer sees every status and no RSVP
   * control; a guest additionally gets the three answer buttons.
   */
  function render(event, stored, me) {
    var list = rows(event, stored, me);
    var self_ = list.filter(function (row) { return row.isSelf; })[0] || null;
    var html = list.map(function (row) {
      return '<div class="rsvp-row' + (row.isSelf ? " rsvp-row-self" : "") + '">' +
        '<span class="rsvp-name" title="' + escapeHtml(row.email) + '">' +
        escapeHtml(row.name || row.email) + "</span>" +
        '<span class="rsvp-pill rsvp-pill-' + row.status + '">' +
        escapeHtml(statusLabel(row.status)) + "</span></div>";
    }).join("");
    return {
      count: list.length,
      isGuest: !!self_,
      selfStatus: self_ ? self_.status : "",
      html: html,
    };
  }

  function actionsHtml(activeStatus) {
    var active = normalizeStatus(activeStatus);
    function pressed(status) {
      return status === active ? ' aria-pressed="true"' : "";
    }
    // Literal keys so the i18n scanner sees them; the label itself is gbT.
    return [
      '<button type="button" class="rsvp-action btn-primary" data-rsvp-status="accepted"' +
        pressed("accepted") + ' data-i18n="action-accept">' +
        escapeHtml(t("action-accept", "Accept")) + "</button>",
      '<button type="button" class="rsvp-action btn-secondary" data-rsvp-status="tentative"' +
        pressed("tentative") + ' data-i18n="calendar-rsvp-tentative">' +
        escapeHtml(t("calendar-rsvp-tentative", "Maybe")) + "</button>",
      '<button type="button" class="rsvp-action btn-secondary" data-rsvp-status="declined"' +
        pressed("declined") + ' data-i18n="action-decline">' +
        escapeHtml(t("action-decline", "Decline")) + "</button>",
    ].join(" ");
  }

  function calendarHeading(count) {
    return t("calendar-attendees-heading", "Guests") + " (" + count + ")";
  }

  window.CalendarRsvp = {
    normalizeStatus: normalizeStatus,
    statusLabel: statusLabel,
    rows: rows,
    render: render,
    actionsHtml: actionsHtml,
    calendarHeading: calendarHeading,
    calendarName: calendarName,
    loadCalendars: loadCalendars,
    currentEmail: currentEmail,
    emailFromToken: emailFromToken,
  };
})();
