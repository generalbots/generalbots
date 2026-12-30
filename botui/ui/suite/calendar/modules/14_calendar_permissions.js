"use strict";

/* #3680 — calendar share permission is exposed by
   GET /api/calendar/calendars (`permission`, `read_only`). Read-only calendars
   disable write controls and show a localized reason; the server also refuses
   writes with a typed 403 calendar_read_only. */
(function (window, document) {
  if (window.CalendarPermissions) return;
  var permissions = {};
  var timezones = {};
  var loading = null;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    return fallback;
  }

  function authHeaders(extra) {
    if (window.CalendarAuthHeaders) return window.CalendarAuthHeaders(extra);
    var headers = Object.assign({}, extra || {});
    var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }

  function reason() {
    return t("calendar-read-only-reason",
      "This calendar is shared read-only. You can view events but not change them.");
  }

  function remember(list) {
    var rows = Array.isArray(list) ? list : (list && Array.isArray(list.calendars) ? list.calendars : []);
    rows.forEach(function (row) {
      if (!row || !row.id) return;
      var readOnly = row.read_only === true || String(row.permission || "").toLowerCase() === "read";
      permissions[String(row.id)] = readOnly ? "read" : String(row.permission || "owner");
      if (row.timezone) timezones[String(row.id)] = String(row.timezone);
      if (window.CalendarSelect && window.CalendarSelect.permissions) {
        window.CalendarSelect.permissions[String(row.id)] = permissions[String(row.id)];
      }
    });
    return rows;
  }

  function load() {
    if (loading) return loading;
    loading = fetch("/api/calendar/calendars", { credentials: "same-origin", headers: authHeaders() })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (data) {
        var rows = remember(data);
        apply();
        return rows;
      })
      .catch(function () {
        return [];
      })
      .then(function (rows) { loading = null; return rows; });
    return loading;
  }

  function isReadOnly(calendarId) {
    if (!calendarId) return false;
    var id = String(calendarId);
    if (permissions[id] === "read") return true;
    if (!permissions[id] && window.CalendarSelect && window.CalendarSelect.permissions) {
      return window.CalendarSelect.permissions[id] === "read";
    }
    return false;
  }

  function showReason(host) {
    if (!host) return null;
    var line = host.querySelector(".calendar-readonly-reason");
    if (!line) {
      line = document.createElement("p");
      line.className = "calendar-readonly-reason";
      line.setAttribute("role", "status");
      line.setAttribute("aria-live", "polite");
      host.insertBefore(line, host.firstChild || null);
    }
    line.textContent = reason();
    line.hidden = false;
    return line;
  }

  function hideReason(host) {
    if (!host) return;
    var line = host.querySelector(".calendar-readonly-reason");
    if (!line) return;
    line.hidden = true;
    line.textContent = "";
  }

  function currentEvent() {
    var state = window.__calCS || {};
    var events = Array.isArray(state.events) ? state.events : [];
    var popup = document.getElementById("event-popup");
    var id = window.__calCurrentEventId || (popup && popup.getAttribute("data-event-id")) || "";
    var match = events.filter(function (row) { return String(row.id) === String(id); })[0];
    if (match) return match;
    var titleEl = document.getElementById("popup-title");
    var title = titleEl ? String(titleEl.textContent || "").trim() : "";
    var byTitle = events.filter(function (row) { return (row.title || "").trim() === title; });
    return byTitle.length === 1 ? byTitle[0] : null;
  }

  function disableButton(button, blocked) {
    if (!button) return;
    if (blocked) {
      button.setAttribute("data-readonly-disabled", "1");
      button.disabled = true;
      button.setAttribute("aria-disabled", "true");
      button.title = reason();
      button.setAttribute("data-i18n-title", "calendar-read-only-reason");
    } else if (button.getAttribute("data-readonly-disabled") === "1") {
      button.removeAttribute("data-readonly-disabled");
      button.disabled = false;
      button.removeAttribute("aria-disabled");
      button.removeAttribute("data-i18n-title");
      button.removeAttribute("title");
    }
  }

  function applyPopup() {
    var popup = document.getElementById("event-popup");
    if (!popup) return;
    var event = currentEvent();
    var blocked = !!(event && isReadOnly(event.calendar_id));
    disableButton(document.getElementById("edit-event"), blocked);
    disableButton(document.getElementById("delete-event"), blocked);
    var body = popup.querySelector(".event-popup-body") || popup;
    if (blocked) showReason(body);
    else hideReason(body);
  }

  function formCalendarId(form) {
    var select = form && form.querySelector('select[name="calendar_id"]');
    if (select && select.value) return select.value;
    var editId = form && form.getAttribute && form.getAttribute("data-edit-event-id");
    if (editId && window.__calCS && Array.isArray(window.__calCS.events)) {
      var event = window.__calCS.events.filter(function (row) { return String(row.id) === String(editId); })[0];
      if (event) {
        permissions[String(event.calendar_id)] = permissions[String(event.calendar_id)] || "owner";
        return event.calendar_id;
      }
    }
    return "";
  }

  function applyForm(form) {
    if (!form) return;
    var blocked = isReadOnly(formCalendarId(form));
    form.setAttribute("data-readonly-blocked", blocked ? "1" : "0");
    var buttons = form.querySelectorAll('button[type="submit"], button.btn-primary');
    for (var i = 0; i < buttons.length; i += 1) disableButton(buttons[i], blocked);
    if (blocked) showReason(form);
    else hideReason(form);
  }

  function apply() {
    applyPopup();
    applyForm(document.getElementById("event-form"));
    applyForm(document.getElementById("quick-create-form"));
  }

  function guardSubmit(event) {
    var form = event.target;
    if (!form || (form.id !== "event-form" && form.id !== "quick-create-form")) return;
    if (isReadOnly(formCalendarId(form))) {
      event.preventDefault();
      event.stopImmediatePropagation();
      var status = form.querySelector(".calendar-readonly-reason");
      if (!status) status = showReason(form);
      if (status) status.textContent = reason();
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(t("nav-calendar", "Calendar"), reason(), "warning");
      }
    }
  }

  function guardClick(event) {
    var target = event.target;
    if (!target || !target.closest) return;
    if (target.closest("#edit-event, #delete-event")) {
      var popup = document.getElementById("event-popup");
      var evt = currentEvent();
      if (evt && isReadOnly(evt.calendar_id)) {
        event.preventDefault();
        event.stopImmediatePropagation();
        applyPopup();
        if (window.GBToasts && typeof window.GBToasts.show === "function") {
          window.GBToasts.show(t("nav-calendar", "Calendar"), reason(), "warning");
        }
      }
    }
  }

  function bind() {
    document.addEventListener("change", function (event) {
      var target = event.target;
      if (!target) return;
      if (target.matches && target.matches('select[name="calendar_id"]')) {
        var form = target.closest("form");
        if (form) applyForm(form);
      }
    });
    document.addEventListener("calendar:event-opened", function () {
      load();
    }, true);
    document.addEventListener("click", guardClick, true);
    document.addEventListener("submit", guardSubmit, true);
    document.addEventListener("htmx:afterSwap", function () { load(); });
    load();
  }

  window.CalendarPermissions = {
    load: load,
    refresh: load,
    isReadOnly: isReadOnly,
    reason: reason,
    remember: remember,
    apply: apply,
    permissionFor: function (id) { return permissions[String(id || "")] || "owner"; },
    timezoneFor: function (id) { return timezones[String(id || "")] || ""; }
  };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
})(window, document);
