"use strict";

// #3510 — "Find a time": asks `POST /api/calendar/free-slots` for windows in
// the period on screen, then hands a verified interval to quick create.
(function () {
    var opening = 0;
    var searchVersion = 0;
    var calendarsReady = false;
    var MINUTE = 60000;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function fmtDate(date) {
        if (typeof window.gbFormatDate === "function") return window.gbFormatDate(date, { weekday: "short", month: "short", day: "numeric" });
        return date.toLocaleDateString();
    }

    function fmtTime(date) {
        if (typeof window.gbFormatTime === "function") return window.gbFormatTime(date);
        return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    }

    function authHeaders() {
        var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
        if (!token && window.GBSession && typeof window.GBSession.token === "function") {
            token = window.GBSession.token() || "";
        }
        return token ? { Authorization: "Bearer " + token } : {};
    }

    // The window the dialog searches: the period currently on screen. Month
    // means the whole month, week the displayed week, day the selected day.
    function visibleRange(cs, module) {
        var state = cs || window.__calCS;
        if (!state) return null;
        var base = module || window.CalendarModule || {};
        if (state.currentView === "month") {
            var year = state.currentDate.getFullYear();
            var month = state.currentDate.getMonth();
            return { start: new Date(year, month, 1), end: new Date(year, month + 1, 1) };
        }
        if (state.currentView === "day") {
            var dayStart = new Date(state.selectedDate);
            dayStart.setHours(0, 0, 0, 0);
            var dayEnd = new Date(dayStart);
            dayEnd.setDate(dayEnd.getDate() + 1);
            return { start: dayStart, end: dayEnd };
        }
        var weekStart = base.getWeekStart ? base.getWeekStart(state.selectedDate) : new Date(state.selectedDate);
        var weekEnd = new Date(weekStart);
        weekEnd.setDate(weekStart.getDate() + 7);
        return { start: weekStart, end: weekEnd };
    }

    function minutesFromInput(value) {
        var parts = String(value || "").split(":");
        if (parts.length !== 2) return null;
        var hours = Number(parts[0]);
        var minutes = Number(parts[1]);
        if (!parts[0] || !parts[1] || !Number.isInteger(hours) || !Number.isInteger(minutes) ||
            hours < 0 || hours > 24 || minutes < 0 || minutes > 59 || (hours === 24 && minutes)) return null;
        return hours * 60 + minutes;
    }

    function clamp(value, low, high) {
        var number = Number(value);
        if (!isFinite(number)) return low;
        return Math.max(low, Math.min(high, Math.round(number)));
    }

    // Pure request builder: the same clamps as the server, applied early so the
    // dialog never posts a window it knows is unusable.
    function buildRequest(range, values) {
        var source = values || {};
        var duration = clamp(source.duration, 1, 24 * 60);
        var dayStart = clamp(source.dayStart, 0, 24 * 60 - 1);
        var dayEnd = clamp(source.dayEnd, 1, 24 * 60);
        if (dayEnd <= dayStart) dayEnd = Math.min(24 * 60, dayStart + 1);
        var ids = Array.isArray(source.calendarIds) ? source.calendarIds.slice() : [];
        return {
            calendar_ids: ids,
            window_start: new Date(range.start).toISOString(),
            window_end: new Date(range.end).toISOString(),
            duration_minutes: duration,
            buffer_minutes: clamp(source.buffer, 0, 24 * 60),
            day_start_minute: dayStart,
            day_end_minute: dayEnd,
            // The server slices the window into days in the caller's clock.
            timezone_offset_minutes: -new Date(range.start).getTimezoneOffset(),
            max_slots: 20
        };
    }

    function formatSlot(slot) {
        var start = new Date(slot.start);
        var end = new Date(slot.end);
        return fmtDate(start) + " · " + fmtTime(start) + " – " + fmtTime(end);
    }

    function status(message) {
        var node = document.getElementById("free-slot-status");
        if (node) node.textContent = message || "";
    }

    function openModal() {
        var modal = document.getElementById("calendar-free-slot-modal");
        return modal && !modal.classList.contains("hidden") ? modal : null;
    }

    function clearResults() {
        var list = document.getElementById("free-slot-results");
        var busy = document.getElementById("free-slot-busy");
        if (list) list.innerHTML = "";
        if (busy) {
            busy.hidden = true;
            busy.textContent = "";
        }
    }

    function invalidate() {
        searchVersion++;
        clearResults();
    }

    function criteriaChanged() {
        if (!openModal()) return;
        invalidate();
        status(t("calendar-free-slot-criteria-changed", "Search again to see times for these settings."));
    }

    function close(restoreFocus) {
        var modal = openModal();
        if (!modal) return;
        opening++;
        invalidate();
        modal.classList.add("hidden");
        if (restoreFocus !== false) {
            var trigger = document.getElementById("calendar-find-slot");
            if (trigger) trigger.focus();
        }
    }

    function showRange(range) {
        var node = document.getElementById("free-slot-window");
        if (node) {
            node.textContent = t("calendar-free-slot-window", "Searching {range}", {
                range: fmtDate(range.start) + " – " + fmtDate(new Date(range.end.getTime() - 1))
            });
        }
    }

    function inputValue(id, fallback) {
        var field = document.getElementById(id);
        return field ? field.value : fallback;
    }

    function criteria() {
        var range = visibleRange();
        var duration = Number(inputValue("free-slot-duration", 30));
        var earliest = minutesFromInput(inputValue("free-slot-day-start", "00:00"));
        var latest = minutesFromInput(inputValue("free-slot-day-end", "24:00"));
        if (!range || !Number.isInteger(duration) || duration < 1 || duration > 1440 ||
            earliest === null || latest === null || latest <= earliest) return null;
        return {
            range: range,
            query: buildRequest(range, {
                duration: duration, dayStart: earliest, dayEnd: latest, calendarIds: selectedCalendarIds()
            })
        };
    }

    function isCurrent(search) {
        if (!openModal() || search.version !== searchVersion) return false;
        var active = criteria();
        if (active && JSON.stringify(active.query) === search.key) return true;
        if (active) showRange(active.range);
        criteriaChanged();
        return false;
    }

    function slotDraft(slot, query) {
        if (!slot || !slot.start || !slot.end) return null;
        var availableStart = new Date(slot.start).getTime();
        var availableEnd = new Date(slot.end).getTime();
        var start = Math.ceil(availableStart / MINUTE) * MINUTE;
        var end = start + query.duration_minutes * MINUTE;
        if (!(start >= Date.parse(query.window_start) && end <= Date.parse(query.window_end) &&
            end <= availableEnd)) return null;
        return { start: new Date(start), end: new Date(end) };
    }

    function useSlot(draft, search) {
        if (!isCurrent(search) || !window.CalendarDirect || typeof window.CalendarDirect.openQuickCreate !== "function") return;
        var minutes = draft.start.getHours() * 60 + draft.start.getMinutes();
        close(false);
        window.CalendarDirect.openQuickCreate(draft.start, minutes, minutes + search.query.duration_minutes, {
            start: draft.start,
            end: draft.end,
            calendarIds: search.query.calendar_ids.slice()
        });
    }

    function render(response, search) {
        var list = document.getElementById("free-slot-results");
        var busy = document.getElementById("free-slot-busy");
        if (!list) return;
        var slots = response.free_slots.map(function (slot) { return slotDraft(slot, search.query); }).filter(Boolean);
        if (!slots.length) {
            status(t("calendar-free-slot-empty", "No shared free slot in this window"));
        } else {
            status(t("calendar-free-slot-results", "{count} free windows across {calendars} calendars", {
                count: slots.length,
                calendars: response.searched_calendars || 0
            }));
        }
        slots.forEach(function (draft) {
            var display = formatSlot(draft);
            var item = document.createElement("li");
            var button = document.createElement("button");
            button.type = "button";
            button.setAttribute("data-slot-start", draft.start.toISOString());
            button.setAttribute("data-slot-end", draft.end.toISOString());
            button.setAttribute("aria-label", display + ". " + t("calendar-free-slot-use", "Use this time"));
            var label = document.createElement("span");
            label.textContent = display;
            var action = document.createElement("span");
            action.className = "free-slot-use";
            action.textContent = t("calendar-free-slot-use", "Use this time");
            button.appendChild(label);
            button.appendChild(action);
            button.addEventListener("click", function () { useSlot(draft, search); });
            item.appendChild(button);
            list.appendChild(item);
        });
        if (busy) {
            var shared = Array.isArray(response.busy)
                ? response.busy.filter(function (block) { return block && block.shared; })
                : [];
            busy.hidden = shared.length === 0;
            if (shared.length) {
                busy.textContent = t("calendar-free-slot-busy", "Shared calendars busy: {titles}", {
                    titles: shared.map(function (block) { return block.title; }).join(", ")
                });
            }
        }
    }

    function selectedCalendarIds() {
        var ids = [];
        document.querySelectorAll("#free-slot-calendars input[type=checkbox]").forEach(function (box) {
            if (box.checked && box.value) ids.push(box.value);
        });
        return ids;
    }

    function fillCalendars(list) {
        var host = document.getElementById("free-slot-calendars");
        if (!host) return;
        host.innerHTML = "";
        var rows = Array.isArray(list) ? list : [];
        if (!rows.length) {
            var empty = document.createElement("span");
            empty.className = "free-slot-empty";
            empty.textContent = t("calendar-free-slot-calendars-empty", "No calendars available");
            host.appendChild(empty);
            return;
        }
        rows.forEach(function (calendar) {
            var label = document.createElement("label");
            var box = document.createElement("input");
            box.setAttribute("type", "checkbox");
            box.value = calendar.id;
            box.checked = calendar.visible !== false;
            var name = document.createElement("span");
            name.textContent = calendar.name || "";
            label.appendChild(box);
            label.appendChild(name);
            if (calendar.shared || calendar.is_shared) {
                var tag = document.createElement("span");
                tag.className = "free-slot-shared";
                tag.textContent = t("calendar-free-slot-shared", "Shared");
                label.appendChild(tag);
            }
            host.appendChild(label);
        });
    }

    function loadCalendars() {
        return fetch("/api/calendar/calendars", { credentials: "same-origin", headers: authHeaders() })
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return response.json();
            })
            .then(function (data) {
                var rows = Array.isArray(data) ? data : data && data.calendars;
                if (!Array.isArray(rows)) throw new Error("Invalid calendar list");
                return rows.filter(function (row) { return row && row.id; });
            });
    }

    function open() {
        var modal = document.getElementById("calendar-free-slot-modal");
        var range = visibleRange();
        if (!modal || !range) return;
        var session = ++opening;
        invalidate();
        calendarsReady = false;
        var host = document.getElementById("free-slot-calendars");
        if (host) host.textContent = "";
        showRange(range);
        modal.classList.remove("hidden");
        status(t("label-loading", "Loading…"));
        var submitButton = modal.querySelector('button[type="submit"]');
        if (submitButton) submitButton.disabled = true;
        loadCalendars().then(function (list) {
            if (session !== opening || !openModal()) return;
            fillCalendars(list);
            calendarsReady = list.length > 0;
            if (submitButton) submitButton.disabled = !calendarsReady;
            status("");
        }).catch(function () {
            if (session !== opening || !openModal()) return;
            fillCalendars([]);
            status(t("calendar-free-slot-error", "Could not search for free slots"));
        });
        var duration = document.getElementById("free-slot-duration");
        if (duration) duration.focus();
    }

    function requestSlots(query) {
        return fetch("/api/calendar/free-slots", {
            method: "POST",
            credentials: "same-origin",
            headers: Object.assign({ "Content-Type": "application/json" }, authHeaders()),
            body: JSON.stringify(query)
        }).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        }).then(function (result) {
            if (!result || !Array.isArray(result.free_slots) ||
                (result.duration_minutes != null && result.duration_minutes !== query.duration_minutes)) {
                throw new Error("Invalid availability response");
            }
            return result;
        });
    }

    function submit(event) {
        if (event) event.preventDefault();
        if (!openModal() || !calendarsReady) return;
        invalidate();
        var active = criteria();
        if (!active || !active.query.calendar_ids.length) {
            status(t("calendar-free-slot-invalid-criteria", "Select a calendar, enter a duration from 1 to 1440 minutes, and set the latest time after the earliest."));
            return;
        }
        var query = active.query;
        var search = { version: searchVersion, query: query, key: JSON.stringify(query) };
        showRange(active.range);
        status(t("calendar-free-slot-searching", "Searching…"));
        return requestSlots(query).then(function (result) {
            if (!isCurrent(search)) return;
            if (result.searched_calendars !== query.calendar_ids.length) throw new Error("Calendar scope changed");
            render(result, search);
        }).catch(function () {
            if (isCurrent(search)) status(t("calendar-free-slot-error", "Could not search for free slots"));
        });
    }

    // The regular free-slot endpoint includes all-day events and ignores
    // cancelled/transparent entries. Reuse it for the exact draft interval.
    function checkDraft(start, end, calendarIds, destination) {
        var ids = calendarIds.length && destination
            ? Array.from(new Set(calendarIds.concat(destination)))
            : [];
        var cursor = Date.parse(start);
        var endMs = Date.parse(end);
        var checks = [];
        while (cursor < endMs) {
            var day = new Date(cursor);
            // The API slices days with one fixed offset per request.
            var offset = -day.getTimezoneOffset();
            var localMs = cursor + offset * MINUTE;
            var dayEnd = Math.floor(localMs / (1440 * MINUTE) + 1) * 1440 * MINUTE - offset * MINUTE;
            var until = Math.min(endMs, dayEnd);
            var duration = (until - cursor) / MINUTE;
            if (!Number.isInteger(duration) || duration < 1 || checks.length >= 31) {
                return Promise.reject(new Error("Unsupported availability window"));
            }
            checks.push({
                calendar_ids: ids, window_start: new Date(cursor).toISOString(), window_end: new Date(until).toISOString(),
                timezone_offset_minutes: offset, duration_minutes: duration, max_slots: 1
            });
            cursor = until;
        }
        if (!checks.length) return Promise.reject(new Error("Missing availability window"));
        return Promise.all(checks.map(function (query) {
            return requestSlots(query).then(function (result) {
                if (!(result.searched_calendars > 0) || (ids.length && result.searched_calendars !== ids.length)) {
                    throw new Error("Calendar scope changed");
                }
                return result.free_slots.some(function (slot) {
                    return slot && Date.parse(slot.start) === Date.parse(query.window_start) &&
                        Date.parse(slot.end) === Date.parse(query.window_end);
                });
            });
        })).then(function (free) { return free.every(Boolean); });
    }

    function install() {
        var openButton = document.getElementById("calendar-find-slot");
        if (openButton) openButton.addEventListener("click", open);
        var form = document.getElementById("free-slot-form");
        if (form) {
            form.addEventListener("submit", submit);
            form.addEventListener("input", criteriaChanged);
            form.addEventListener("change", criteriaChanged);
        }
        var modal = document.getElementById("calendar-free-slot-modal");
        if (modal) {
            modal.addEventListener("click", function (event) {
                if (event.target === modal || (event.target.closest && event.target.closest("[data-free-slot-close]"))) close();
            });
        }
        document.addEventListener("keydown", function (event) {
            if (event.key === "Escape") close();
        });
    }

    window.CalendarFreeSlots = {
        open: open,
        close: close,
        submit: submit,
        checkDraft: checkDraft,
        buildRequest: buildRequest,
        visibleRange: visibleRange,
        minutesFromInput: minutesFromInput,
        formatSlot: formatSlot
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", install);
    } else {
        install();
    }
})();
