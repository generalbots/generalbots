(function () {
    "use strict";

    // #3219 — `app://calendar?event_id=<id>` (and a gb://event/<id> link)
    // opens the event popup, loading the event when it is outside the range
    // the calendar grid already fetched.
    var tries = 0;

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function deepLinkId() {
        var params = window.__gbAppParams__ || {};
        if (params.event_id) return String(params.event_id);
        try {
            return new URLSearchParams(window.location.search).get("event_id") || "";
        } catch (_) {
            return "";
        }
    }

    function fail() {
        if (window.GBToasts && window.GBToasts.show) {
            window.GBToasts.show(
                t("nav-calendar", "Calendar"),
                t("links-open-failed", "Could not open that link."),
                "warning"
            );
        }
    }

    function inGrid(id) {
        var events = (window.__calCS && Array.isArray(window.__calCS.events)) ? window.__calCS.events : [];
        return events.filter(function (evt) { return String(evt.id) === String(id); })[0] || null;
    }

    function show(id) {
        var found = inGrid(id);
        if (found) {
            var module = window.CalendarModule;
            if (module && typeof module.showEventPopup === "function") {
                module.showEventPopup(
                    { clientX: Math.round(window.innerWidth / 2), clientY: 120 },
                    id
                );
                document.dispatchEvent(new CustomEvent("calendar:event-opened", {
                    detail: { id: id }
                }));
            }
            return;
        }
        fetch("/api/calendar/events/" + encodeURIComponent(id), { headers: authHeaders() })
            .then(function (response) { return response.ok ? response.json() : null; })
            .then(function (event) {
                if (!event || !event.id) {
                    fail();
                    return;
                }
                if (window.__calCS && Array.isArray(window.__calCS.events)) {
                    window.__calCS.events.push(event);
                }
                show(id);
            })
            .catch(fail);
    }

    function authHeaders() {
        try {
            var token = window.localStorage ? localStorage.getItem("gb-access-token") : "";
            return token ? { Authorization: "Bearer " + token } : {};
        } catch (_) {
            return {};
        }
    }

    function openEvent(id) {
        if (!id) return;
        var found = inGrid(id);
        if (found) {
            show(id);
            return;
        }
        if (tries++ < 20) {
            window.setTimeout(function () { openEvent(id); }, 300);
            return;
        }
        tries = 0;
        show(id);
    }

    function boot() {
        var id = deepLinkId();
        if (id) openEvent(id);
    }

    document.addEventListener("gb:deep-link", function (event) {
        var params = event && event.detail ? event.detail.params : null;
        if (params && params.event_id) openEvent(String(params.event_id));
    });

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
