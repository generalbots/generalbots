"use strict";

// #3156 — the event form's calendar <select> used to offer hardcoded
// `personal/work/family`, which the server can never honour:
// `POST /api/calendar/events` deserialises `CalendarEventInput.calendar_id` as
// `Option<Uuid>` (`botcalendar/src/models.rs:111`) and resolves a missing value
// to the workspace default (`handlers/events.rs:88`, used by `create_event` at
// `handlers/events.rs:136`). The options are the workspace's real calendars
// from `GET /api/calendar/calendars`
// (`botcalendar/src/ui_list.rs:252` → `handlers/calendars.rs:50`).
(function () {
    function t(key, fallback) {
        if (typeof window.gbT === 'function') return window.gbT(key, fallback);
        return fallback;
    }

    function authHeaders(extra) {
        return window.CalendarAuthHeaders ? window.CalendarAuthHeaders(extra) : Object.assign({}, extra);
    }

    function loadCalendars() {
        return fetch('/api/calendar/calendars', { headers: authHeaders() })
            .then(function (r) {
                if (!r.ok) throw new Error('HTTP ' + r.status);
                return r.json();
            })
            .then(function (data) {
                var list = Array.isArray(data) ? data : (data && Array.isArray(data.calendars) ? data.calendars : []);
                return list.filter(function (cal) { return cal && cal.id; });
            })
            .catch(function (err) {
                console.warn('[calendar] calendar list unavailable', err);
                return [];
            });
    }

    function isPrimary(cal) {
        return cal && cal.is_primary === true;
    }

    function isColor(value) {
        return typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value);
    }

    var permissions = {};
    var calendarsById = {};

    function isReadOnly(cal) {
        return !!cal && (cal.read_only === true || String(cal.permission || '').toLowerCase() === 'read');
    }

    function permissionFor(id) {
        return permissions[String(id || '')] || 'owner';
    }

    function timezoneFor(id) {
        var cal = calendarsById[String(id || '')];
        return cal && cal.timezone ? String(cal.timezone) : '';
    }

    function calendar(id) {
        return calendarsById[String(id || '')] || null;
    }

    // Fills the form select from the API list. The already-selected value is
    // kept when it still exists (reopen/edit), otherwise the primary calendar
    // is selected; a workspace without calendars keeps a single empty option
    // meaning "server default", never a fake friendly value. The call is
    // repeated on every open so a calendar added from the sidebar is
    // immediately selectable.
    function populate(select, shouldApply) {
        if (!select) return Promise.resolve('');
        var chosen = select.value;
        return loadCalendars().then(function (list) {
            if (shouldApply && !shouldApply()) return select.value;
            select.textContent = '';
            if (!list.length) {
                var empty = document.createElement('option');
                empty.value = '';
                empty.textContent = t('calendar-default-calendar', 'Default Calendar');
                select.appendChild(empty);
                select.value = '';
                return '';
            }
            var primaryCal = list.filter(isPrimary)[0] || list[0];
            list.forEach(function (cal) {
                var option = document.createElement('option');
                option.value = cal.id;
                var name = cal.name || cal.id;
                var readOnly = isReadOnly(cal);
                calendarsById[String(cal.id)] = cal;
                permissions[String(cal.id)] = readOnly ? 'read' : String(cal.permission || 'owner');
                var suffix = readOnly ? ' (' + t('calendar-share-permission-read', 'Read-only') + ')' : '';
                if (isPrimary(cal)) {
                    option.textContent = name + suffix;
                } else {
                    // Secondary calendars keep their real name and colour.
                    option.textContent = '● ' + name + suffix;
                    if (isColor(cal.color)) option.style.color = cal.color;
                }
                option.setAttribute('data-permission', permissions[String(cal.id)]);
                if (readOnly) option.setAttribute('data-read-only', '1');
                select.appendChild(option);
                if (primaryCal && cal.id === primaryCal.id) {
                    option.selected = true;
                    // A form reset (after a save) returns to the primary
                    // calendar, not to whichever option happens to be first.
                    option.defaultSelected = true;
                }
            });
            var keep = chosen && list.some(function (cal) { return cal.id === chosen; });
            select.value = keep ? chosen : (primaryCal ? primaryCal.id : '');
            return select.value;
        });
    }

    window.CalendarSelect = {
        populate: populate,
        loadCalendars: loadCalendars,
        permissionFor: permissionFor,
        permissions: permissions,
        timezoneFor: timezoneFor,
        calendar: calendar
    };
})();
