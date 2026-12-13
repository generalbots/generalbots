"use strict";

// #3510 — "Find a time": asks `POST /api/calendar/free-slots` for windows in
// the week (or day/month) on screen where every selected calendar is free, then
// hands the chosen window to the quick-create popover. Calendars are the ones
// the caller already sees; shared ones are labelled so a slot is known to be a
// shared slot.
(function () {
    var calendars = null;
    var calendarsPromise = null;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function esc(value) {
        var div = document.createElement("div");
        div.textContent = value == null ? "" : String(value);
        return div.innerHTML;
    }

    function pad(n) {
        return String(n).padStart(2, "0");
    }

    function localInput(date) {
        return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
            "T" + pad(date.getHours()) + ":" + pad(date.getMinutes());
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
        if (!isFinite(hours) || !isFinite(minutes)) return null;
        return Math.max(0, Math.min(24 * 60, hours * 60 + minutes));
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

    function close() {
        var modal = document.getElementById("calendar-free-slot-modal");
        if (modal) modal.classList.add("hidden");
    }

    function useSlot(slot) {
        var start = new Date(slot.start);
        var end = new Date(slot.end);
        var available = Math.round((end.getTime() - start.getTime()) / 60000);
        var field = document.getElementById("free-slot-duration");
        var wanted = Math.max(15, Math.round(Number(field ? field.value : 30) || 30));
        var minutes = Math.max(15, Math.min(wanted, available));
        var startMinutes = start.getHours() * 60 + start.getMinutes();
        close();
        if (window.CalendarDirect && typeof window.CalendarDirect.openQuickCreate === "function") {
            window.CalendarDirect.openQuickCreate(new Date(start), startMinutes, startMinutes + minutes);
        }
    }

    function render(response) {
        var list = document.getElementById("free-slot-results");
        var busy = document.getElementById("free-slot-busy");
        if (!list) return;
        list.innerHTML = "";
        var slots = response && Array.isArray(response.free_slots) ? response.free_slots : [];
        if (!slots.length) {
            status(t("calendar-free-slot-empty", "No shared free slot in this window"));
        } else {
            status(t("calendar-free-slot-results", "{count} free windows across {calendars} calendars", {
                count: slots.length,
                calendars: response.searched_calendars || 0
            }));
        }
        slots.forEach(function (slot) {
            var item = document.createElement("li");
            var button = document.createElement("button");
            button.type = "button";
            button.setAttribute("data-slot-start", slot.start);
            button.setAttribute("data-slot-end", slot.end);
            button.setAttribute("aria-label", formatSlot(slot) + ". " + t("calendar-free-slot-use", "Use this time"));
            var label = document.createElement("span");
            label.textContent = formatSlot(slot);
            var action = document.createElement("span");
            action.className = "free-slot-use";
            action.textContent = t("calendar-free-slot-use", "Use this time");
            button.appendChild(label);
            button.appendChild(action);
            button.addEventListener("click", function () { useSlot(slot); });
            item.appendChild(button);
            list.appendChild(item);
        });
        if (busy) {
            var shared = response && Array.isArray(response.busy)
                ? response.busy.filter(function (block) { return block.shared; })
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
            box.type = "checkbox";
            box.value = calendar.id;
            box.checked = calendar.visible !== false;
            var name = document.createElement("span");
            name.textContent = calendar.name || "";
            label.appendChild(box);
            label.appendChild(name);
            if (calendar.shared) {
                var tag = document.createElement("span");
                tag.className = "free-slot-shared";
                tag.textContent = t("calendar-free-slot-shared", "Shared");
                label.appendChild(tag);
            }
            host.appendChild(label);
        });
    }

    function loadCalendars() {
        if (calendars) return Promise.resolve(calendars);
        if (calendarsPromise) return calendarsPromise;
        calendarsPromise = fetch("/api/calendar/calendars", { credentials: "same-origin", headers: authHeaders() })
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return response.json();
            })
            .then(function (data) {
                calendars = data && Array.isArray(data.calendars) ? data.calendars : [];
                return calendars;
            })
            .catch(function (error) {
                calendarsPromise = null;
                throw error;
            });
        return calendarsPromise;
    }

    function open() {
        var modal = document.getElementById("calendar-free-slot-modal");
        if (!modal) return;
        var range = visibleRange();
        if (!range) return;
        var windowNode = document.getElementById("free-slot-window");
        if (windowNode) {
            windowNode.textContent = t("calendar-free-slot-window", "Searching {range}", {
                range: fmtDate(range.start) + " – " + fmtDate(new Date(range.end.getTime() - 1))
            });
        }
        modal.dataset.windowStart = range.start.toISOString();
        modal.dataset.windowEnd = range.end.toISOString();
        modal.classList.remove("hidden");
        status("");
        var results = document.getElementById("free-slot-results");
        if (results) results.innerHTML = "";
        loadCalendars().then(fillCalendars).catch(function () {
            fillCalendars([]);
            status(t("calendar-free-slot-error", "Could not search for free slots"));
        });
        var duration = document.getElementById("free-slot-duration");
        if (duration) duration.focus();
    }

    function submit(event) {
        if (event) event.preventDefault();
        var modal = document.getElementById("calendar-free-slot-modal");
        if (!modal || !modal.dataset.windowStart) return;
        var range = { start: modal.dataset.windowStart, end: modal.dataset.windowEnd };
        var body = buildRequest(range, {
            duration: document.getElementById("free-slot-duration")
                ? document.getElementById("free-slot-duration").value : 30,
            dayStart: minutesFromInput(document.getElementById("free-slot-day-start")
                ? document.getElementById("free-slot-day-start").value : "00:00"),
            dayEnd: minutesFromInput(document.getElementById("free-slot-day-end")
                ? document.getElementById("free-slot-day-end").value : "24:00"),
            calendarIds: selectedCalendarIds()
        });
        status(t("calendar-free-slot-searching", "Searching…"));
        var results = document.getElementById("free-slot-results");
        if (results) results.innerHTML = "";
        var busy = document.getElementById("free-slot-busy");
        if (busy) busy.hidden = true;
        fetch("/api/calendar/free-slots", {
            method: "POST",
            credentials: "same-origin",
            headers: Object.assign({ "Content-Type": "application/json" }, authHeaders()),
            body: JSON.stringify(body)
        }).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        }).then(render).catch(function () {
            status(t("calendar-free-slot-error", "Could not search for free slots"));
        });
    }

    function install() {
        var openButton = document.getElementById("calendar-find-slot");
        if (openButton) openButton.addEventListener("click", open);
        var form = document.getElementById("free-slot-form");
        if (form) form.addEventListener("submit", submit);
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
