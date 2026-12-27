"use strict";

// #3156 — the "Add calendar" button targets #calendar-modal-content, which the
// shell never creates. Fetch the fragment and host it in a real modal; the
// injected plain form posts JSON to /api/calendar/calendars instead of the
// form-encoded hx-post htmx would not process after innerHTML.
(function () {
    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        if (typeof window._t === "function") {
            var value = window._t(key, fallback);
            if (value && value !== key) return value;
        }
        return fallback;
    }

    function authHeaders() {
        var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
        return token ? { Authorization: "Bearer " + token } : {};
    }

    function jsonHeaders() {
        return Object.assign({ "Content-Type": "application/json" }, authHeaders());
    }

    function reload() {
        if (window.CalendarModule && typeof window.CalendarModule.loadEvents === "function") {
            window.CalendarModule.loadEvents();
        }
    }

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

    window.CalendarCreateForm = { show: showCalendarForm, refresh: refreshCalendars };
})();
