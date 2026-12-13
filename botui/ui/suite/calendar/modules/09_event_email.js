"use strict";

/*
 * #3487 — one Send email action for a calendar event.
 *
 * The action only prefills Mail: guests become the recipients, the event title
 * becomes the subject and the record reference travels in memory. The person
 * reviews the draft and sends it in Mail, so nothing leaves the app here.
 */
(function () {
    var BUTTON_ID = "popup-email-guests";
    var openedEventId = null;

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params || {}) : fallback;
    }

    function eventById(id) {
        var state = window.__calCS;
        if (!state || !Array.isArray(state.events) || !id) return null;
        return state.events.filter(function (item) { return item.id === id; })[0] || null;
    }

    function attendeeList(event) {
        if (!event) return [];
        var raw = event.attendees;
        if (Array.isArray(raw)) return raw;
        if (typeof raw === "string") return raw.split(/[,;]/);
        return [];
    }

    function recipients(event) {
        return attendeeList(event)
            .map(function (value) { return String(value == null ? "" : value).trim(); })
            .filter(function (value) { return value.indexOf("@") > 0; });
    }

    function syncButton() {
        var button = document.getElementById(BUTTON_ID);
        if (!button) return;
        var event = eventById(openedEventId);
        var to = recipients(event).join(", ");
        button.hidden = !to;
        if (to) button.setAttribute("data-to", to);
        else button.removeAttribute("data-to");
    }

    function sendEmail() {
        var event = eventById(openedEventId);
        var to = recipients(event).join(", ");
        var button = document.getElementById(BUTTON_ID);
        if (!to || !event || !window.GBSendEmail ||
            typeof window.GBSendEmail.compose !== "function") {
            if (button) button.hidden = true;
            return;
        }
        var label = event.title || t("calendar-popup-event-title", "Event");
        window.GBSendEmail.compose({
            to: to,
            subject: label,
            body: t("mail-record-context", "Regarding { $label }", { label: label }) + "\r\n\r\n",
            record: {
                app: "calendar",
                entity: "event",
                id: String(event.id || ""),
                label: label
            }
        });
    }

    document.addEventListener("calendar:event-opened", function (event) {
        openedEventId = event && event.detail ? event.detail.id : null;
        syncButton();
    });

    document.addEventListener("click", function (event) {
        var target = event.target;
        if (!target || typeof target.closest !== "function") return;
        if (!target.closest("#" + BUTTON_ID)) return;
        event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        sendEmail();
    }, true);

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", syncButton);
    } else {
        syncButton();
    }
})();
