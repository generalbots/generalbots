"use strict";

/* #3680 — one Calendar work item in Chat: the event popup offers an explicit
   handoff with source identity (event, date, view, calendar) and returning
   restores that date/event without touching the Chat draft. */
(function (window, document) {
  if (window.GBWorkItemCalendar) return;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    return fallback;
  }

  function cs() {
    return window.__calCS || {};
  }

  function eventById(id) {
    var state = cs();
    var events = Array.isArray(state.events) ? state.events : [];
    return events.filter(function (row) { return String(row.id) === String(id); })[0] || null;
  }

  function dateKey(date) {
    if (!date) return "";
    var pad = function (n) { return String(n).padStart(2, "0"); };
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate());
  }

  function parseDate(value) {
    var match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(value || ""));
    if (!match) return null;
    var date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
    return isNaN(date.getTime()) ? null : date;
  }

  function sourceForEvent(eventId, evt) {
    var state = cs();
    var event = evt || eventById(eventId);
    var day = event && event.start_time ? String(event.start_time).slice(0, 10) : dateKey(state.selectedDate || new Date());
    return {
      kind: "calendar",
      id: String(eventId || (event && event.id) || ""),
      label: (event && event.title) || t("work-item-source-calendar", "Calendar"),
      selection: {
        eventId: String(eventId || (event && event.id) || ""),
        date: /^\d{4}-\d{2}-\d{2}$/.test(day) ? day : "",
        view: ["day", "week", "month"].indexOf(String(state.currentView)) !== -1
          ? String(state.currentView) : "week",
        calendarId: event && event.calendar_id ? String(event.calendar_id) : ""
      }
    };
  }

  function askChat(eventId) {
    var event = eventById(eventId);
    if (!event || !window.GBEntityChat || typeof window.GBEntityChat.handoff !== "function") return false;
    var source = sourceForEvent(eventId, event);
    var lines = [
      t("work-item-source-calendar", "Calendar") + ": " + String(event.title || ""),
      t("calendar-event-start", "Start") + ": " + String(event.start_time || ""),
      t("calendar-event-end", "End") + ": " + String(event.end_time || ""),
      t("calendar-event-location", "Location") + ": " + String(event.location || "—")
    ];
    return window.GBEntityChat.handoff("calendar:" + event.id, lines.join("\n"),
      t("calendar-ask-chat-question", "Help me prepare for this event."), {
        source: source,
        checkAccess: function () {
          return !!eventById(eventId);
        }
      });
  }

  function ensureAskButton() {
    var actions = document.querySelector("#event-popup .event-popup-actions");
    if (!actions || actions.querySelector("[data-calendar-ask-chat]")) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "btn-icon-sm";
    button.setAttribute("data-calendar-ask-chat", "1");
    button.setAttribute("data-i18n-title", "entity-chat-ask");
    button.setAttribute("data-i18n-aria-label", "entity-chat-ask");
    var label = t("entity-chat-ask", "Ask in Chat");
    button.title = label;
    button.setAttribute("aria-label", label);
    button.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>';
    actions.insertBefore(button, actions.firstChild || null);
  }

  function restore(item) {
    if (!item || item.kind !== "calendar") return false;
    var state = cs();
    var selection = item.selection || {};
    var event = eventById(selection.eventId || item.id);
    var date = parseDate(selection.date) ||
      (event && event.start_time ? new Date(event.start_time) : null);
    if (date) {
      state.selectedDate = date;
      state.currentDate = new Date(date);
    }
    if (["day", "week", "month"].indexOf(String(selection.view)) !== -1) {
      state.currentView = String(selection.view);
      document.querySelectorAll(".view-btn").forEach(function (btn) {
        if (btn.classList) btn.classList.toggle("active", btn.dataset && btn.dataset.view === state.currentView);
      });
    }
    var mod = window.CalendarModule || {};
    if (typeof mod.renderMiniCalendar === "function") mod.renderMiniCalendar(date || undefined);
    if (typeof mod.renderCurrentView === "function") mod.renderCurrentView();
    if (typeof mod.loadEvents === "function") mod.loadEvents();
    var tries = 0;
    var timer = window.setInterval(function () {
      tries += 1;
      var found = eventById(selection.eventId || item.id) || event;
      if (found && typeof mod.showEventPopup === "function") {
        window.clearInterval(timer);
        mod.showEventPopup({ clientX: 24, clientY: 24 }, found.id);
      } else if (tries > 30) {
        window.clearInterval(timer);
      }
    }, 150);
    return true;
  }

  function restoreFromReturn() {
    var work = window.GBEntityChat && window.GBEntityChat.workItem;
    if (!work || typeof work.consumeReturn !== "function") return false;
    var item = work.consumeReturn("calendar");
    return item ? restore(item) : false;
  }

  document.addEventListener("click", function (event) {
    var button = event.target && event.target.closest
      ? event.target.closest("[data-calendar-ask-chat]") : null;
    if (!button) return;
    event.preventDefault();
    var popup = document.getElementById("event-popup");
    var current = window.__calCurrentEventId ||
      (popup && popup.getAttribute("data-event-id")) || "";
    if (!current) {
      var titleEl = document.getElementById("popup-title");
      var title = titleEl ? String(titleEl.textContent || "").trim() : "";
      var matches = (cs().events || []).filter(function (row) { return (row.title || "").trim() === title; });
      if (matches.length === 1) current = matches[0].id;
    }
    if (current) askChat(current);
  });

  /* Capture the opened event id without changing the popup implementation. */
  var baseShow = window.CalendarModule && window.CalendarModule.showEventPopup;
  if (baseShow && typeof baseShow === "function") {
    window.CalendarModule.showEventPopup = function (e, id) {
      window.__calCurrentEventId = id;
      var popup = document.getElementById("event-popup");
      if (popup) popup.setAttribute("data-event-id", String(id || ""));
      ensureAskButton();
      return baseShow.apply(this, arguments);
    };
  }
  document.addEventListener("calendar:event-opened", function (event) {
    if (event && event.detail && event.detail.id) {
      window.__calCurrentEventId = event.detail.id;
      ensureAskButton();
    }
  });
  window.addEventListener("gb:work-item-return", function (event) {
    var item = event && event.detail && event.detail.item;
    if (item && item.kind === "calendar") restore(item);
  });
  document.addEventListener("DOMContentLoaded", restoreFromReturn);

  window.GBWorkItemCalendar = {
    sourceForEvent: sourceForEvent,
    askChat: askChat,
    restore: restore,
    restoreFromReturn: restoreFromReturn,
    ensureAskButton: ensureAskButton
  };
})(window, document);
