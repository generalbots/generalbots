"use strict";

// #3463 — the two dialogs behind direct manipulation: the quick-create
// popover and the "notify guests?" confirmation. Split from calendar-direct.js
// so each file stays inside the suite's size limit.
(function () {
    var pendingResolve = null;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function esc(value) {
        var div = document.createElement("div");
        div.textContent = value == null ? "" : String(value);
        return div.innerHTML;
    }

    function toast(message, actionLabel, action) {
        var container = document.getElementById("calendar-toast");
        if (!container) return;
        container.innerHTML = '<span>' + esc(message) + '</span>';
        if (actionLabel && action) {
            var button = document.createElement("button");
            button.type = "button";
            button.className = "btn-sm";
            button.textContent = actionLabel;
            button.addEventListener("click", function () {
                container.classList.add("hidden");
                action();
            });
            container.appendChild(button);
        }
        container.classList.remove("hidden");
        window.clearTimeout(toast._timer);
        toast._timer = window.setTimeout(function () { container.classList.add("hidden"); }, 8000);
    }

    function time() {
        return window.CalendarTime || {};
    }

    // ---- invite confirmation ---------------------------------------------

    function askNotify(kind, guests) {
        // No guests means there is nothing to send and nothing to ask.
        if (!guests || guests <= 0) return Promise.resolve("never");
        var remembered = null;
        try { remembered = window.localStorage.getItem("calendar:notify-preference"); } catch (e) { remembered = null; }
        if (remembered === "always" || remembered === "never") return Promise.resolve(remembered);

        var modal = document.getElementById("calendar-notify-modal");
        var message = document.getElementById("calendar-notify-message");
        if (!modal || !message) return Promise.resolve("never");
        var key = kind === "invitation" ? "calendar-notify-invite"
            : kind === "cancellation" ? "calendar-notify-cancel" : "calendar-notify-update";
        var fallback = kind === "invitation" ? "Send invitations to {count} guests?"
            : kind === "cancellation" ? "Send cancellation to {count} guests?"
            : "Send update to {count} guests?";
        message.textContent = t(key, fallback, { count: guests });
        modal.classList.remove("hidden");

        return new Promise(function (resolve) {
            pendingResolve = resolve;
        });
    }

    function settleNotify(choice) {
        var modal = document.getElementById("calendar-notify-modal");
        if (modal) modal.classList.add("hidden");
        var remember = document.getElementById("calendar-notify-remember");
        if (choice !== "cancel" && remember && remember.checked) {
            try { window.localStorage.setItem("calendar:notify-preference", choice); } catch (e) { /* storage disabled */ }
        }
        var resolve = pendingResolve;
        pendingResolve = null;
        if (resolve) resolve(choice);
    }

    function bindNotifyModal() {
        var modal = document.getElementById("calendar-notify-modal");
        if (!modal || modal.dataset.bound) return;
        modal.dataset.bound = "1";
        modal.addEventListener("click", function (event) {
            var choice = event.target && event.target.closest ? event.target.closest("[data-notify-choice]") : null;
            if (choice) settleNotify(choice.getAttribute("data-notify-choice"));
            else if (event.target === modal) settleNotify("cancel");
        });
        document.addEventListener("keydown", function (event) {
            if (event.key === "Escape" && pendingResolve) settleNotify("cancel");
        });
    }

    // ---- quick create -----------------------------------------------------

    function openQuickCreate(day, startMinutes, endMinutes) {
        var popover = document.getElementById("calendar-quick-create");
        var form = document.getElementById("quick-create-form");
        if (!popover || !form) return;
        form.reset();
        var helpers = time();
        if (typeof helpers.withMinutes !== "function") return;
        var start = helpers.withMinutes(day, startMinutes);
        var end = helpers.withMinutes(day, Math.max(startMinutes + 15, endMinutes));
        var toLocal = function (date) {
            var pad = function (n) { return String(n).padStart(2, "0"); };
            return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
                "T" + pad(date.getHours()) + ":" + pad(date.getMinutes());
        };
        document.getElementById("quick-create-start").value = toLocal(start);
        document.getElementById("quick-create-end").value = toLocal(end);
        popover.classList.remove("hidden");
        var title = document.getElementById("quick-create-title");
        if (title) title.focus();
        var calendarSelect = form.querySelector('select[name="calendar_id"]');
        if (calendarSelect && window.CalendarSelect) window.CalendarSelect.populate(calendarSelect);
    }

    function closeQuickCreate() {
        var popover = document.getElementById("calendar-quick-create");
        if (popover) popover.classList.add("hidden");
    }

    function saveQuickCreate(event) {
        event.preventDefault();
        var form = document.getElementById("quick-create-form");
        if (!form) return;
        var titleField = document.getElementById("quick-create-title");
        var title = (titleField ? titleField.value : "").trim();
        var status = document.getElementById("quick-create-status");
        if (!title) {
            if (status) status.textContent = t("calendar-title-required", "Add a title");
            return;
        }
        var start = document.getElementById("quick-create-start").value;
        var end = document.getElementById("quick-create-end").value;
        if (!start || !end || new Date(end) <= new Date(start)) {
            if (status) status.textContent = t("calendar-time-range-invalid", "The end must be after the start");
            return;
        }
        var calendarSelect = form.querySelector('select[name="calendar_id"]');
        var body = {
            title: title,
            start_time: new Date(start).toISOString(),
            end_time: new Date(end).toISOString(),
            all_day: false,
            attendees: [],
            organizer: "user",
            calendar_id: (calendarSelect && calendarSelect.value) || null,
            // A quick create has no guests, so nothing may be e-mailed.
            notify: "never"
        };
        if (status) status.textContent = t("calendar-saving", "Saving…");
        fetch("/api/calendar/events", {
            method: "POST",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body)
        }).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        }).then(function (saved) {
            closeQuickCreate();
            if (window.CalendarDirect && window.CalendarDirect.announce) {
                window.CalendarDirect.announce(t("calendar-created-announce", "{title} created", { title: saved.title || title }));
            }
            window.CalendarModule.loadEvents();
        }).catch(function (error) {
            if (status) status.textContent = t("calendar-save-failed", "Failed to save event") + " (" + error.message + ")";
        });
    }

    function install() {
        bindNotifyModal();
        var quickForm = document.getElementById("quick-create-form");
        if (quickForm) quickForm.addEventListener("submit", saveQuickCreate);
        var quickCancel = document.getElementById("quick-create-cancel");
        if (quickCancel) quickCancel.addEventListener("click", closeQuickCreate);
        document.addEventListener("keydown", function (event) {
            if (event.key === "Escape") closeQuickCreate();
        }, true);
    }

    window.CalendarPrompt = {
        askNotify: askNotify,
        toast: toast,
        settleNotify: settleNotify,
        openQuickCreate: openQuickCreate,
        closeQuickCreate: closeQuickCreate
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", install);
    } else {
        install();
    }
})();
