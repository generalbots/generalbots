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

    function asDate(value) {
        if (value instanceof Date) return new Date(value.getTime());
        return new Date(value);
    }

    function isRecurring(evt) {
        if (!evt) return false;
        if (evt.recurrence_id) return true;
        var rule = evt.recurrence || evt.recurrence_rule;
        return !!(rule && String(rule).trim());
    }

    function timezoneFor(evt) {
        if (window.CalendarReview && typeof window.CalendarReview.timezoneFor === "function") {
            var fromReview = window.CalendarReview.timezoneFor({ event: evt, calendarId: evt && evt.calendar_id });
            if (fromReview) return fromReview;
        }
        if (window.CalendarRecurrence && typeof window.CalendarRecurrence.eventTimezone === "function") {
            var fromHelper = window.CalendarRecurrence.eventTimezone(evt || {}, { event: evt });
            if (fromHelper) return fromHelper;
        }
        if (evt && evt.timezone) return evt.timezone;
        if (evt && window.CalendarSelect && typeof window.CalendarSelect.timezoneFor === "function") {
            var fromSelect = window.CalendarSelect.timezoneFor(evt.calendar_id);
            if (fromSelect) return fromSelect;
        }
        if (evt && window.CalendarPermissions && typeof window.CalendarPermissions.timezoneFor === "function") {
            var fromPermissions = window.CalendarPermissions.timezoneFor(evt.calendar_id);
            if (fromPermissions) return fromPermissions;
        }
        try {
            var zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
            if (zone) return zone;
        } catch (error) { /* fall through */ }
        return "UTC";
    }

    function executeTimeChange(evt, start, end, before, quiet, chosenScope, fixedOriginalStart) {
        var guests = Array.isArray(evt.attendees) ? evt.attendees.length : 0;
        var ask = quiet
            ? Promise.resolve("never")
            : (promptApi().askNotify ? promptApi().askNotify("update", guests) : Promise.resolve("never"));
        return ask.then(function (decision) {
            if (decision === "cancel") {
                window.CalendarModule.drawEvents();
                return false;
            }
            var rolledBackStart = evt.start_time;
            var rolledBackEnd = evt.end_time;
            var originalBefore = before || { start: evt.start_time, end: evt.end_time };
            var originalStart = asDate(originalBefore.start);
            var originalEnd = asDate(originalBefore.end);
            var originalStartIso = isNaN(originalStart.getTime())
                ? String(originalBefore.start || evt.start_time)
                : iso(originalStart);
            var writeTime = evt.all_day === true ? civilDayIso : iso;
            var newStart = writeTime(start);
            var newEnd = writeTime(end);
            evt.start_time = newStart;
            evt.end_time = newEnd;
            window.CalendarModule.drawEvents();
            var scope = chosenScope || "series";
            var timezone = timezoneFor(evt);
            var recurring = isRecurring(evt) || chosenScope === "instance";
            var body = {
                title: evt.title,
                description: evt.description || "",
                location: evt.location || "",
                start_time: newStart,
                end_time: newEnd,
                all_day: evt.all_day === true,
                recurrence: evt.recurrence || null,
                reminder_minutes: evt.reminder_minutes || null,
                attendees: evt.attendees || [],
                organizer: evt.organizer || "user",
                calendar_id: evt.calendar_id || null,
                timezone: timezone,
                notify: decision === "always" ? "always" : "never"
            };
            if (recurring) {
                body.recurrence_scope = scope;
                if (scope === "instance") {
                    body.recurrence_original_start = fixedOriginalStart ||
                        evt.recurrence_original_start || originalStartIso;
                }
            }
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
                var writtenId = saved && saved.id ? saved.id : evt.id;
                undoEntry = {
                    id: writtenId,
                    sourceId: evt.id,
                    writtenId: writtenId,
                    before: { start: originalStart, end: originalEnd },
                    originalStart: originalStartIso,
                    scope: recurring ? scope : "series",
                    timezone: timezone,
                    title: evt.title,
                    attendees: evt.attendees || []
                };
                announce(t("calendar-moved-announce", "{title} moved to {time}", {
                    title: evt.title,
                    time: start.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
                }));
                if (!quiet) {
                    notifyToast(t("calendar-moved-toast", "Event moved"), t("calendar-undo", "Undo"), undoLast);
                }
                if (saved && saved.delivery) {
                    notifyToast(t("calendar-delivery-result", "Sent {sent}, failed {failed}", {
                        sent: saved.delivery.sent || 0,
                        failed: saved.delivery.failed || 0
                    }), null, null);
                }
                window.CalendarModule.loadEvents();
                return true;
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
    }

    function applyTimeChange(evt, start, end, before, quiet, fixedScope, fixedOriginalStart) {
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
        var startDate = asDate(start);
        var endDate = asDate(end);
        var beforeRange = before
            ? { start: asDate(before.start), end: asDate(before.end) }
            : { start: asDate(evt.start_time), end: asDate(evt.end_time) };
        if (fixedScope || quiet) {
            return executeTimeChange(
                evt,
                startDate,
                endDate,
                beforeRange,
                !!quiet,
                fixedScope || (isRecurring(evt) ? "series" : "series"),
                fixedOriginalStart
            );
        }
        if (window.CalendarReview && typeof window.CalendarReview.request === "function") {
            return window.CalendarReview.request({
                action: "time-change",
                event: evt,
                before: { start: beforeRange.start, end: beforeRange.end },
                after: { start: startDate, end: endDate },
                organizer: evt.organizer || "",
                attendees: evt.attendees || [],
                timezone: timezoneFor(evt),
                calendarId: evt.calendar_id || null
            }).then(function (confirmed) {
                if (!confirmed) {
                    window.CalendarModule.drawEvents();
                    return false;
                }
                var scope = window.CalendarReview.lastScope
                    ? window.CalendarReview.lastScope()
                    : "series";
                return executeTimeChange(evt, startDate, endDate, beforeRange, false, scope || "series");
            });
        }
        return executeTimeChange(evt, startDate, endDate, beforeRange, false, "series");
    }

    function findEvent(id) {
        var events = window.__calCS && Array.isArray(window.__calCS.events) ? window.__calCS.events : [];
        return events.filter(function (row) { return String(row.id) === String(id); })[0] || null;
    }

    function undoLast() {
        if (!undoEntry) return Promise.resolve(false);
        var entry = undoEntry;
        undoEntry = null;
        var evt = findEvent(entry.writtenId) || findEvent(entry.sourceId);
        if (!evt) {
            evt = {
                id: entry.writtenId || entry.sourceId,
                title: entry.title || "",
                attendees: entry.attendees || [],
                start_time: entry.before.start.toISOString(),
                end_time: entry.before.end.toISOString(),
                all_day: false,
                recurrence: null,
                recurrence_id: entry.scope === "instance" ? entry.sourceId : null,
                timezone: entry.timezone
            };
        }
        var promise = applyTimeChange(
            evt,
            entry.before.start,
            entry.before.end,
            { start: entry.before.start, end: entry.before.end },
            true,
            entry.scope,
            entry.originalStart
        );
        Promise.resolve(promise).then(function (ok) {
            if (ok !== false) notifyToast(t("calendar-undone", "Change undone"), null, null);
        });
        return promise;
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
