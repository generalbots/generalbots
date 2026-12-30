"use strict";

// #3510 — the drag preview answers two questions before a change is saved:
// which events already sit in the target window, and whether a server-side
// check agrees. The local scan runs on every pointermove (cheap); the server
// confirmation is debounced and dropped when a newer preview supersedes it.
// The banner is one shared status region (`#calendar-conflict-preview`), so
// assistive technology hears the same sentence sighted users read.
(function () {
    var requestToken = 0;
    var timer = null;
    var lastRange = null;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    // An all-day event covers the whole civil day. Anchor it at local midnight
    // (not the painted chip's noon) so the preview does not bleed into the
    // neighbouring day at either end.
    function eventStart(evt) {
        if (evt && evt.all_day) {
            var day = String(evt.start_time || "").slice(0, 10).split("-");
            if (day.length === 3) {
                var local = new Date(Number(day[0]), Number(day[1]) - 1, Number(day[2]), 0, 0, 0, 0);
                if (!isNaN(local.getTime())) return local;
            }
        }
        return new Date(evt.start_time);
    }

    function eventMinutes(evt) {
        if (evt && evt.all_day) return 24 * 60;
        var start = eventStart(evt).getTime();
        var end = new Date(evt.end_time).getTime();
        if (!isFinite(end) || end <= start) return 0;
        return (end - start) / 60000;
    }

    function overlaps(start, end, evt) {
        var windowStart = new Date(start).getTime();
        var windowEnd = new Date(end).getTime();
        if (!(windowEnd > windowStart) || !evt) return false;
        var evtStart = eventStart(evt).getTime();
        var evtEnd = evtStart + eventMinutes(evt) * 60000;
        return windowStart < evtEnd && windowEnd > evtStart;
    }

    // Pure: every event whose interval intersects [start, end), minus the one
    // being moved. Exported so the rule is self-tested without a DOM.
    function findLocal(events, start, end, excludeId) {
        var list = Array.isArray(events) ? events : [];
        return list.filter(function (evt) {
            if (!evt || evt.status === "cancelled" || evt.busy_status === "free") return false;
            if (excludeId && String(evt.id) === String(excludeId)) return false;
            return overlaps(start, end, evt);
        });
    }

    function banner() {
        return document.getElementById("calendar-conflict-preview");
    }

    function markChips(conflicts) {
        var ids = {};
        conflicts.forEach(function (evt) { ids[String(evt.id)] = true; });
        document.querySelectorAll(".event-chip-week, .event-chip-day").forEach(function (chip) {
            var id = chip.getAttribute("data-event-id");
            if (id && ids[String(id)]) chip.classList.add("conflict");
            else chip.classList.remove("conflict");
        });
    }

    function paint(conflicts) {
        var node = banner();
        if (!node) return;
        var titles = conflicts.map(function (evt) { return evt.title || ""; }).filter(Boolean);
        if (!conflicts.length) {
            node.textContent = t("calendar-conflict-preview-none", "No conflicts");
            node.setAttribute("data-tone", "clear");
            node.classList.remove("hidden");
            return;
        }
        node.textContent = t("calendar-conflict-preview", "Conflicts with {count} event(s): {titles}", {
            count: conflicts.length,
            titles: titles.join(", ")
        });
        node.setAttribute("data-tone", "conflict");
        node.classList.remove("hidden");
    }

    function calendarIdsFor(range) {
        var ids = [];
        var add = function (id) {
            if (id && ids.indexOf(id) === -1 && ids.length < 50) ids.push(id);
        };
        add(range.calendarId);
        var events = window.__calCS && Array.isArray(window.__calCS.events) ? window.__calCS.events : [];
        events.forEach(function (evt) { add(evt && evt.calendar_id); });
        return ids;
    }

    function readResponse(response) {
        if (!response.ok) throw Object.assign(new Error("HTTP " + response.status), { status: response.status });
        return response.json().then(function (data) {
            if (!data || !Array.isArray(data.conflicts) ||
                data.has_conflicts !== (data.conflicts.length > 0) ||
                !data.conflicts.every(function (event) { return event && typeof event.title === "string"; })) {
                throw new Error("Invalid conflict response");
            }
            return data;
        });
    }

    function failureMessage(error) {
        if (error && (error.status === 401 || error.status === 403)) {
            return t("error-permission-denied", "You don't have permission to perform this action.");
        }
        return t("calendar-free-slot-check-unavailable",
            "Could not verify availability. Save again to retry. Your draft is still here.");
    }

    function askServer(range) {
        var calendarIds = calendarIdsFor(range);
        var calendarId = (range && range.calendarId) || calendarIds[0];
        if (calendarId && calendarIds.indexOf(calendarId) === -1) calendarIds.unshift(calendarId);
        var token = ++requestToken;
        var body = {
            calendar_id: calendarId,
            calendar_ids: calendarIds,
            start_time: new Date(range.start).toISOString(),
            end_time: new Date(range.end).toISOString()
        };
        if (range.excludeId) body.exclude_event_id = range.excludeId;
        if (timer !== null) window.clearTimeout(timer);
        timer = window.setTimeout(function () {
            fetch("/api/calendar/conflicts", {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(body)
            }).then(readResponse).then(function (data) {
                if (token !== requestToken) return;
                paint(data.conflicts);
                markChips(data.conflicts);
            }).catch(function (error) {
                if (token !== requestToken) return;
                var node = banner();
                if (!node || node.getAttribute("data-tone") === "conflict") return;
                node.textContent = failureMessage(error);
                node.setAttribute("data-tone", "unavailable");
                node.classList.remove("hidden");
            });
        }, 250);
    }

    function preview(range) {
        if (!range) return;
        lastRange = range;
        var events = window.__calCS && Array.isArray(window.__calCS.events) ? window.__calCS.events : [];
        var conflicts = findLocal(events, range.start, range.end, range.excludeId);
        paint(conflicts);
        markChips(conflicts);
        askServer(range);
    }

    function clear() {
        lastRange = null;
        requestToken++;
        if (timer !== null) {
            window.clearTimeout(timer);
            timer = null;
        }
        var node = banner();
        if (node) {
            node.classList.add("hidden");
            node.textContent = "";
            node.removeAttribute("data-tone");
        }
        markChips([]);
    }

    window.CalendarConflicts = {
        readResponse: readResponse,
        failureMessage: failureMessage,
        preview: preview,
        clear: clear,
        findLocal: findLocal,
        overlaps: overlaps,
        eventStart: eventStart,
        eventMinutes: eventMinutes,
        lastRange: function () { return lastRange; }
    };
})();
