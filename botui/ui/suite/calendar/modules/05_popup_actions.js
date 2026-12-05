"use strict";

// #3043 — the event popup shipped Edit/Delete buttons with no listeners.
// Wire them to the existing modal and to the calendar PATCH/DELETE routes.
(function () {
    var currentId = null;

    function t(key, fallback) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback);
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

    function inputValue(iso) {
        if (!iso) return "";
        var d = new Date(iso);
        if (isNaN(d.getTime())) return "";
        var pad = function (n) { return String(n).padStart(2, "0"); };
        return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate()) +
            "T" + pad(d.getHours()) + ":" + pad(d.getMinutes());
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
        set("start", inputValue(evt.start_time));
        set("end", inputValue(evt.end_time));
        set("location", evt.location || "");
        set("attendees", Array.isArray(evt.attendees) ? evt.attendees.join(", ") : "");
        var desc = form.querySelector('textarea[name="description"]');
        if (desc) desc.value = evt.description || "";
        form.setAttribute("data-edit-event-id", evt.id);
        modal.classList.remove("hidden");
        hidePopup();
    }

    function reload() {
        if (window.CalendarModule && typeof window.CalendarModule.loadEvents === "function") {
            window.CalendarModule.loadEvents();
        }
    }

    function removeEvent(id) {
        fetch("/api/calendar/events/" + encodeURIComponent(id), { method: "DELETE" })
            .then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                currentId = null;
                hidePopup();
                reload();
            })
            .catch(function (err) {
                if (window.GBToasts && window.GBToasts.show) {
                    window.GBToasts.show(t("nav-calendar", "Calendar"), "Delete failed: " + err.message, "error");
                }
            });
    }

    function confirmDelete(id) {
        var message = t("calendar-delete-confirm", "Delete this event?");
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            window.GBModal.confirm(message, function () { removeEvent(id); }, function () {});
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
                host.classList.remove("hidden");
            })
            .catch(function (err) {
                if (window.GBToasts && window.GBToasts.show) {
                    window.GBToasts.show(t("nav-calendar", "Calendar"), "Load failed: " + err.message, "error");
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

    function attendeeState(eventId) {
        return fetch("/api/calendar/events/" + encodeURIComponent(eventId) + "/attendees",
            { headers: authHeaders() })
            .then(function (r) { return r.ok ? r.json() : []; })
            .catch(function (err) {
                console.debug("[calendar] attendee state unavailable", err);
                return [];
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
                var state = window.CalendarRsvp.render(evt, out[0], out[1]);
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
        if (!token || !window.CalendarRsvp) return;
        if (button) button.disabled = true;
        window.CalendarRsvp.currentEmail().then(function (email) {
            if (!email) throw new Error("no signed-in address");
            return fetch("/api/calendar/events/" + encodeURIComponent(eventId) + "/rsvp", {
                method: "POST",
                headers: { Authorization: "Bearer " + token, "Content-Type": "application/json" },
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
        var payload = {
            title: form.querySelector('[name="title"]').value,
            start_time: new Date(form.querySelector('[name="start"]').value).toISOString(),
            end_time: new Date(form.querySelector('[name="end"]').value).toISOString(),
            organizer: "user",
            all_day: false
        };
        var location = form.querySelector('[name="location"]');
        if (location) payload.location = location.value;
        var desc = form.querySelector('textarea[name="description"]');
        if (desc) payload.description = desc.value;
        var attendees = form.querySelector('[name="attendees"]');
        if (attendees) {
            payload.attendees = attendees.value.split(",").map(function (s) { return s.trim(); }).filter(Boolean);
        }
        fetch("/api/calendar/events/" + encodeURIComponent(id), {
            method: "PUT",
            headers: { "Content-Type": "application/json" },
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
                    window.GBToasts.show(t("nav-calendar", "Calendar"), "Save failed: " + err.message, "error");
                }
            });
    }, true);
})();
