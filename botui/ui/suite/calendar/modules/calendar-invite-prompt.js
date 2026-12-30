"use strict";

// #3463 — the two dialogs behind direct manipulation: the quick-create
// popover and the "notify guests?" confirmation. Split from calendar-direct.js
// so each file stays inside the suite's size limit.
(function () {
    var pendingResolve = null;
    var quickVersion = 0;
    var quickBusy = false;
    var selectedAvailability = null;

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

    function toLocal(date) {
        var pad = function (n) { return String(n).padStart(2, "0"); };
        return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
            "T" + pad(date.getHours()) + ":" + pad(date.getMinutes());
    }

    function quickStatus(message) {
        var status = document.getElementById("quick-create-status");
        if (status) status.textContent = message;
    }

    function setQuickBusy(form, value) {
        quickBusy = value;
        var button = form.querySelector('button[type="submit"]');
        if (button) button.disabled = value;
    }

    function openQuickCreate(day, startMinutes, endMinutes, availability) {
        var popover = document.getElementById("calendar-quick-create");
        var form = document.getElementById("quick-create-form");
        if (!popover || !form) return;
        var helpers = time();
        if (!availability && typeof helpers.withMinutes !== "function") return;
        var version = ++quickVersion;
        selectedAvailability = availability || null;
        form.reset();
        var start = availability ? availability.start : helpers.withMinutes(day, startMinutes);
        var end = availability ? availability.end : helpers.withMinutes(day, Math.max(startMinutes + 15, endMinutes));
        document.getElementById("quick-create-start").value = toLocal(start);
        document.getElementById("quick-create-end").value = toLocal(end);
        quickStatus("");
        popover.classList.remove("hidden");
        var title = document.getElementById("quick-create-title");
        if (title) title.focus();
        var calendarSelect = form.querySelector('select[name="calendar_id"]');
        var populate = calendarSelect && window.CalendarSelect && window.CalendarSelect.populate;
        setQuickBusy(form, Boolean(availability && populate));
        if (populate) {
            var current = function () { return version === quickVersion; };
            Promise.resolve(populate(calendarSelect, current)).catch(function () {
                if (current() && availability) {
                    quickStatus(t("calendar-free-slot-check-unavailable", "Could not verify availability. Save again to retry. Your draft is still here."));
                }
            }).finally(function () {
                if (current() && availability) setQuickBusy(form, false);
            });
        }
    }

    function closeQuickCreate() {
        quickVersion++;
        quickBusy = false;
        selectedAvailability = null;
        var popover = document.getElementById("calendar-quick-create");
        if (popover) popover.classList.add("hidden");
    }

    function draftDate(value, original) {
        if (original && toLocal(original) === value) return original;
        var parsed = new Date(value);
        return Number.isFinite(parsed.getTime()) && toLocal(parsed) === value ? parsed : null;
    }

    function draftValues(form) {
        var calendarSelect = form.querySelector('select[name="calendar_id"]');
        return {
            title: document.getElementById("quick-create-title").value.trim(),
            start: document.getElementById("quick-create-start").value,
            end: document.getElementById("quick-create-end").value,
            calendar: (calendarSelect && calendarSelect.value) || null
        };
    }

    async function saveQuickCreate(event) {
        event.preventDefault();
        var form = document.getElementById("quick-create-form");
        if (!form || quickBusy) return;
        var values = draftValues(form);
        if (!values.title) {
            quickStatus(t("calendar-title-required", "Add a title"));
            return;
        }
        var availability = selectedAvailability;
        var start = draftDate(values.start, availability && availability.start);
        var end = draftDate(values.end, availability && availability.end);
        if (!start || !end || end <= start) {
            quickStatus(t("calendar-time-range-invalid", "The end must be after the start"));
            return;
        }
        if (values.calendar && window.CalendarPermissions &&
            window.CalendarPermissions.isReadOnly(values.calendar)) {
            quickStatus(window.CalendarPermissions.reason
                ? window.CalendarPermissions.reason()
                : t("calendar-read-only-reason", "This calendar is shared read-only. You can view events but not change them."));
            return;
        }

        var timezone = window.CalendarRecurrence && typeof window.CalendarRecurrence.eventTimezone === "function"
            ? window.CalendarRecurrence.eventTimezone(null, { calendarId: values.calendar })
            : (function () {
                try { return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC"; }
                catch (error) { return "UTC"; }
            })();
        var version = quickVersion;
        var body = {
            title: values.title,
            start_time: start.toISOString(),
            end_time: end.toISOString(),
            all_day: false,
            attendees: [],
            organizer: "user",
            calendar_id: values.calendar,
            timezone: timezone,
            // A quick create has no guests, so nothing may be e-mailed.
            notify: "never"
        };
        if (availability && availability.roomId) body.resource_id = availability.roomId;
        if (availability && availability.roomName) body.location = availability.roomName;
        var proceedQuickCreate = async function () {
        var checking = !!availability;
        setQuickBusy(form, true);
        try {
            if (availability) {
                quickStatus(t("calendar-free-slot-checking", "Checking availability…"));
                var free = await window.CalendarFreeSlots.checkDraft(
                    body.start_time, body.end_time, availability.calendarIds, body.calendar_id
                );
                if (version !== quickVersion) return;
                if (JSON.stringify(values) !== JSON.stringify(draftValues(form))) {
                    quickStatus(t("calendar-free-slot-draft-changed", "Your draft changed during the check. Save again to check the new details."));
                    return;
                }
                if (!free) {
                    quickStatus(t("calendar-free-slot-no-longer-free", "This time is no longer free. Change the time and save again. Your draft is still here."));
                    return;
                }
                checking = false;
            }
            quickStatus(t("calendar-saving", "Saving…"));
            var response = await fetch("/api/calendar/events", {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(body)
            });
            if (!response.ok) {
                if (response.status === 409) {
                    quickStatus(t("calendar-free-slot-no-longer-free", "This time is no longer free. Change the time and save again. Your draft is still here."));
                    return;
                }
                if (response.status === 403) {
                    quickStatus(t("calendar-read-only-reason", "This calendar is shared read-only. You can view events but not change them."));
                    return;
                }
                throw new Error("HTTP " + response.status);
            }
            var saved = await response.json();
            if (version === quickVersion) {
                closeQuickCreate();
                if (window.CalendarDirect && window.CalendarDirect.announce) {
                    window.CalendarDirect.announce(t("calendar-created-announce", "{title} created", { title: saved.title || values.title }));
                }
            }
            window.CalendarModule.loadEvents();
        } catch (error) {
            if (version !== quickVersion) return;
            quickStatus(checking
                ? t("calendar-free-slot-check-unavailable", "Could not verify availability. Save again to retry. Your draft is still here.")
                : t("calendar-save-failed", "Failed to save event") + " (" + error.message + ")");
        } finally {
            if (version === quickVersion) setQuickBusy(form, false);
        }
        };
        if (window.CalendarReview && typeof window.CalendarReview.request === "function") {
            window.CalendarReview.request({
                action: "create",
                event: null,
                before: null,
                after: { start: body.start_time, end: body.end_time },
                organizer: body.organizer || "",
                attendees: [],
                timezone: body.timezone,
                calendarId: values.calendar
            }).then(function (confirmed) {
                if (confirmed) proceedQuickCreate();
            });
            return;
        }
        proceedQuickCreate();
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
