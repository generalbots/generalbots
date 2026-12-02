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

    var baseShow = window.CalendarModule && window.CalendarModule.showEventPopup;
    if (baseShow && typeof baseShow === "function") {
        window.CalendarModule.showEventPopup = function (e, id) {
            currentId = id;
            var result = baseShow(e, id);
            // #3041 — show the invited guests in the popup instead of hiding
            // the attendees array behind the API only.
            var evt = eventById(id);
            var popup = document.getElementById("event-popup");
            var existing = popup && popup.querySelector(".attendee-badge");
            if (existing) existing.remove();
            if (evt && popup && Array.isArray(evt.attendees) && evt.attendees.length) {
                var badge = document.createElement("div");
                badge.className = "attendee-badge";
                badge.setAttribute("role", "status");
                badge.textContent = t("calendar-attendees-label", "Guests: ") + evt.attendees.join(", ");
                popup.appendChild(badge);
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
