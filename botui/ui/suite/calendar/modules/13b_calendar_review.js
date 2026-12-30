"use strict";

/* #3680 — shared review/confirm inspector for Calendar direct manipulation
   (drag, resize, keyboard, edit form, quick create). Opening it only renders
   a narrow local-time/timezone/organizer/attendee-impact summary; no PUT, POST
   or invitation is sent until the person confirms. */
(function (window, document) {
  if (window.CalendarReview) return;
  var pending = null;
  var lastOptions = null;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    return fallback;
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

  function organizerFor(options) {
    if (options && options.organizer) return String(options.organizer);
    if (options && options.event && options.event.organizer) return String(options.event.organizer);
    return t("calendar-review-organizer-unknown", "Not specified");
  }

  function attendeesFor(options) {
    if (options && Array.isArray(options.attendees)) return options.attendees;
    if (options && options.event && Array.isArray(options.event.attendees)) return options.event.attendees;
    return [];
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
    var zone = resolvedTimeZone();
    var before = options.before || null;
    var after = options.after || null;
    var rows = [];
    if (before && (before.start || before.end)) {
      rows.push([
        t("calendar-review-old-time", "Previous time"),
        localTime(before.start, zone) + " – " + localTime(before.end, zone)
      ]);
    }
    if (after && (after.start || after.end)) {
      rows.push([
        t("calendar-review-proposed-time", "Proposed time"),
        localTime(after.start, zone) + " – " + localTime(after.end, zone)
      ]);
    }
    rows.push([t("calendar-review-timezone", "Time zone: {timezone}", { timezone: zone }), zone]);
    rows.push([t("calendar-review-organizer", "Organizer: {organizer}", { organizer: organizerFor(options) }), organizerFor(options)]);
    var guests = attendeesFor(options).length;
    rows.push([
      t("calendar-review-attendees-label", "Attendee impact"),
      guests > 0
        ? t("calendar-review-attendees", "Attendee impact: {count} guest(s) will be notified if you choose to send.", { count: guests })
        : t("calendar-review-attendees-none", "No guests are affected.")
    ]);
    rows.forEach(function (row) {
      var dt = document.createElement("dt");
      dt.textContent = row[0];
      var dd = document.createElement("dd");
      dd.textContent = row[1];
      list.appendChild(dt);
      list.appendChild(dd);
    });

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
    cancel.addEventListener("click", function () { close(false); });
    confirm.addEventListener("click", function () { close(true); });
    actions.appendChild(cancel);
    actions.appendChild(confirm);

    card.appendChild(title);
    card.appendChild(hint);
    card.appendChild(list);
    card.appendChild(actions);
    overlay.appendChild(card);
    (document.body || document.documentElement).appendChild(overlay);
    overlay.addEventListener("click", function (event) {
      if (event.target === overlay) close(false);
    });
    overlay.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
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
    lastOptions: function () { return lastOptions; }
  };
})(window, document);
