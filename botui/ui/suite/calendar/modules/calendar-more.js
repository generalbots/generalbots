(function () {
    'use strict';
    var CS = window.__calCS;
    function renderMiniCalendar(date) { return window.CalendarModule.renderMiniCalendar(date); }
    function renderCurrentView() { return window.CalendarModule.renderCurrentView(); }
    function loadEvents() { return window.CalendarModule.loadEvents(); }
    function navigate(direction) { return window.CalendarModule.navigate(direction); }
    var drawImpl = (window.CalendarModule && window.CalendarModule.__drawEvents) || function () {};
    // #3156 — every user-facing string goes through the catalog; the shell
    // falls back to the English text when a locale lacks the key.
    function t(key, fallback, params) {
        if (typeof window.gbT === 'function') return window.gbT(key, fallback, params || {});
        return fallback;
    }
    function checkConflict(start, end) {
        if (window.CalendarModule && window.CalendarModule.__checkConflict) {
            return window.CalendarModule.__checkConflict(start, end);
        }
        return false;
    }
    // #3156 — the calendar <select> is filled with the workspace's real
    // calendars by modules/03_calendar_select.js; see that file for the
    // handler contract (`CalendarEventInput.calendar_id: Option<Uuid>`).
    function populateCalendarSelect(select) {
        if (window.CalendarSelect && typeof window.CalendarSelect.populate === 'function') {
            return window.CalendarSelect.populate(select);
        }
        return Promise.resolve('');
    }
    function bindEvents() {
        document.querySelectorAll('.view-btn').forEach(function (btn) {
            btn.addEventListener('click', function () {
                document.querySelectorAll('.view-btn').forEach(function (b) { b.classList.remove('active'); });
                this.classList.add('active');
                CS.currentView = this.dataset.view;
                renderCurrentView();
                loadEvents();
            });
        });
        var todayBtn = document.getElementById('today-btn');
        if (todayBtn) {
            todayBtn.addEventListener('click', function () {
                CS.currentDate = new Date();
                CS.selectedDate = new Date();
                renderMiniCalendar();
                renderCurrentView();
                loadEvents();
            });
        }
        var prevPeriod = document.getElementById('prev-period');
        var nextPeriod = document.getElementById('next-period');
        var prevMonth = document.getElementById('prev-month');
        var nextMonth = document.getElementById('next-month');
        if (prevPeriod) prevPeriod.addEventListener('click', function () { navigate(-1); });
        if (nextPeriod) nextPeriod.addEventListener('click', function () { navigate(1); });
        function browseMonth(step) {
            var date = CS.miniDate || CS.currentDate;
            renderMiniCalendar(new Date(date.getFullYear(), date.getMonth() + step, 1));
        }
        if (prevMonth) prevMonth.addEventListener('click', function () { browseMonth(-1); });
        if (nextMonth) nextMonth.addEventListener('click', function () { browseMonth(1); });
        if (CS.miniCalDays) {
            CS.miniCalDays.addEventListener('click', function (e) {
                if (e.target.classList.contains('mini-day')) {
                    var dateParts = e.target.dataset.date.split('-');
                    CS.selectedDate = new Date(dateParts[0], dateParts[1] - 1, dateParts[2]);
                    CS.currentDate = new Date(CS.selectedDate);
                    renderMiniCalendar();
                    renderCurrentView();
                    loadEvents();
                }
            });
        }
        function openEventModal() {
            if (window.CalendarModule && window.CalendarModule.refreshElements) {
                window.CalendarModule.refreshElements();
            }
            var modal = document.getElementById('event-modal');
            CS.eventModal = modal;
            if (!modal) return;
            var staleFollowup = modal.querySelector('.gb-mail-followup-review');
            if (staleFollowup) staleFollowup.remove();
            var newForm = document.getElementById('event-form');
            if (newForm) {
                newForm.reset();
                newForm.removeAttribute('data-edit-event-id');
            }
            modal.classList.remove('hidden');
            // #3156 — a new event starts in the primary calendar; an
            // already-chosen value is only preserved while editing.
            var calendarSelect = modal.querySelector('select[name="calendar_id"]');
            if (calendarSelect) calendarSelect.value = '';
            populateCalendarSelect(calendarSelect);
            var first = modal.querySelector('input[name="title"]');
            if (first) first.focus();
        }
        var newEventBtn = document.getElementById('new-event-btn');
        if (newEventBtn) {
            newEventBtn.addEventListener('click', function (e) {
                e.preventDefault();
                openEventModal();
            });
        }
        if (!window.__calDelegatedEventsBound) {
            window.__calDelegatedEventsBound = true;
            document.addEventListener('click', function (e) {
                var newBtn = e.target && e.target.closest ? e.target.closest('#new-event-btn') : null;
                if (newBtn) {
                    e.preventDefault();
                    openEventModal();
                    return;
                }
                var dayBtn = e.target && e.target.closest ? e.target.closest('[data-view="day"]') : null;
                if (dayBtn) {
                    var dayView = document.getElementById('day-view');
                    if (dayView && (dayView.classList.contains('hidden') || window.getComputedStyle(dayView).display === 'none')) {
                        document.querySelectorAll('.view-btn').forEach(function (b) { b.classList.remove('active'); });
                        dayBtn.classList.add('active');
                        CS.currentView = 'day';
                        renderCurrentView();
                        loadEvents();
                    }
                }
            }, true);
        }
        document.querySelectorAll('.close-modal').forEach(function (btn) {
            btn.addEventListener('click', function (e) {
                var modal = e.target.closest('.modal') || document.getElementById('event-modal');
                if (modal) modal.classList.add('hidden');
            });
        });
        var eventModal = document.getElementById('event-modal');
        if (eventModal) {
            eventModal.addEventListener('click', function (e) {
                if (e.target === eventModal) eventModal.classList.add('hidden');
            });
        }
        var closePopup = document.querySelector('.close-popup');
        var eventPopup = document.getElementById('event-popup');
        if (closePopup && eventPopup) {
            closePopup.addEventListener('click', function () {
                eventPopup.classList.add('hidden');
            });
        }
        var toggleSidebarBtn = document.getElementById('toggle-cal-sidebar');
        var calendarSidebar = document.getElementById('calendar-sidebar');
        if (toggleSidebarBtn && calendarSidebar) {
            toggleSidebarBtn.addEventListener('click', function () {
                // #3752 — the sidebar header button closes the compact drawer
                // and collapses the desktop rail through one controller.
                if (window.CalendarSidebar && typeof window.CalendarSidebar.toggle === 'function') {
                    window.CalendarSidebar.toggle();
                    return;
                }
                calendarSidebar.classList.toggle('collapsed');
            });
        }
        var monthGrid = document.getElementById('month-grid');
        if (monthGrid) {
            monthGrid.addEventListener('click', function (e) {
                var monthDay = e.target.closest('.month-day');
                if (monthDay && !monthDay.classList.contains('other-month')) {
                    var dateParts = monthDay.dataset.date ? monthDay.dataset.date.split('-') : null;
                    if (dateParts) {
                        CS.selectedDate = new Date(dateParts[0], dateParts[1] - 1, dateParts[2]);
                        var modal = document.getElementById('event-modal');
                        if (modal) {
                            var dayForm = document.getElementById('event-form');
                            if (dayForm) {
                                dayForm.reset();
                                dayForm.removeAttribute('data-edit-event-id');
                            }
                            modal.classList.remove('hidden');
                            // #3156 — creating from a day cell starts in the
                            // primary calendar, like the New Event button.
                            var calendarSelect = modal.querySelector('select[name="calendar_id"]');
                            if (calendarSelect) calendarSelect.value = '';
                            populateCalendarSelect(calendarSelect);
                            var startInput = modal.querySelector('input[name="start"]');
                            var endInput = modal.querySelector('input[name="end"]');
                            if (startInput && endInput) {
                                var dateStr = window.GBDateTime && window.GBDateTime.dateOnly
                                    ? window.GBDateTime.dateOnly(CS.selectedDate)
                                    : (function () {
                                        var pad = function (n) { return String(n).padStart(2, '0'); };
                                        return CS.selectedDate.getFullYear() + '-' + pad(CS.selectedDate.getMonth() + 1) + '-' + pad(CS.selectedDate.getDate());
                                    })();
                                startInput.value = dateStr + 'T09:00';
                                endInput.value = dateStr + 'T10:00';
                            }
                            var first = modal.querySelector('input[name="title"]');
                            if (first) first.focus();
                        }
                    }
                }
            });
        }
        var eventForm = document.getElementById('event-form');
        // #3212 — a second bind (htmx re-injecting the fragment) posted the
        // same event twice and the calendar listed it twice.
        if (eventForm && !eventForm.dataset.gbSubmitBound) {
            eventForm.dataset.gbSubmitBound = "1";
            eventForm.addEventListener('submit', function (e) {
                e.preventDefault();
                var title = eventForm.querySelector('input[name="title"]').value.trim();
                var startVal = eventForm.querySelector('input[name="start"]').value;
                var endVal = eventForm.querySelector('input[name="end"]').value;
                var allDay = eventForm.querySelector('input[name="all_day"]').checked;
                var location = eventForm.querySelector('input[name="location"]').value;
                function formError(message) {
                    if (window.GBToasts && typeof window.GBToasts.show === 'function') {
                        window.GBToasts.show(t('nav-calendar', 'Calendar'), message, 'error');
                    } else {
                        var notice = eventForm.querySelector('[data-calendar-error]');
                        if (!notice) {
                            notice = document.createElement('p');
                            notice.setAttribute('data-calendar-error', '');
                            notice.setAttribute('role', 'status');
                            notice.setAttribute('aria-live', 'polite');
                            eventForm.appendChild(notice);
                        }
                        notice.textContent = message;
                    }
                }
                var previousError = eventForm.querySelector('[data-calendar-error]');
                if (previousError) previousError.remove();
                var problem = window.CalendarInvites && window.CalendarInvites.validateDraft
                    ? window.CalendarInvites.validateDraft(title, startVal, endVal, allDay)
                    : null;
                if (problem) {
                    formError(t(problem[0], problem[1]));
                    return;
                }
                var description = eventForm.querySelector('textarea[name="description"]').value;
                var attendeesField = eventForm.querySelector('input[name="attendees"]');
                var attendeesRaw = attendeesField ? attendeesField.value : '';
                var reminderField = eventForm.querySelector('select[name="reminder"]');
                var repeatField = eventForm.querySelector('select[name="repeat"]');
                var reminderValues = { '5m': 5, '15m': 15, '30m': 30, '1h': 60, '1d': 1440 };
                var repeatValues = {
                    daily: 'FREQ=DAILY', weekly: 'FREQ=WEEKLY', monthly: 'FREQ=MONTHLY',
                    yearly: 'FREQ=YEARLY'
                };
                var attendeeList = window.CalendarInvites
                    ? window.CalendarInvites.parseAttendees(attendeesRaw)
                    : [];
                var calendarSelect = eventForm.querySelector('select[name="calendar_id"]') ||
                    eventForm.querySelector('input[name="calendar_id"]');
                // #3156 — the field is a <select> of real calendar UUIDs; an
                // empty value means "workspace default" and travels as `null`
                // (`CalendarEventInput.calendar_id: Option<Uuid>`). A friendly
                // "personal/work/family" string is never sent.
                var calendarId = (calendarSelect && calendarSelect.value) || null;
                if (calendarId && window.CalendarPermissions &&
                    window.CalendarPermissions.isReadOnly(calendarId)) {
                    formError(window.CalendarPermissions.reason
                        ? window.CalendarPermissions.reason()
                        : t('calendar-read-only-reason', 'This calendar is shared read-only. You can view events but not change them.'));
                    return;
                }
                var timezone = window.CalendarRecurrence && typeof window.CalendarRecurrence.eventTimezone === "function"
                    ? window.CalendarRecurrence.eventTimezone(null, { calendarId: calendarId })
                    : (function () {
                        try { return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC"; }
                        catch (error) { return "UTC"; }
                    })();
                var allDayInstant = function (value) {
                    var day = String(value || "").slice(0, 10);
                    return /^\d{4}-\d{2}-\d{2}$/.test(day) ? day + "T00:00:00.000Z" : "";
                };
                var body = {
                    title: title,
                    start_time: allDay ? allDayInstant(startVal) : new Date(startVal).toISOString(),
                    end_time: allDay ? allDayInstant(endVal) : new Date(endVal).toISOString(),
                    all_day: allDay,
                    location: location,
                    description: description,
                    organizer: 'user',
                    // #3156 — the calendar the user picked, by its real UUID.
                    calendar_id: calendarId,
                    timezone: timezone,
                    attendees: attendeeList,
                    reminder_minutes: reminderField ? (reminderValues[reminderField.value] || null) : null,
                    recurrence: repeatField ? (repeatValues[repeatField.value] || null) : null
                };
                var conflictBody = {
                    calendar_id: calendarId,
                    start_time: body.start_time,
                    end_time: body.end_time
                };
                function calConfirm(message, onYes, onNo) {
                    if (window.GBModal && typeof window.GBModal.confirm === 'function') {
                        window.GBModal.confirm(message, t('action-confirm', 'Confirm'), onYes, onNo || function () {});
                    } else if (window.GBToasts && typeof window.GBToasts.show === 'function') {
                        window.GBToasts.show(
                            t('nav-calendar', 'Calendar'),
                            message + ' ' + t('calendar-dialog-unavailable', 'Action cancelled (dialog unavailable).'),
                            'warning'
                        );
                        if (typeof onNo === 'function') onNo();
                    } else {
                        console.warn('Confirm unavailable, cancelling:', message);
                        if (typeof onNo === 'function') onNo();
                    }
                }
                function sendEventSave() {
                    // #3463 — ask before invitations leave the server; the
                    // backend sends only when the answer is "always".
                    var post = function (choice) {
                        if (choice === 'cancel') return;
                        body.notify = choice === 'always' ? 'always' : 'never';
                        fetch('/api/calendar/events', {
                            method: 'POST',
                            headers: { 'Content-Type': 'application/json' },
                            body: JSON.stringify(body)
                        })
                            .then(function (r) {
                                if (!r.ok) {
                                    if (r.status === 403) {
                                        return r.json().catch(function () { return {}; }).then(function (data) {
                                            var message = data && data.code === "calendar_read_only"
                                                ? t("calendar-read-only-reason", "This calendar is shared read-only. You can view events but not change them.")
                                                : t("calendar-read-only-reason", "This calendar is shared read-only. You can view events but not change them.");
                                            throw new Error(message);
                                        });
                                    }
                                    return Promise.reject(new Error('save failed: ' + r.status));
                                }
                                return r.json();
                            })
                            .then(function (event) {
                                var modal = document.getElementById('event-modal');
                                if (modal) modal.classList.add('hidden');
                                eventForm.reset();
                                loadEvents();
                                if (event && event.delivery && window.GBToasts && window.GBToasts.show) {
                                    var sent = event.delivery.sent || 0;
                                    var failed = event.delivery.failed || 0;
                                    var title = window.gbT ? window.gbT('nav-calendar', 'Calendar') : 'Calendar';
                                    var message = window.gbT
                                        ? window.gbT('calendar-delivery-result', 'Sent {sent}, failed {failed}', { sent: sent, failed: failed })
                                        : 'Sent ' + sent + ', failed ' + failed;
                                    window.GBToasts.show(title, message, failed ? 'warning' : 'success');
                                }
                            })
                            .catch(function (err) {
                                console.error('Failed to save event:', err);
                                if (window.GBToasts && window.GBToasts.show) {
                                    window.GBToasts.show(
                                        window.gbT ? window.gbT('nav-calendar', 'Calendar') : 'Calendar',
                                        err && err.message ? err.message :
                                            (window.gbT ? window.gbT('calendar-save-failed', 'Failed to save event') : 'Failed to save event'),
                                        'error'
                                    );
                                }
                            });
                    };
                    if (!window.CalendarDirect || typeof window.CalendarDirect.confirmNotify !== 'function') {
                        post('never');
                        return;
                    }
                    window.CalendarDirect.confirmNotify('invitation', attendeeList.length).then(post);
                }
                function proceedAfterLocalCheck() {
                    fetch('/api/calendar/conflicts', {
                        method: 'POST',
                        headers: { 'Content-Type': 'application/json' },
                        body: JSON.stringify(conflictBody)
                    })
                        .then(window.CalendarConflicts.readResponse)
                        .then(function (conflictRes) {
                            if (conflictRes.has_conflicts) {
                                var names = conflictRes.conflicts.map(function (c) { return c.title; }).slice(0, 3).join(', ');
                                calConfirm(t('calendar-conflict-server-confirm', 'Conflicts with: {names}. Save anyway?', { names: names }), function () {
                                    sendEventSave();
                                });
                                return;
                            }
                            sendEventSave();
                        })
                        .catch(function (err) {
                            formError(window.CalendarConflicts.failureMessage(err));
                        });
                }
                var proceedWithReview = function () {
                    if (checkConflict(startVal, endVal)) {
                        calConfirm(t('calendar-conflict-local-confirm', 'This slot overlaps with an existing event. Book it anyway?'), function () {
                            proceedAfterLocalCheck();
                        });
                        return;
                    }
                    proceedAfterLocalCheck();
                };
                if (window.CalendarReview && typeof window.CalendarReview.request === 'function') {
                    window.CalendarReview.request({
                        action: 'create',
                        event: null,
                        before: null,
                        after: { start: body.start_time, end: body.end_time },
                        organizer: body.organizer || '',
                        attendees: attendeeList,
                        timezone: timezone,
                        calendarId: calendarId
                    }).then(function (confirmed) {
                        if (confirmed) proceedWithReview();
                    });
                    return;
                }
                proceedWithReview();
            });
        }
        function applyMailFollowupPayload(payload) {
            if (!payload || !payload.fromMail) return;
            var token = String(payload.actionId || payload.fromMail) + ":" + String(payload.title || "");
            if (window.__gbCalendarFollowupApplied === token) return;
            window.__gbCalendarFollowupApplied = token;
            window.setTimeout(function () {
                openEventModal();
                var form = document.getElementById('event-form');
                if (!form) return;
                var titleInput = form.querySelector('input[name="title"]');
                if (titleInput) {
                    titleInput.value = payload.title || t("mail-followup-from-email", "Follow-up from email");
                    titleInput.setAttribute("data-followup-editable-subject", "1");
                }
                var startInput = form.querySelector('input[name="start"]');
                var endInput = form.querySelector('input[name="end"]');
                var rawStart = String(payload.start || "").slice(0, 16);
                if (startInput && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(rawStart)) {
                    startInput.value = rawStart;
                    if (endInput && !isNaN(new Date(rawStart).getTime())) {
                        var endDate = new Date(rawStart);
                        endDate.setHours(endDate.getHours() + 1);
                        var pad = function (n) { return String(n).padStart(2, '0'); };
                        endInput.value = endDate.getFullYear() + '-' + pad(endDate.getMonth() + 1) +
                            '-' + pad(endDate.getDate()) + 'T' + pad(endDate.getHours()) + ':' +
                            pad(endDate.getMinutes());
                    }
                } else if (startInput && /^\d{4}-\d{2}-\d{2}$/.test(rawStart)) {
                    startInput.value = rawStart + 'T09:00';
                    if (endInput) endInput.value = rawStart + 'T10:00';
                }
                var participants = Array.isArray(payload.participants)
                    ? payload.participants.map(function (value) { return String(value || "").trim(); }).filter(Boolean)
                    : [];
                var attendeesField = form.querySelector('input[name="attendees"]');
                if (attendeesField && participants.length) {
                    attendeesField.value = participants.join(", ");
                }
                function renderParticipantPreview() {
                    var preview = form.querySelector(".mail-followup-participants-preview");
                    if (!preview) {
                        preview = document.createElement("div");
                        preview.className = "mail-followup-participants-preview";
                        preview.setAttribute("role", "status");
                        preview.setAttribute("aria-live", "polite");
                        var banner = form.querySelector(".gb-mail-followup-review");
                        if (banner && banner.parentNode) banner.parentNode.insertBefore(preview, banner.nextSibling);
                        else form.insertBefore(preview, form.firstChild);
                    }
                    var current = attendeesField && attendeesField.value
                        ? attendeesField.value.split(",").map(function (v) { return v.trim(); }).filter(Boolean)
                        : participants;
                    preview.textContent = current.length
                        ? t("mail-followup-participants", "Participants") + ": " + current.join(", ")
                        : t("mail-followup-participants-empty", "No participants selected.");
                }
                renderParticipantPreview();
                if (attendeesField && !attendeesField.dataset.followupPreviewBound) {
                    attendeesField.dataset.followupPreviewBound = "1";
                    attendeesField.addEventListener("input", renderParticipantPreview);
                }
                var calendarSelect = form.querySelector('select[name="calendar_id"]');
                var prefillCalendar = String(payload.calendarId || "").trim();
                if (calendarSelect && prefillCalendar) {
                    var applyCalendar = function () {
                        var hasOption = Array.prototype.some.call(calendarSelect.options || [], function (option) {
                            return option && String(option.value) === prefillCalendar;
                        });
                        if (hasOption) {
                            calendarSelect.value = prefillCalendar;
                            calendarSelect.setAttribute("data-followup-calendar-prefill", "1");
                        }
                    };
                    applyCalendar();
                    if (window.CalendarModule && window.CalendarModule.__populateCalendarSelect) {
                        Promise.resolve(window.CalendarModule.__populateCalendarSelect(calendarSelect)).then(applyCalendar);
                    }
                }
                var desc = form.querySelector('textarea[name="description"]');
                if (desc && window.GBMailFollowup && typeof window.GBMailFollowup.contextDescription === "function") {
                    desc.value = window.GBMailFollowup.contextDescription(payload);
                }
                if (window.GBMailFollowup && typeof window.GBMailFollowup.attachReview === "function") {
                    window.GBMailFollowup.attachReview(form, payload, "calendar");
                }
                // #3680 — opening the review never creates an event or sends
                // an invitation; only the explicit Save submit does.
                form.setAttribute("data-followup-review", "1");
            }, 120);
        }
        window.__gbCalendarApplyMailFollowup = applyMailFollowupPayload;
        if (window.GBMailFollowup && typeof window.GBMailFollowup.onReady === "function") {
            window.GBMailFollowup.onReady("calendar", applyMailFollowupPayload);
        }
        try {
            var __follow = new URLSearchParams(window.location.search);
            if (__follow.has("from_mail")) {
                applyMailFollowupPayload({
                    app: "calendar", action: "calendar", actionId: "",
                    fromMail: __follow.get("from_mail") || "",
                    title: __follow.get("title") || t("mail-followup-from-email", "Follow-up from email"),
                    start: __follow.get("start") || "", attachments: []
                });
            }
        } catch (_) {}
        document.addEventListener('keydown', function (e) {
            if (e.key === 'Escape') {
                var modal = document.getElementById('event-modal');
                var popup = document.getElementById('event-popup');
                if (modal) modal.classList.add('hidden');
                if (popup) popup.classList.add('hidden');
            }
            if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') return;
            switch (e.key) {
                case 't': document.getElementById('today-btn') && document.getElementById('today-btn').click(); break;
                case 'd': var db = document.querySelector('[data-view="day"]'); if (db) db.click(); break;
                case 'w': var wb = document.querySelector('[data-view="week"]'); if (wb) wb.click(); break;
                case 'm': var mb = document.querySelector('[data-view="month"]'); if (mb) mb.click(); break;
                case 'ArrowLeft': navigate(-1); break;
                case 'ArrowRight': navigate(1); break;
                case 'n': var nb = document.getElementById('new-event-btn'); if (nb) nb.click(); break;
            }
        });
    }
    var base = window.CalendarModule || {};
    window.CalendarModule = Object.assign({}, base, {
        __bindEvents: bindEvents,
        __drawEvents: drawImpl,
        // #3156 — the edit flow (05_popup_actions.js) and the offline
        // regression drive the calendar <select> through this entry point.
        __populateCalendarSelect: populateCalendarSelect
    });
    var bootInit = window.CalendarModule.init;
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function () { if (bootInit) bootInit(); });
    } else if (bootInit) {
        bootInit();
    }
})();
