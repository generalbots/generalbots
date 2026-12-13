"use strict";

// #3463 — direct manipulation for Calendar: click/drag to create, drag to move,
// edges to resize, keyboard equivalents and iMIP confirmation. Geometry comes
// from the rendered grid, so day and week views share the code. #3510 adds the
// live conflict preview while a chip/range is dragged. Dialogs live in
// calendar-invite-prompt.js.
(function () {
    var CS = window.__calCS;
    if (!CS) return;

    var SNAP = 15;
    var DAY_MS = 86400000;
    var MIN_DURATION = SNAP;
    var dragState = null;
    var undoEntry = null;
    var suppressClick = false;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function esc(value) {
        var div = document.createElement("div");
        div.textContent = value == null ? "" : String(value);
        return div.innerHTML;
    }

    function snap(minutes) {
        return Math.max(0, Math.min(24 * 60, Math.round(minutes / SNAP) * SNAP));
    }

    function startOfDay(date) {
        var copy = new Date(date);
        copy.setHours(0, 0, 0, 0);
        return copy;
    }

    function withMinutes(day, minutes) {
        var date = startOfDay(day);
        date.setMinutes(minutes);
        return date;
    }

    function weekStart() {
        return window.CalendarModule.getWeekStart(CS.selectedDate);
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

    function civilDay(value, addDays) {
        var day = String(value || "").slice(0, 10);
        var parts = day.split("-");
        if (parts.length !== 3) return new Date(value);
        return new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]) + (addDays || 0), 12, 0, 0, 0);
    }

    function eventById(id) {
        return (CS.events || []).filter(function (row) { return String(row.id) === String(id); })[0] || null;
    }

    function announce(message) {
        var status = document.getElementById("calendar-a11y-status");
        if (status) status.textContent = message;
    }

    function notifyToast(message, actionLabel, action) {
        var api = calendarPromptApi();
        if (api.toast) api.toast(message, actionLabel, action);
        else announce(message);
    }

    function calendarPromptApi() {
        return window.CalendarPrompt || {};
    }

    // #3510 — one hook for the live preview, kept tiny so the geometry code
    // stays readable. Both helpers tolerate the preview module being absent.
    function previewConflict(start, end, excludeId, calendarId) {
        var api = window.CalendarConflicts;
        if (api && typeof api.preview === "function") {
            api.preview({ start: start, end: end, excludeId: excludeId, calendarId: calendarId });
        }
    }

    function clearConflictPreview() {
        var api = window.CalendarConflicts;
        if (api && typeof api.clear === "function") api.clear();
    }

    // ---- geometry ---------------------------------------------------------

    function columnOf(clientX, clientY) {
        var element = document.elementFromPoint(clientX, clientY);
        if (!element || !element.closest) return null;
        var column = element.closest("#week-grid .day-column");
        if (column) {
            var columns = Array.prototype.slice.call(document.querySelectorAll("#week-grid .day-column"));
            return { container: column, day: columns.indexOf(column), week: true, element: element };
        }
        if (element.closest("#day-events") || element.closest("#day-view")) {
            return { container: document.getElementById("day-events"), day: 0, week: false, element: element };
        }
        return null;
    }

    function minutesAt(container, clientY) {
        var rect = container.getBoundingClientRect();
        if (!rect.height) return 0;
        return snap(((clientY - rect.top) / rect.height) * 24 * 60);
    }

    function columnDay(index, week) {
        if (!week) return new Date(CS.selectedDate);
        var start = weekStart();
        var day = new Date(start);
        day.setDate(start.getDate() + index);
        return day;
    }

    function showGhost(container, topMinutes, endMinutes) {
        clearGhost();
        var hourHeight = container.getBoundingClientRect().height / 24;
        var ghost = document.createElement("div");
        ghost.className = "calendar-ghost";
        ghost.style.top = (topMinutes / 60) * hourHeight + "px";
        ghost.style.height = Math.max(6, ((endMinutes - topMinutes) / 60) * hourHeight) + "px";
        container.appendChild(ghost);
    }

    function clearGhost() {
        document.querySelectorAll(".calendar-ghost").forEach(function (node) { node.remove(); });
    }

    // ---- drag to create ---------------------------------------------------

    function beginRange(event) {
        var target = columnOf(event.clientX, event.clientY);
        if (!target || !target.container) return;
        if (event.target.closest(".event-chip-week") || event.target.closest(".event-chip-day")) return;
        dragState = {
            mode: "range",
            startDay: target.day,
            startMinutes: minutesAt(target.container, event.clientY),
            week: target.week,
            moved: false,
            startX: event.clientX,
            startY: event.clientY
        };
        if (target.container.setPointerCapture) target.container.setPointerCapture(event.pointerId);
    }

    function moveRange(event) {
        if (!dragState || dragState.mode !== "range") return;
        var target = columnOf(event.clientX, event.clientY);
        if (!target || !target.container) return;
        dragState.moved = dragState.moved ||
            Math.abs(event.clientX - dragState.startX) > 4 ||
            Math.abs(event.clientY - dragState.startY) > 4;
        if (target.day !== dragState.startDay || target.week !== dragState.week) return;
        var endMinutes = minutesAt(target.container, event.clientY);
        var top = Math.min(dragState.startMinutes, endMinutes);
        var bottom = Math.max(dragState.startMinutes, endMinutes);
        showGhost(target.container, top, Math.max(bottom, top + MIN_DURATION));
        var day = columnDay(target.day, target.week);
        previewConflict(
            withMinutes(day, top),
            withMinutes(day, Math.max(bottom, top + MIN_DURATION))
        );
    }

    function endRange(event) {
        if (!dragState || dragState.mode !== "range") return;
        var state = dragState;
        dragState = null;
        clearGhost();
        clearConflictPreview();
        var target = columnOf(event.clientX, event.clientY);
        if (!target || !target.container) return;
        var endMinutes = minutesAt(target.container, event.clientY);
        var day = columnDay(state.startDay, state.week);
        var startMinutes = state.startMinutes;
        var end;
        if (target.day === state.startDay && target.week === state.week &&
            state.moved && Math.abs(endMinutes - state.startMinutes) >= SNAP) {
            startMinutes = Math.min(state.startMinutes, endMinutes);
            end = withMinutes(day, Math.max(state.startMinutes, endMinutes));
        } else {
            end = new Date(withMinutes(day, startMinutes).getTime() + 60 * 60000);
        }
        if (calendarPromptApi().openQuickCreate) {
            calendarPromptApi().openQuickCreate(day, startMinutes, (end - withMinutes(day, 0)) / 60000);
        }
        announce(t("calendar-create-announce", "New event at {time}", {
            time: withMinutes(day, startMinutes).toLocaleTimeString()
        }));
    }

    // ---- move / resize ----------------------------------------------------

    function beginDrag(event, chip) {
        var id = chip.getAttribute("data-event-id");
        var evt = eventById(id);
        if (!evt || evt.all_day) return;
        var target = columnOf(event.clientX, event.clientY);
        if (!target) return;
        var rect = chip.getBoundingClientRect();
        var offset = event.clientY - rect.top;
        var mode = "move";
        if (offset <= 10) mode = "resize-start";
        else if (rect.bottom - event.clientY <= 10) mode = "resize-end";
        dragState = {
            mode: mode,
            id: id,
            pointerId: event.pointerId,
            startX: event.clientX,
            startY: event.clientY,
            originStart: new Date(evt.start_time),
            originEnd: new Date(evt.end_time),
            originDay: target.day,
            originWeek: target.week,
            moved: false,
            chip: chip
        };
        if (chip.setPointerCapture) chip.setPointerCapture(event.pointerId);
        chip.classList.add("dragging");
        event.preventDefault();
    }

    function moveDrag(event) {
        if (!dragState || dragState.mode === "range") return;
        var target = columnOf(event.clientX, event.clientY);
        if (!target || !target.container) return;
        dragState.moved = dragState.moved ||
            Math.abs(event.clientY - dragState.startY) > 3 ||
            Math.abs(event.clientX - dragState.startX) > 3;
        var minutes = minutesAt(target.container, event.clientY) - minutesAt(target.container, dragState.startY);
        if (dragState.mode === "move" && dragState.originWeek) {
            var dayDelta = (target.day - dragState.originDay) * 24 * 60;
            minutes += dayDelta;
        }
        var start = new Date(dragState.originStart.getTime() + minutes * 60000);
        var end = new Date(dragState.originEnd.getTime() + minutes * 60000);
        if (dragState.mode === "resize-start") {
            if (start >= dragState.originEnd) start = new Date(dragState.originEnd.getTime() - MIN_DURATION * 60000);
        } else if (dragState.mode === "resize-end") {
            if (end <= dragState.originStart) end = new Date(dragState.originStart.getTime() + MIN_DURATION * 60000);
        }
        dragState.preview = { start: start, end: end };
        var label = start.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) + " – " +
            end.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
        dragState.chip.classList.add("previewing");
        dragState.chip.setAttribute("aria-label", dragState.chip.textContent.trim() + " → " + label);
    }

    function endDrag() {
        if (!dragState || dragState.mode === "range") return;
        var state = dragState;
        dragState = null;
        if (state.chip) state.chip.classList.remove("dragging", "previewing");
        if (state.moved) suppressClick = true;
        if (!state.moved || !state.preview) return;
        var before = { start: state.originStart, end: state.originEnd };
        var after = state.preview;
        if (Math.abs(after.start - before.start) < SNAP * 60000 &&
            Math.abs(after.end - before.end) < SNAP * 60000) {
            window.CalendarModule.drawEvents();
            return;
        }
        var evt = eventById(state.id);
        if (!evt) return;
        applyTimeChange(evt, after.start, after.end, before);
    }

    // ---- persistence ------------------------------------------------------

    function applyTimeChange(evt, start, end, before, quiet) {
        var guests = Array.isArray(evt.attendees) ? evt.attendees.length : 0;
        var ask = calendarPromptApi().askNotify
            ? calendarPromptApi().askNotify("update", guests)
            : Promise.resolve("never");
        ask.then(function (decision) {
            if (decision === "cancel") {
                window.CalendarModule.drawEvents();
                return;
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
            fetch("/api/calendar/events/" + encodeURIComponent(evt.id), {
                method: "PUT",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(body)
            }).then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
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
                notifyToast(t("calendar-save-failed", "Failed to save event") + " (" + error.message + ")", null, null);
            });
        });
    }

    function undoLast() {
        if (!undoEntry) return;
        var evt = eventById(undoEntry.id);
        if (!evt) return;
        var restore = undoEntry.before;
        undoEntry = null;
        applyTimeChange(evt, restore.start, restore.end, restore, true);
        notifyToast(t("calendar-undone", "Change undone"), null, null);
    }

    // ---- keyboard ---------------------------------------------------------

    function chipKeydown(event) {
        var chip = event.target && event.target.closest ? event.target.closest(".event-chip-week, .event-chip-day") : null;
        if (!chip) return;
        var evt = eventById(chip.getAttribute("data-event-id"));
        if (!evt) return;
        // An all-day event moves in whole days; shifting it by minutes would
        // also turn its civil day into an arbitrary instant.
        if (evt.all_day === true) {
            if (event.altKey) return;
            event.preventDefault();
            event.stopPropagation();
            var shift = (event.key === "ArrowLeft" || event.key === "ArrowUp") ? -1 : 1;
            var allStart = civilDay(evt.start_time, shift);
            var allEnd = civilDay(evt.end_time || evt.start_time, shift);
            applyTimeChange(evt, allStart, allEnd, {
                start: civilDay(evt.start_time),
                end: civilDay(evt.end_time || evt.start_time)
            });
            return;
        }
        var delta = 0;
        if (event.key === "ArrowUp" || event.key === "ArrowLeft") delta = -SNAP;
        else if (event.key === "ArrowDown" || event.key === "ArrowRight") delta = SNAP;
        else return;
        event.preventDefault();
        event.stopPropagation();
        var dayShift = event.shiftKey ? (event.key === "ArrowLeft" || event.key === "ArrowUp" ? -DAY_MS : DAY_MS) : 0;
        var start = new Date(new Date(evt.start_time).getTime() + delta * 60000 + dayShift);
        var end = new Date(new Date(evt.end_time).getTime() + delta * 60000 + dayShift);
        if (event.altKey) {
            // Alt resizes: keep the start fixed and move the end (ArrowDown grows).
            if (event.key === "ArrowUp") end = new Date(Math.max(start.getTime() + MIN_DURATION * 60000, end.getTime()));
            if (end <= start) end = new Date(start.getTime() + MIN_DURATION * 60000);
        }
        var before = { start: new Date(evt.start_time), end: new Date(evt.end_time) };
        applyTimeChange(evt, start, end, before);
    }

    // ---- wiring -----------------------------------------------------------

    function enhanceChips() {
        document.querySelectorAll(".event-chip-week, .event-chip-day").forEach(function (chip) {
            if (!chip.getAttribute("data-event-id")) {
                var title = (chip.textContent || "").trim();
                var matches = (CS.events || []).filter(function (row) { return (row.title || "").trim() === title; });
                if (matches.length === 1) chip.setAttribute("data-event-id", matches[0].id);
            }
            chip.tabIndex = 0;
            chip.setAttribute("role", "button");
            var evt = eventById(chip.getAttribute("data-event-id"));
            if (evt) chip.setAttribute("aria-label", evt.title + ", " + new Date(evt.start_time).toLocaleString());
        });
    }

    function install() {
        var currentDraw = window.CalendarModule.drawEvents;
        if (currentDraw && !window.CalendarModule.__directWrapped) {
            window.CalendarModule.__directWrapped = true;
            window.CalendarModule.drawEvents = function () {
                currentDraw.apply(window.CalendarModule, arguments);
                enhanceChips();
            };
        }

        var containers = [document.getElementById("week-grid"), document.getElementById("day-events")];
        containers.forEach(function (container) {
            if (!container) return;
            container.addEventListener("pointerdown", beginRange);
            container.addEventListener("pointerdown", function (event) {
                var chip = event.target.closest ? event.target.closest(".event-chip-week, .event-chip-day") : null;
                if (chip) beginDrag(event, chip);
            });
            container.addEventListener("pointermove", moveRange);
            container.addEventListener("pointermove", moveDrag);
            container.addEventListener("pointerup", endRange);
            container.addEventListener("pointerup", endDrag);
            container.addEventListener("pointercancel", function () { dragState = null; clearGhost(); });
        });

        document.addEventListener("click", function (event) {
            var chip = event.target.closest ? event.target.closest(".event-chip-week, .event-chip-day") : null;
            if (suppressClick && chip) {
                suppressClick = false;
                event.stopPropagation();
                event.preventDefault();
            }
        }, true);

        document.addEventListener("keydown", function (event) {
            if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
                if (undoEntry && !/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName)) {
                    event.preventDefault();
                    undoLast();
                }
                return;
            }
            if (!/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName)) chipKeydown(event);
        }, true);

        window.CalendarDirect = {
            confirmNotify: function (kind, guests) {
                return calendarPromptApi().askNotify ? calendarPromptApi().askNotify(kind, guests) : Promise.resolve("never");
            },
            settleNotify: function (choice) {
                if (calendarPromptApi().settleNotify) calendarPromptApi().settleNotify(choice);
            },
            openQuickCreate: function (day, start, end) {
                if (calendarPromptApi().openQuickCreate) calendarPromptApi().openQuickCreate(day, start, end);
            },
            closeQuickCreate: function () {
                if (calendarPromptApi().closeQuickCreate) calendarPromptApi().closeQuickCreate();
            },
            applyTimeChange: applyTimeChange,
            announce: announce
        };
    }

    window.CalendarTime = { snap: snap, withMinutes: withMinutes, startOfDay: startOfDay, iso: iso };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", install);
    } else {
        install();
    }
})();
