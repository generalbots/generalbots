(function () {
    'use strict';
    var CS = window.__calCS;

    function events() {
        if (!CS) return [];
        if (!Array.isArray(CS.events)) CS.events = [];
        return CS.events;
    }

    function escapeHtml(str) {
        if (str === null || str === undefined) return '';
        return String(str)
            .replace(/&/g, '&amp;')
            .replace(/</g, '&lt;')
            .replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;')
            .replace(/'/g, '&#39;');
    }

    // #3156 — user-facing fallbacks come from the catalog, not from English
    // literals baked into the renderer.
    function t(key, fallback) {
        if (typeof window.gbT === 'function') return window.gbT(key, fallback);
        return fallback;
    }

    function getWeekStart(date) {
        var base = window.CalendarModule || {};
        if (base.getWeekStart) return base.getWeekStart(date);
        var d = new Date(date);
        var first = window.GBDateTime && typeof window.GBDateTime.weekStartDay === 'function'
            ? window.GBDateTime.weekStartDay()
            : 0;
        d.setDate(d.getDate() - ((d.getDay() - first + 7) % 7));
        d.setHours(0, 0, 0, 0);
        return d;
    }

    // All-day events store a civil day (UTC midnight of the selected date).
    // Converting that instant to local time would paint the event on the
    // previous day west of UTC; anchor it at local noon of the stored date.
    function eventStart(evt) {
        if (evt && evt.all_day) {
            var day = String(evt.start_time || '').slice(0, 10);
            var parts = day.split('-');
            if (parts.length === 3) {
                var local = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 12, 0, 0, 0);
                if (!isNaN(local.getTime())) return local;
            }
        }
        return new Date(evt.start_time);
    }

    function eventDuration(evt) {
        if (evt && evt.all_day) return 24 * 60;
        var start = eventStart(evt);
        var end = new Date(evt.end_time);
        return (end.getTime() - start.getTime()) / (1000 * 60);
    }

    function drawEventsMonth() {
        var cells = document.querySelectorAll('.month-day');
        cells.forEach(function (cell) {
            var dateStr = cell.dataset.date;
            if (!dateStr) return;
            var parts = dateStr.split('-');
            var cellYear = parseInt(parts[0], 10);
            var cellMonth = parseInt(parts[1], 10) - 1;
            var cellDay = parseInt(parts[2], 10);

            var dayEvents = events().filter(function (evt) {
                var d = eventStart(evt);
                return d.getFullYear() === cellYear && d.getMonth() === cellMonth && d.getDate() === cellDay;
            });

            var container = cell.querySelector('.month-day-events');
            if (container) {
                container.innerHTML = dayEvents.map(function (evt) {
                    var color = evt.color || 'var(--id-accent)';
                    return '<div class="event-chip" data-id="' + evt.id + '" data-event-id="' + evt.id + '" tabindex="0" role="button" aria-label="' + escapeHtml(evt.title) + '" style="background:' + color + '20; border-left:3px solid ' + color + '; color:' + color + '; font-size: var(--id-text-xs); padding:2px 4px; margin-top:2px; border-radius:3px; cursor:pointer;" onclick="event.stopPropagation(); window.CalendarModule.showEventPopup(event, \'' + evt.id + '\')">' + escapeHtml(evt.title) + '</div>';
                }).join('');
            }
        });
    }

    function drawEventsWeek() {
        var columns = document.querySelectorAll('#week-grid .day-column');
        columns.forEach(function (col) {
            col.querySelectorAll('.event-chip-week').forEach(function (chip) { chip.remove(); });
        });

        var weekStart = getWeekStart(CS.selectedDate);
        events().forEach(function (evt) {
            var start = eventStart(evt);
            var isAllDay = evt.all_day === true;
            var diffDays = Math.floor((start.getTime() - weekStart.getTime()) / (1000 * 60 * 60 * 24));
            if (diffDays >= 0 && diffDays < 7) {
                var col = columns[diffDays];
                if (col) {
                    var startMinutes = isAllDay ? 0 : start.getHours() * 60 + start.getMinutes();
                    var durationMinutes = eventDuration(evt);
                    var top = (startMinutes / 60) * 48;
                    var height = isAllDay ? 48 : (durationMinutes / 60) * 48;
                    var color = evt.color || 'var(--id-accent)';
                    var chip = document.createElement('div');
                    chip.className = 'event-chip-week';
                    chip.dataset.eventId = evt.id;
                    chip.tabIndex = 0;
                    chip.setAttribute('role', 'button');
                    chip.setAttribute('aria-label', evt.title + ', ' + start.toLocaleString());
                    chip.style.cssText = 'position:absolute; top:' + top + 'px; left:4px; right:4px; height:' + height + 'px; background:' + color + '20; border-left:3px solid ' + color + '; color:' + color + '; font-size: var(--id-text-xs); padding:4px; border-radius: var(--id-radius-sm); cursor:pointer; overflow:hidden; z-index:2;';
                    chip.innerHTML = '<b>' + escapeHtml(evt.title) + '</b>';
                    chip.onclick = function (e) { e.stopPropagation(); (window.CalendarModule && window.CalendarModule.showEventPopup ? window.CalendarModule.showEventPopup : showEventPopup)(e, evt.id); };
                    col.appendChild(chip);
                }
            }
        });
    }

    function drawEventsDay() {
        var container = document.getElementById('day-events');
        if (!container) return;
        container.innerHTML = '';

        var cellYear = CS.selectedDate.getFullYear();
        var cellMonth = CS.selectedDate.getMonth();
        var cellDay = CS.selectedDate.getDate();

        var dayEvents = events().filter(function (evt) {
            var d = eventStart(evt);
            return d.getFullYear() === cellYear && d.getMonth() === cellMonth && d.getDate() === cellDay;
        });

        dayEvents.forEach(function (evt) {
            var start = eventStart(evt);
            var isAllDay = evt.all_day === true;
            var startMinutes = isAllDay ? 0 : start.getHours() * 60 + start.getMinutes();
            var durationMinutes = eventDuration(evt);
            var top = (startMinutes / 60) * 48;
            var height = isAllDay ? 48 : (durationMinutes / 60) * 48;
            var color = evt.color || 'var(--id-accent)';
            var chip = document.createElement('div');
            chip.className = 'event-chip-day';
            chip.dataset.eventId = evt.id;
            chip.tabIndex = 0;
            chip.setAttribute('role', 'button');
            chip.setAttribute('aria-label', evt.title + ', ' + start.toLocaleString());
            chip.style.cssText = 'position:absolute; top:' + top + 'px; left:4px; right:4px; height:' + height + 'px; background:' + color + '20; border-left:3px solid ' + color + '; color:' + color + '; font-size: var(--id-text-xs); padding:6px; border-radius: var(--id-radius-sm); cursor:pointer; overflow:hidden; z-index:2;';
            chip.innerHTML = '<b>' + escapeHtml(evt.title) + '</b><br><span style="font-size: var(--id-text-xs);">' + escapeHtml(evt.location || '') + '</span>';
            chip.onclick = function (e) { e.stopPropagation(); (window.CalendarModule && window.CalendarModule.showEventPopup ? window.CalendarModule.showEventPopup : showEventPopup)(e, evt.id); };
            container.appendChild(chip);
        });
    }

    function drawEvents() {
        if (!CS) return;
        events();  
        if (CS.currentView === 'month') return drawEventsMonth();
        if (CS.currentView === 'week') return drawEventsWeek();
        return drawEventsDay();
    }

    function checkConflict(start, end) {
        var s = new Date(start).getTime();
        var e = new Date(end).getTime();
        return events().some(function (evt) {
            var evtS = eventStart(evt).getTime();
            var evtE = evtS + eventDuration(evt) * 60000;
            return (s < evtE && e > evtS);
        });
    }

    function showEventPopup(e, eventId) {
        var evt = events().find(function (x) { return x.id === eventId; });
        if (!evt) return;

        var popup = document.getElementById('event-popup');
        if (!popup) return;

        var titleEl = document.getElementById('popup-title');
        var timeEl = document.getElementById('popup-time');
        var locEl = document.getElementById('popup-location');
        var locRow = document.getElementById('popup-location-row');
        var descEl = document.getElementById('popup-description');
        var descRow = document.getElementById('popup-description-row');
        var calEl = document.getElementById('popup-calendar');
        var colorEl = document.getElementById('popup-color');

        if (titleEl) titleEl.textContent = evt.title || '';
        if (descEl) descEl.textContent = evt.description || t('calendar-no-description', 'No description');
        if (descRow) descRow.style.display = evt.description ? '' : 'none';
        if (locEl) locEl.textContent = evt.location || t('calendar-no-location', 'No location');
        if (locRow) locRow.style.display = evt.location ? '' : 'none';
        // The calendar name is resolved by the popup wrapper below — never
        // print the raw calendar UUID here.
        if (calEl) calEl.textContent = '';
        if (colorEl) colorEl.style.background = evt.color || 'var(--id-accent)';

        var start = new Date(evt.start_time);
        var end = new Date(evt.end_time);
        var fmtTime = function (d) {
            if (typeof window.gbFormatTime === 'function') return window.gbFormatTime(d);
            if (window.i18n && typeof window.i18n.formatDate === 'function') return window.i18n.formatDate(d, { hour: '2-digit', minute: '2-digit' });
            try {
                var locale = (window.i18n && typeof window.i18n.getLocale === 'function' && window.i18n.getLocale()) || undefined;
                return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }).format(d);
            } catch (_) { return ''; }
        };
        var fmtDate = function (d) {
            if (typeof window.gbFormatDate === 'function') return window.gbFormatDate(d);
            if (window.i18n && typeof window.i18n.formatDate === 'function') return window.i18n.formatDate(d);
            try {
                var locale = (window.i18n && typeof window.i18n.getLocale === 'function' && window.i18n.getLocale()) || undefined;
                return new Intl.DateTimeFormat(locale).format(d);
            } catch (_) { return ''; }
        };
        // #3156 — an all-day event has no wall-clock range; printing
        // "00:00 - 00:00" made it look like it shifted across timezones.
        if (timeEl) {
            if (evt.all_day) {
                // The stored date part is the civil day; a local conversion
                // of the UTC instant would render the previous day west of UTC.
                var civil = String(evt.start_time || "").slice(0, 10);
                timeEl.textContent = /^\d{4}-\d{2}-\d{2}$/.test(civil) ? fmtDate(civil) : fmtDate(start);
            } else {
                var zone = typeof window.GBDateTime !== "undefined" && window.GBDateTime.timeZoneName
                    ? window.GBDateTime.timeZoneName(start)
                    : "";
                timeEl.textContent = fmtDate(start) + ' ' + fmtTime(start) + ' - ' + fmtTime(end) +
                    (zone ? ' (' + zone + ')' : '');
            }
        }

        popup.style.left = (e.clientX + 10) + 'px';
        popup.style.top = (e.clientY + 10) + 'px';
        popup.style.position = 'fixed';
        popup.classList.remove('hidden');
    }

    var base = window.CalendarModule || {};
    window.CalendarModule = Object.assign({}, base, {
        __drawEvents: drawEvents,
        showEventPopup: showEventPopup,
        __checkConflict: checkConflict
    });
})();
