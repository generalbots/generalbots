"use strict";
/*
 * Calendar tab rendering and the local create-event form.
 *
 * Creating an event posts to `/api/o365/calendar` and stores it in the
 * workspace branch; it never touches Microsoft Graph, so it works in
 * offline/sample workspaces without an OAuth client.
 */
(function (global) {
    function net() {
        return global.O365Net || null;
    }

    function t(key, fallback, params) {
        if (net()) return net().t(key, fallback, params);
        if (typeof global.gbT === "function") return global.gbT(key, fallback, params || {});
        return fallback == null ? key : String(fallback);
    }

    function esc(value) {
        if (net()) return net().escapeHtml(value);
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function feedback(message, kind) {
        var inline = document.getElementById("o365-feedback");
        if (inline) {
            inline.textContent = String(message == null ? "" : message);
            inline.className = "o365-feedback" + (kind === "error" || kind === "danger"
                ? " is-error" : (kind === "success" ? " is-success" : ""));
        }
        if (global.GBAppKit && typeof global.GBAppKit.showFeedback === "function") {
            global.GBAppKit.showFeedback("o365", message, kind);
        }
    }

    function formatWhen(value) {
        if (!value) return t("o365-never", "Never");
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        if (typeof global.gbFormatDateTime === "function") {
            try { return global.gbFormatDateTime(date); } catch (_) { /* fall through */ }
        }
        try { return date.toLocaleString(); } catch (_) { return String(value); }
    }

    function statusLabel(status) {
        var key = "o365-event-status-" + String(status || "").toLowerCase();
        return t(key, status || "");
    }

    function attendeesText(event) {
        var list = Array.isArray(event && event.attendees) ? event.attendees : [];
        if (!list.length) return t("o365-none", "—");
        return t("o365-attendees-count", "{ $count } attendees", { count: list.length });
    }

    function render(state) {
        var grid = document.getElementById("calendar-grid");
        if (!grid) return;
        var icon = global.GBIcons ? global.GBIcons.html("calendar", 34) : "";
        var failure = state && state.errors ? state.errors.calendar : null;
        if (failure) {
            var label = failure.status === 403
                ? t("o365-status-denied", "Permission denied")
                : (failure.status === 401
                    ? t("o365-error-auth", "Your session has expired. Sign in again.")
                    : t("o365-status-error", "Could not load"));
            grid.innerHTML = '<div class="o365-empty">'
                + '<div class="o365-empty-icon" aria-hidden="true">' + icon + '</div>'
                + '<h3>' + esc(label) + '</h3>'
                + '<p>' + esc(t("o365-error-desc", "The request failed. Check the connection and try again.")) + '</p>'
                + '<button type="button" class="o365-btn" data-o365-refresh="calendar">'
                + esc(t("o365-retry", "Try again")) + '</button>'
                + '</div>';
            return;
        }
        var events = state && Array.isArray(state.calendarEvents) ? state.calendarEvents : [];
        if (!events.length) {
            grid.innerHTML = '<div class="o365-empty">'
                + '<div class="o365-empty-icon" aria-hidden="true">' + icon + '</div>'
                + '<h3>' + esc(t("o365-empty-calendar-title", "No Upcoming Events")) + '</h3>'
                + '<p>' + esc(t("o365-empty-calendar-desc", "No meetings scheduled")) + '</p>'
                + '<button type="button" class="o365-btn" data-o365-action="seed-fixtures">'
                + esc(t("o365-load-sample-data", "Load sample data")) + '</button>'
                + '</div>';
            return;
        }
        grid.innerHTML = events.map(function (event) {
            var icon = global.GBIcons ? global.GBIcons.html("calendar", 18) : "";
            return '<div class="o365-card">'
                + '<div class="o365-card-header"><span class="o365-card-icon" aria-hidden="true">' + icon
                + '</span><span class="o365-card-title">' + esc(event.subject || "") + '</span>'
                + '<span class="o365-badge">' + esc(statusLabel(event.status)) + '</span></div>'
                + '<div class="o365-card-body">'
                + '<div class="o365-card-row"><span class="label">' + esc(t("o365-col-start", "Start")) + '</span><span>'
                + esc(formatWhen(event.start)) + '</span></div>'
                + '<div class="o365-card-row"><span class="label">' + esc(t("o365-col-end", "End")) + '</span><span>'
                + esc(formatWhen(event.end)) + '</span></div>'
                + '<div class="o365-card-row"><span class="label">' + esc(t("o365-col-location", "Location")) + '</span><span>'
                + esc(event.location || t("o365-location-online", "Online")) + '</span></div>'
                + '<div class="o365-card-row"><span class="label">' + esc(t("o365-col-attendees", "Attendees")) + '</span><span>'
                + esc(attendeesText(event)) + '</span></div>'
                + '</div></div>';
        }).join("");
    }

    function setStatus(message, isError) {
        var status = document.getElementById("calendar-form-status");
        if (!status) return;
        status.textContent = message || "";
        status.className = "o365-form-status" + (isError ? " is-error" : "");
    }

    function localInputValue(date) {
        function pad(value) { return String(value).padStart(2, "0"); }
        return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate())
            + "T" + pad(date.getHours()) + ":" + pad(date.getMinutes());
    }

    function openForm() {
        var form = document.getElementById("calendar-create-form");
        if (!form) return;
        var start = document.getElementById("calendar-event-start");
        var end = document.getElementById("calendar-event-end");
        if (start && !start.value) {
            var base = new Date();
            base.setMinutes(0, 0, 0);
            base.setHours(base.getHours() + 1);
            var finish = new Date(base.getTime() + 60 * 60 * 1000);
            start.value = localInputValue(base);
            if (end && !end.value) end.value = localInputValue(finish);
        }
        form.hidden = false;
        var openBtn = document.querySelector('[data-o365-action="open-event-form"]');
        if (openBtn) openBtn.setAttribute("aria-expanded", "true");
        setStatus("", false);
        var subject = document.getElementById("calendar-event-subject");
        if (subject && typeof subject.focus === "function") subject.focus();
    }

    function closeForm() {
        var form = document.getElementById("calendar-create-form");
        if (form) form.hidden = true;
        var openBtn = document.querySelector('[data-o365-action="open-event-form"]');
        if (openBtn) openBtn.setAttribute("aria-expanded", "false");
        setStatus("", false);
    }

    function resetForm() {
        var form = document.getElementById("calendar-create-form");
        if (form && typeof form.reset === "function") form.reset();
        closeForm();
    }

    function refresh() {
        if (global._o365 && typeof global._o365.refreshCalendar === "function") {
            global._o365.refreshCalendar();
        } else {
            var event = null;
            try { event = new CustomEvent("o365:calendar-changed"); } catch (_) { event = null; }
            if (event) global.dispatchEvent(event);
        }
    }

    function errorMessage(result) {
        if (result && result.status === 401) return t("o365-error-auth", "Your session has expired. Sign in again.");
        if (result && result.status === 403) return t("o365-error-denied", "You do not have permission to do that.");
        if (result && result.status === 400) {
            return result.message || t("o365-error-validation", "Check the event details and try again.");
        }
        return t("o365-event-create-failed", "Could not create the event.");
    }

    function submitForm(event) {
        if (event && typeof event.preventDefault === "function") event.preventDefault();
        var subjectEl = document.getElementById("calendar-event-subject");
        var startEl = document.getElementById("calendar-event-start");
        var endEl = document.getElementById("calendar-event-end");
        var locationEl = document.getElementById("calendar-event-location");
        var attendeesEl = document.getElementById("calendar-event-attendees");
        var subject = subjectEl ? String(subjectEl.value || "").trim() : "";
        var startValue = startEl ? String(startEl.value || "") : "";
        var endValue = endEl ? String(endEl.value || "") : "";
        if (!subject) {
            setStatus(t("o365-form-subject-required", "Enter an event subject."), true);
            if (subjectEl && typeof subjectEl.focus === "function") subjectEl.focus();
            return;
        }
        var start = new Date(startValue);
        var end = new Date(endValue);
        if (!startValue || !endValue || isNaN(start.getTime()) || isNaN(end.getTime())) {
            setStatus(t("o365-form-times-required", "Choose a start and end time."), true);
            return;
        }
        if (end.getTime() <= start.getTime()) {
            setStatus(t("o365-form-time-invalid", "End time must be after start time."), true);
            if (endEl && typeof endEl.focus === "function") endEl.focus();
            return;
        }
        var attendees = attendeesEl ? String(attendeesEl.value || "")
            .split(",").map(function (item) { return item.trim(); })
            .filter(function (item) { return item.length > 0; }) : [];
        var payload = {
            subject: subject,
            start: start.toISOString(),
            end: end.toISOString(),
            location: locationEl ? String(locationEl.value || "").trim() : "",
            attendees: attendees,
            status: "confirmed"
        };
        setStatus(t("o365-event-saving", "Saving…"), false);
        var sender = net() ? net().request : null;
        if (!sender) {
            setStatus(t("o365-event-create-failed", "Could not create the event."), true);
            return;
        }
        setSubmitting(true);
        sender("/api/o365/calendar", {
            method: "POST",
            body: JSON.stringify(payload)
        }).then(function (result) {
            setSubmitting(false);
            if (result.ok) {
                feedback(t("o365-event-created", "Event created."), "success");
                resetForm();
                refresh();
                return;
            }
            setStatus(errorMessage(result), true);
            feedback(errorMessage(result), "error");
        });
    }

    function setSubmitting(busy) {
        var form = document.getElementById("calendar-create-form");
        if (!form || typeof form.querySelectorAll !== "function") return;
        form.querySelectorAll("button[type=submit]").forEach(function (button) {
            button.disabled = !!busy;
        });
    }

    document.addEventListener("submit", function (event) {
        var target = event && event.target;
        if (target && target.id === "calendar-create-form") submitForm(event);
    });

    global.O365Calendar = {
        render: render,
        openForm: openForm,
        closeForm: closeForm,
        submitForm: submitForm
    };
})(window);
