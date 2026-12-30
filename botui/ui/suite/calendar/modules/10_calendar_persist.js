"use strict";

// #3463/#3510 — the write path behind drag, resize and keyboard changes. It was
// split out of calendar-direct.js so the geometry/preview module and this one
// stay inside the suite's size limit. The announcement, undo entry and toast
// are owned here; callers only hand over a time range.
(function () {
    var undoEntry = null;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function announce(message) {
        var status = document.getElementById("calendar-a11y-status");
        if (status) status.textContent = message;
    }

    function promptApi() {
        return window.CalendarPrompt || {};
    }

    function notifyToast(message, actionLabel, action) {
        var api = promptApi();
        if (api.toast) api.toast(message, actionLabel, action);
        else announce(message);
    }

    function iso(date) {
        return date.toISOString();
    }

    // All-day events serialize the civil day at UTC midnight; the date part
    // stays the same for every viewer.
    function civilDayIso(date) {
        var pad = function (n) { return String(n).padStart(2, "0"); };
        return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) + "T00:00:00.000Z";
    }

    function applyTimeChange(evt, start, end, before, quiet) {
        if (window.CalendarPermissions &&
            typeof window.CalendarPermissions.isReadOnly === "function" &&
            window.CalendarPermissions.isReadOnly(evt.calendar_id)) {
            var readonly = window.CalendarPermissions.reason
                ? window.CalendarPermissions.reason()
                : t("calendar-read-only-reason", "This calendar is shared read-only. You can view events but not change them.");
            announce(readonly);
            notifyToast(readonly, null, null);
            return Promise.resolve(false);
        }
        var run = function () {
            var guests = Array.isArray(evt.attendees) ? evt.attendees.length : 0;
            var ask = promptApi().askNotify
                ? promptApi().askNotify("update", guests)
                : Promise.resolve("never");
            return ask.then(function (decision) {
                if (decision === "cancel") {
                    window.CalendarModule.drawEvents();
                    return false;
                }
                var rolledBackStart = evt.start_time;
                var rolledBackEnd = evt.end_time;
                var writeTime = evt.all_day === true ? civilDayIso : iso;
                evt.start_time = writeTime(start);
                evt.end_time = writeTime(end);
                window.CalendarModule.drawEvents();
                var body = {
                    title: evt.title,
                    description: evt.description || "",
                    location: evt.location || "",
                    start_time: writeTime(start),
                    end_time: writeTime(end),
                    all_day: evt.all_day === true,
                    recurrence: evt.recurrence || null,
                    reminder_minutes: evt.reminder_minutes || null,
                    attendees: evt.attendees || [],
                    organizer: evt.organizer || "user",
                    calendar_id: evt.calendar_id || null,
                    notify: decision === "always" ? "always" : "never"
                };
                return fetch("/api/calendar/events/" + encodeURIComponent(evt.id), {
                    method: "PUT",
                    credentials: "same-origin",
                    headers: { "Content-Type": "application/json" },
                    body: JSON.stringify(body)
                }).then(function (response) {
                    if (!response.ok) {
                        var error = new Error("HTTP " + response.status);
                        error.status = response.status;
                        throw error;
                    }
                    return response.json();
                }).then(function (saved) {
                    if (saved && saved.start_time) {
                        evt.start_time = saved.start_time;
                        evt.end_time = saved.end_time;
                    }
                    undoEntry = { id: evt.id, before: before };
                    announce(t("calendar-moved-announce", "{title} moved to {time}", {
                        title: evt.title,
                        time: start.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
                    }));
                    if (!quiet) notifyToast(t("calendar-moved-toast", "Event moved"), t("calendar-undo", "Undo"), undoLast);
                    if (saved && saved.delivery) {
                        notifyToast(t("calendar-delivery-result", "Sent {sent}, failed {failed}", {
                            sent: saved.delivery.sent || 0,
                            failed: saved.delivery.failed || 0
                        }), null, null);
                    }
                    window.CalendarModule.loadEvents();
                }).catch(function (error) {
                    evt.start_time = rolledBackStart;
                    evt.end_time = rolledBackEnd;
                    window.CalendarModule.drawEvents();
                    var message = error && error.status === 403
                        ? t("calendar-read-only-reason", "This calendar is shared read-only. You can view events but not change them.")
                        : t("calendar-save-failed", "Failed to save event") + " (" + error.message + ")";
                    notifyToast(message, null, null);
                    return false;
                });
            });
        };
        if (!quiet && window.CalendarReview && typeof window.CalendarReview.request === "function") {
            return window.CalendarReview.request({
                action: "time-change",
                event: evt,
                before: before || { start: evt.start_time, end: evt.end_time },
                after: { start: start, end: end },
                organizer: evt.organizer || "",
                attendees: evt.attendees || []
            }).then(function (confirmed) {
                if (!confirmed) {
                    window.CalendarModule.drawEvents();
                    return false;
                }
                return run();
            });
        }
        return run();
    }

    function undoLast() {
        if (!undoEntry) return;
        var evt = (window.__calCS && Array.isArray(window.__calCS.events) ? window.__calCS.events : [])
            .filter(function (row) { return String(row.id) === String(undoEntry.id); })[0] || null;
        if (!evt) return;
        var restore = undoEntry.before;
        undoEntry = null;
        applyTimeChange(evt, restore.start, restore.end, restore, true);
        notifyToast(t("calendar-undone", "Change undone"), null, null);
    }

    function canUndo() {
        return undoEntry !== null;
    }

    window.CalendarPersist = {
        applyTimeChange: applyTimeChange,
        undoLast: undoLast,
        canUndo: canUndo
    };
})();
