"use strict";

// #3043 — the event popup shipped Edit/Delete buttons with no listeners.
// Wire them to the existing modal and to the calendar PATCH/DELETE routes.
(function () {
    var currentId = null;
    var REMINDER_SELECT = { 5: "5m", 15: "15m", 60: "1h", 1440: "1d" };
    var REMINDER_VALUES = { "5m": 5, "15m": 15, "1h": 60, "1d": 1440 };
    var REPEAT_SELECT = {
        "FREQ=DAILY": "daily",
        "FREQ=WEEKLY": "weekly",
        "FREQ=MONTHLY": "monthly"
    };
    var REPEAT_VALUES = {
        daily: "FREQ=DAILY",
        weekly: "FREQ=WEEKLY",
        monthly: "FREQ=MONTHLY"
    };

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        if (typeof window._t === "function") {
            var value = window._t(key, fallback);
            if (value && value !== key) return value;
        }
        return fallback;
    }

    function eventById(id) {
        var cs = window.__calCS;
        if (!cs || !Array.isArray(cs.events)) return null;
        return cs.events.filter(function (e) { return e.id === id; })[0] || null;
    }

    function inputValue(iso, allDay) {
        if (!iso) return "";
        // An all-day event carries a civil day. Read the stored date part
        // directly so the edit form does not shift it into the previous day.
        if (allDay) {
            var text = String(iso).trim();
            var day = text.slice(0, 10);
            return /^\d{4}-\d{2}-\d{2}$/.test(day) ? day + "T00:00" : "";
        }
        var d = new Date(iso);
        if (isNaN(d.getTime())) return "";
        var pad = function (n) { return String(n).padStart(2, "0"); };
        return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate()) +
            "T" + pad(d.getHours()) + ":" + pad(d.getMinutes());
    }

    // All-day events are serialized at UTC midnight of the chosen civil day:
    // the stored date part is the day, regardless of the viewer's zone.
    function allDayInstant(value) {
        var day = String(value || "").slice(0, 10);
        return /^\d{4}-\d{2}-\d{2}$/.test(day) ? day + "T00:00:00.000Z" : "";
    }

    function hidePopup() {
        var popup = document.getElementById("event-popup");
        if (popup) popup.classList.add("hidden");
    }

    function openEdit(evt) {
        var form = document.getElementById("event-form");
        var modal = document.getElementById("event-modal");
        if (!form || !modal) return;
        var set = function (name, value) {
            var el = form.querySelector('[name="' + name + '"]');
            if (el) el.value = value == null ? "" : value;
        };
        set("title", evt.title || "");
        set("start", inputValue(evt.start_time, evt.all_day === true));
        set("end", inputValue(evt.end_time, evt.all_day === true));
        set("location", evt.location || "");
        set("attendees", Array.isArray(evt.attendees) ? evt.attendees.join(", ") : "");
        // #3156 — the edit form used to ignore the stored series fields, so a
        // PUT rewrote an all-day recurring event as a single non-all-day one.
        var allDay = form.querySelector('[name="all_day"]');
        if (allDay) allDay.checked = evt.all_day === true;
        var reminder = form.querySelector('[name="reminder"]');
        if (reminder) {
            reminder.value = REMINDER_SELECT[evt.reminder_minutes] || "";
        }
        var repeat = form.querySelector('[name="repeat"]');
        if (repeat) {
            repeat.value = REPEAT_SELECT[evt.recurrence] || "";
        }
        var desc = form.querySelector('textarea[name="description"]');
        if (desc) desc.value = evt.description || "";
        // #3156 — the edit form shows the calendar the event lives in; the PUT
        // below sends the select's value, so an untouched edit keeps the
        // original calendar and a changed one moves the event.
        var calendarSelect = form.querySelector('select[name="calendar_id"]');
        if (calendarSelect && window.CalendarModule && window.CalendarModule.__populateCalendarSelect) {
            window.CalendarModule.__populateCalendarSelect(calendarSelect).then(function () {
                if (evt.calendar_id) calendarSelect.value = evt.calendar_id;
            });
        }
        form.setAttribute("data-edit-event-id", evt.id);
        modal.classList.remove("hidden");
        hidePopup();
    }

    function reload() {
        if (window.CalendarModule && typeof window.CalendarModule.loadEvents === "function") {
            window.CalendarModule.loadEvents();
        }
    }

    function removeEvent(id, notify) {
        fetch("/api/calendar/events/" + encodeURIComponent(id) + (notify === "always" ? "?notify=always" : ""),
            { method: "DELETE", headers: authHeaders() })
            .then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                return notify === "always" ? r.json().catch(function () { return null; }) : null;
            })
            .then(function (result) {
                currentId = null;
                hidePopup();
                reload();
                if (result && result.delivery && window.GBToasts && window.GBToasts.show) {
                    var sent = result.delivery.sent || 0;
                    var failed = result.delivery.failed || 0;
                    window.GBToasts.show(
                        t("nav-calendar", "Calendar"),
                        t("calendar-delivery-result", "Sent {sent}, failed {failed}", { sent: sent, failed: failed }),
                        failed ? "warning" : "success"
                    );
                }
            })
            .catch(function (err) {
                if (window.GBToasts && window.GBToasts.show) {
                    window.GBToasts.show(
                        t("nav-calendar", "Calendar"),
                        t("calendar-delete-failed", "Delete failed: {error}", { error: err.message }),
                        "error"
                    );
                }
            });
    }

    function confirmDelete(id) {
        var message = t("calendar-delete-confirm", "Delete this event?");
        var proceed = function () {
            var evt = eventById(id);
            var guests = evt && Array.isArray(evt.attendees) ? evt.attendees.length : 0;
            // #3463 — a cancellation is a mail; ask before sending it.
            if (!window.CalendarDirect || typeof window.CalendarDirect.confirmNotify !== "function") {
                removeEvent(id, "never");
                return;
            }
            window.CalendarDirect.confirmNotify("cancellation", guests).then(function (choice) {
                if (choice === "cancel") return;
                removeEvent(id, choice);
            });
        };
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            window.GBModal.confirm(message, proceed, function () {});
            return;
        }
        // No GBModal means the shell's modal layer never loaded: refusing the
        // action is safer than opening a native dialog the design system does
        // not own.
        if (typeof window.gbLogError === "function") {
            window.gbLogError(new Error("GBModal unavailable"), "removeEvent");
        }
        return;
    }

    // The "Add calendar" button targets #calendar-modal-content, which the
    // shell never creates. Fetch the fragment and host it in a real modal.
    //
    // #3156 — the injected fragment is a plain form whose `hx-post` would have
    // sent form-encoded fields to a JSON handler (`handlers/calendars.rs:4`), and
    // htmx never processes content written with `innerHTML`. The submit is
    // handled here instead, against the same route.
    function bindCalendarForm(host) {
        var form = host.querySelector(".calendar-form");
        if (!form || form.dataset.gbCalendarBound) return;
        form.dataset.gbCalendarBound = "1";
        form.addEventListener("submit", function (e) {
            e.preventDefault();
            var nameInput = form.querySelector('input[name="name"]');
            var colorInput = form.querySelector('input[name="color"]:checked');
            var name = nameInput ? String(nameInput.value || "").trim() : "";
            if (!name) return;
            var payload = { name: name };
            if (colorInput) payload.color = colorInput.value;
            fetch("/api/calendar/calendars", {
                method: "POST",
                headers: jsonHeaders(),
                body: JSON.stringify(payload)
            })
                .then(function (r) {
                    if (!r.ok) throw new Error("HTTP " + r.status);
                    window.GBCloseCalendarModal();
                    refreshCalendars();
                })
                .catch(function (err) {
                    if (window.GBToasts && window.GBToasts.show) {
                        window.GBToasts.show(
                            t("nav-calendar", "Calendar"),
                            t("calendar-create-failed", "Could not create the calendar.") + " (" + err.message + ")",
                            "error"
                        );
                    }
                });
        });
    }

    function refreshCalendars() {
        if (window.htmx && typeof window.htmx.ajax === "function") {
            window.htmx.ajax("GET", "/api/ui/calendar/calendars", {
                target: "#calendars-list",
                swap: "innerHTML"
            });
        }
        reload();
    }

    function showCalendarForm() {
        var host = document.getElementById("calendar-modal-content");
        if (!host) {
            host = document.createElement("div");
            host.className = "modal hidden";
            host.id = "calendar-modal-content";
            var inner = document.createElement("div");
            inner.className = "modal-content";
            host.appendChild(inner);
            document.body.appendChild(host);
        }
        fetch("/api/ui/calendar/calendars/new")
            .then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                return r.text();
            })
            .then(function (html) {
                var inner = host.querySelector(".modal-content");
                if (!inner) return;
                inner.innerHTML = html.replace(/closeModal\(\)/g, "window.GBCloseCalendarModal()");
                bindCalendarForm(host);
                host.classList.remove("hidden");
            })
            .catch(function (err) {
                if (window.GBToasts && window.GBToasts.show) {
                    window.GBToasts.show(
                        t("nav-calendar", "Calendar"),
                        t("calendar-load-failed", "Could not load: {error}", { error: err.message }),
                        "error"
                    );
                }
            });
    }

    window.GBCloseCalendarModal = function () {
        var host = document.getElementById("calendar-modal-content");
        if (host) host.classList.add("hidden");
    };

    // #3212 — the popup shipped without the guest list and printed the raw
    // calendar UUID. Both live here: the attendee rows come from the per-event
    // endpoint, the calendar name from the calendar list.
    function authHeaders() {
        var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
        return token ? { Authorization: "Bearer " + token } : {};
    }

    function jsonHeaders() {
        return Object.assign({ "Content-Type": "application/json" }, authHeaders());
    }

    function attendeeState(eventId) {
        // #3362 — a failed lookup is not an empty guest list. Callers need to
        // tell "no attendees" apart from "could not ask the server".
        return fetch("/api/calendar/events/" + encodeURIComponent(eventId) + "/attendees",
            { headers: authHeaders() })
            .then(function (r) {
                if (!r.ok) return { ok: false, status: r.status };
                return r.json().then(function (list) {
                    return { ok: true, rows: Array.isArray(list) ? list : [] };
                });
            })
            .catch(function (err) {
                console.debug("[calendar] attendee state unavailable", err);
                return { ok: false, status: 0 };
            });
    }

    function applyCalendarName(id) {
        var evt = eventById(id);
        var nameEl = document.getElementById("popup-calendar");
        var rowEl = document.getElementById("popup-calendar-row");
        if (!nameEl || !rowEl) return;
        var name = evt && window.CalendarRsvp
            ? window.CalendarRsvp.calendarName(evt.calendar_id) : "";
        nameEl.textContent = name;
        // Unknown (or not loaded yet) hides the row instead of showing an id.
        rowEl.hidden = !name;
    }

    function renderAttendees(id) {
        var evt = eventById(id);
        var row = document.getElementById("popup-attendees-row");
        var list = document.getElementById("popup-attendees");
        var actions = document.getElementById("popup-rsvp");
        var heading = document.getElementById("popup-attendees-heading");
        var status = document.getElementById("popup-rsvp-status");
        if (!evt || !row || !list || !actions || !window.CalendarRsvp) return;
        row.hidden = false;
        actions.hidden = true;
        actions.innerHTML = "";
        if (status) status.textContent = "";
        Promise.all([attendeeState(id), window.CalendarRsvp.currentEmail()])
            .then(function (out) {
                if (currentId !== id) return;
                var lookup = out[0];
                if (!lookup || lookup.ok !== true) {
                    row.hidden = false;
                    actions.hidden = true;
                    actions.innerHTML = "";
                    if (heading) heading.textContent = t("calendar-attendees-heading", "Guests");
                    list.innerHTML = '<p class="popup-rsvp-status" role="status" aria-live="polite">' +
                        t("calendar-attendees-error", "Could not load the guest list.") + "</p>" +
                        '<button type="button" class="btn-secondary" data-attendees-retry>' +
                        t("action-retry", "Retry") + "</button>";
                    var retry = list.querySelector("[data-attendees-retry]");
                    if (retry) retry.addEventListener("click", function () { renderAttendees(id); });
                    return;
                }
                var state = window.CalendarRsvp.render(evt, lookup.rows, out[1]);
                row.hidden = state.count === 0;
                if (heading) heading.textContent = window.CalendarRsvp.calendarHeading(state.count);
                list.innerHTML = state.html;
                if (!state.isGuest) return;
                actions.innerHTML = window.CalendarRsvp.actionsHtml(state.selfStatus);
                actions.hidden = false;
            });
    }
    // A guest answers from the popup with the address the backend knows, so
    // the attendee row (organizer's status) and the popup agree immediately.
    function answerRsvp(eventId, answerStatus, button) {
        var status = document.getElementById("popup-rsvp-status");
        var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
        if (!token && window.GBSession && typeof window.GBSession.token === "function") {
            token = window.GBSession.token() || "";
        }
        if (!token && !window.__GB_COOKIE_SESSION__) return;
        if (!window.CalendarRsvp) return;
        if (button) button.disabled = true;
        window.CalendarRsvp.currentEmail().then(function (email) {
            if (!email) throw new Error("no signed-in address");
            return fetch("/api/calendar/events/" + encodeURIComponent(eventId) + "/rsvp", {
                method: "POST",
                headers: token
                    ? { Authorization: "Bearer " + token, "Content-Type": "application/json" }
                    : { "Content-Type": "application/json" },
                body: JSON.stringify({ email: email, status: answerStatus, comment: "" }),
            });
        }).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            if (status) status.textContent = t("calendar-rsvp-saved", "Your answer was saved.");
            renderAttendees(eventId);
        }).catch(function (err) {
            console.warn("[calendar] RSVP failed", err);
            if (button) button.disabled = false;
            if (status) status.textContent = t("calendar-rsvp-failed", "Could not save your answer.");
        });
    }
    var baseShow = window.CalendarModule && window.CalendarModule.showEventPopup;
    if (baseShow && typeof baseShow === "function") {
        window.CalendarModule.showEventPopup = function (e, id) {
            currentId = id;
            var result = baseShow(e, id);
            applyCalendarName(id);
            renderAttendees(id);
            // #3218 — the shared goal picker mounts on the opened event.
            document.dispatchEvent(new CustomEvent("calendar:event-opened", {
                detail: { id: id }
            }));
            if (window.CalendarRsvp) {
                window.CalendarRsvp.loadCalendars().then(function () {
                    if (currentId === id) applyCalendarName(id);
                });
            }
            return result;
        };
    }
    // Chips are wired to the module's private showEventPopup(), so the
    // exported wrapper above is not enough. Capture the chip click and
    // resolve its event from the shared calendar state by title.
    document.addEventListener("click", function (e) {
        var chip = e.target.closest && e.target.closest(".event-chip-week");
        if (chip) {
            var label = (chip.textContent || "").trim();
            var matches = (window.__calCS && Array.isArray(window.__calCS.events))
                ? window.__calCS.events.filter(function (x) { return (x.title || "").trim() === label; }) : [];
            if (matches.length === 1) currentId = matches[0].id;
        }
    }, true);
    document.addEventListener("click", function (e) {
        if (e.target.closest('[data-i18n-title="calendar-add-calendar"]')) {
            e.preventDefault();
            e.stopPropagation();
            showCalendarForm();
            return;
        }
        if (!currentId) return;
        var rsvpButton = e.target.closest("#popup-rsvp .rsvp-action");
        if (rsvpButton) {
            answerRsvp(currentId, rsvpButton.dataset.rsvpStatus, rsvpButton);
            return;
        }
        if (e.target.closest("#edit-event")) {
            var evt = eventById(currentId);
            if (evt) openEdit(evt);
            return;
        }
        if (e.target.closest("#delete-event")) confirmDelete(currentId);
    });
    // The shipped submit handler always POSTs; intercept edits before it so
    // editing an existing event does not create a duplicate.
    document.addEventListener("submit", function (e) {
        var form = e.target;
        if (!form || form.id !== "event-form") return;
        var id = form.getAttribute("data-edit-event-id");
        if (!id) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        var allDayField = form.querySelector('[name="all_day"]');
        var isAllDay = !!allDayField && allDayField.checked;
        var startInput = form.querySelector('[name="start"]');
        var endInput = form.querySelector('[name="end"]');
        var payload = {
            title: form.querySelector('[name="title"]').value,
            start_time: isAllDay
                ? allDayInstant(startInput.value)
                : new Date(startInput.value).toISOString(),
            end_time: isAllDay
                ? allDayInstant(endInput.value)
                : new Date(endInput.value).toISOString(),
            organizer: "user",
            // #3156 — all_day/recurrence/reminder/calendar were dropped or
            // hardcoded here; the PUT now carries the form's (pre-filled)
            // values so editing keeps the series and the day-long flag.
            all_day: isAllDay
        };
        var reminderField = form.querySelector('[name="reminder"]');
        if (reminderField) {
            payload.reminder_minutes = REMINDER_VALUES[reminderField.value] || null;
        }
        var repeatField = form.querySelector('[name="repeat"]');
        if (repeatField) {
            payload.recurrence = REPEAT_VALUES[repeatField.value] || null;
        }
        var evt = eventById(id);
        // #3156 — the calendar <select> is the source of truth for the save;
        // the stored event is only the fallback when the list is unavailable.
        var calendarSelect = form.querySelector('select[name="calendar_id"]');
        var chosenCalendar = calendarSelect && calendarSelect.value;
        if (chosenCalendar) {
            payload.calendar_id = chosenCalendar;
        } else if (evt && evt.calendar_id) {
            payload.calendar_id = evt.calendar_id;
        }
        var location = form.querySelector('[name="location"]');
        if (location) payload.location = location.value;
        var desc = form.querySelector('textarea[name="description"]');
        if (desc) payload.description = desc.value;
        var attendees = form.querySelector('[name="attendees"]');
        if (attendees) {
            payload.attendees = attendees.value.split(",").map(function (s) { return s.trim(); }).filter(Boolean);
        }
        // #3463 — updates with guests are mailed only after the organizer says
        // "Send"; the backend ignores the flag when nothing material changed.
        var guests = payload.attendees ? payload.attendees.length : 0;
        var send = function (choice) {
            if (choice === "cancel") return;
            payload.notify = choice === "always" ? "always" : "never";
            fetch("/api/calendar/events/" + encodeURIComponent(id), {
                method: "PUT",
                headers: jsonHeaders(),
                body: JSON.stringify(payload)
            })
                .then(function (r) {
                    if (!r.ok) throw new Error("HTTP " + r.status);
                    form.removeAttribute("data-edit-event-id");
                    var modal = document.getElementById("event-modal");
                    if (modal) modal.classList.add("hidden");
                    form.reset();
                    currentId = null;
                    reload();
                })
                .catch(function (err) {
                    if (window.GBToasts && window.GBToasts.show) {
                        window.GBToasts.show(
                            t("nav-calendar", "Calendar"),
                            t("calendar-save-failed", "Failed to save event") + " (" + err.message + ")",
                            "error"
                        );
                    }
                });
        };
        if (!window.CalendarDirect || typeof window.CalendarDirect.confirmNotify !== "function") {
            // Legacy/test context without the confirmation helper: never mail.
            send("never");
            return;
        }
        window.CalendarDirect.confirmNotify("update", guests).then(send);
    }, true);
})();
