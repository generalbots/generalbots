
(function() {
    if (window.GBAppLifecycle) GBAppLifecycle.begin('calendar');
    'use strict';
    var CS = window.__calCS = {
        currentDate: new Date(), currentView: 'week', selectedDate: new Date(), events: [],
        miniCalDays: null, miniCalTitle: null, currentPeriod: null,
        dayView: null, weekView: null, monthView: null, eventModal: null, eventPopup: null
    };

    function bindEvents() {
        var extended = window.CalendarModule && window.CalendarModule.__bindEvents;
        if (typeof extended === "function") return extended();
    }

    function refreshElements() {
        CS.miniCalDays = document.getElementById('mini-cal-days');
        CS.miniCalTitle = document.getElementById('mini-cal-title');
        CS.currentPeriod = document.getElementById('current-period');
        CS.dayView = document.getElementById('day-view');
        CS.weekView = document.getElementById('week-view');
        CS.monthView = document.getElementById('month-view');
        CS.eventModal = document.getElementById('event-modal');
        CS.eventPopup = document.getElementById('event-popup');
    }

    function init() {
        refreshElements();

        if (!document.getElementById('calendar-app')) return;  

        generateTimeSlots();
        renderMiniCalendar();
        renderCurrentView();
        updateCurrentTimeIndicator();
        setInterval(updateCurrentTimeIndicator, 60000);
        bindEvents();
        loadEvents();
    }

    // #3156 — the hour gutter was hardcoded to English 12-hour labels, so a
    // 24-hour or non-English user read the wrong time. The label now comes
    // from the shared formatter (suite locale); the numeric fallback keeps a
    // readable gutter when Intl is unavailable.
    function hourLabel(hour) {
        if (typeof window.gbFormatTime === 'function') {
            const label = window.gbFormatTime(new Date(2020, 0, 1, hour), { hour: 'numeric' });
            if (label) return label;
        }
        return String(hour);
    }

    function generateTimeSlots() {
        const dayTimeSlots = document.getElementById('day-time-slots');
        const weekTimeSlots = document.getElementById('week-time-slots');

        let html = '';
        for (let i = 0; i < 24; i++) {
            html += `<div class="time-slot">${hourLabel(i)}</div>`;
        }

        if (dayTimeSlots) dayTimeSlots.innerHTML = html;
        if (weekTimeSlots) weekTimeSlots.innerHTML = html;

        const weekGrid = document.getElementById('week-grid');
        if (weekGrid) {
            let gridHtml = '';
            for (let d = 0; d < 7; d++) {
                gridHtml += '<div class="day-column">';
                for (let h = 0; h < 24; h++) {
                    gridHtml += '<div class="hour-row"></div>';
                }
                gridHtml += '</div>';
            }
            weekGrid.innerHTML = gridHtml;
        }
    }

    function renderMiniCalendar(monthDate) {
        if (!CS.miniCalDays || !CS.miniCalTitle) return;
        CS.miniDate = monthDate || CS.currentDate;
        const year = CS.miniDate.getFullYear();
        const month = CS.miniDate.getMonth();

        CS.miniCalTitle.textContent = gbFormatDate(new Date(year, month), {
            month: 'long',
            year: 'numeric'
        });

        const firstDay = new Date(year, month, 1);
        const lastDay = new Date(year, month + 1, 0);
        const startDay = (firstDay.getDay() - preferredWeekStart() + 7) % 7;
        const daysInMonth = lastDay.getDate();

        let html = '';
        const today = new Date();

        const weekLabels = CS.miniCalDays && CS.miniCalDays.parentNode
            ? CS.miniCalDays.parentNode.querySelectorAll('.mini-calendar-weekdays span')
            : [];
        weekLabels.forEach((label, i) => {
            const day = new Date(year, month, 1 - startDay + i);
            label.textContent = gbFormatDate(day, { weekday: 'short' });
        });

        const prevMonthLastDay = new Date(year, month, 0).getDate();
        for (let i = startDay - 1; i >= 0; i--) {
            html += `<button class="mini-day other-month" data-date="${year}-${month}-${prevMonthLastDay - i}">${prevMonthLastDay - i}</button>`;
        }

        for (let d = 1; d <= daysInMonth; d++) {
            const isToday = today.getDate() === d && today.getMonth() === month && today.getFullYear() === year;
            const isSelected = CS.selectedDate.getDate() === d && CS.selectedDate.getMonth() === month && CS.selectedDate.getFullYear() === year;
            const classes = ['mini-day'];
            if (isToday) classes.push('today');
            if (isSelected) classes.push('selected');
            html += `<button class="${classes.join(' ')}" data-date="${year}-${month + 1}-${d}">${d}</button>`;
        }

        const remainingDays = 42 - (startDay + daysInMonth);
        for (let i = 1; i <= remainingDays; i++) {
            html += `<button class="mini-day other-month" data-date="${year}-${month + 2}-${i}">${i}</button>`;
        }

        CS.miniCalDays.innerHTML = html;
    }

    function renderCurrentView() {
        switch (CS.currentView) {
            case 'day':
                renderDayView();
                break;
            case 'week':
                renderWeekView();
                break;
            case 'month':
                renderMonthView();
                break;
        }
        updatePeriodTitle();
    }

    function renderDayView() {
        refreshElements();
        if (!CS.dayView || !CS.weekView || !CS.monthView) return;

        CS.dayView.classList.remove('hidden');
        CS.weekView.classList.add('hidden');
        CS.monthView.classList.add('hidden');

        const dayName = document.getElementById('day-view-name');
        const dayNumber = document.getElementById('day-view-number');

        if (dayName) dayName.textContent = gbFormatDate(CS.selectedDate, { weekday: 'long' });
        if (dayNumber) {
            dayNumber.textContent = CS.selectedDate.getDate();
            const today = new Date();
            if (CS.selectedDate.toDateString() === today.toDateString()) {
                dayNumber.classList.add('today');
            } else {
                dayNumber.classList.remove('today');
            }
        }
    }

    function renderWeekView() {
        refreshElements();
        if (!CS.dayView || !CS.weekView || !CS.monthView) return;

        CS.dayView.classList.add('hidden');
        CS.weekView.classList.remove('hidden');
        CS.monthView.classList.add('hidden');

        const weekDaysHeader = document.getElementById('week-days-header');
        if (!weekDaysHeader) return;

        const weekStart = getWeekStart(CS.selectedDate);
        let html = '';
        const today = new Date();

        for (let i = 0; i < 7; i++) {
            const day = new Date(weekStart);
            day.setDate(weekStart.getDate() + i);
            const isToday = day.toDateString() === today.toDateString();

            html += `
                <div class="week-day-header">
                    <span class="day-name">${gbFormatDate(day, { weekday: 'short' })}</span>
                    <span class="day-number ${isToday ? 'today' : ''}">${day.getDate()}</span>
                </div>
            `;
        }

        weekDaysHeader.innerHTML = html;
    }

    function renderMonthView() {
        refreshElements();
        if (!CS.dayView || !CS.weekView || !CS.monthView) return;

        CS.dayView.classList.add('hidden');
        CS.weekView.classList.add('hidden');
        CS.monthView.classList.remove('hidden');

        const monthGrid = document.getElementById('month-grid');
        if (!monthGrid) return;

        const year = CS.currentDate.getFullYear();
        const month = CS.currentDate.getMonth();

        const firstDay = new Date(year, month, 1);
        const lastDay = new Date(year, month + 1, 0);
        const startDay = (firstDay.getDay() - preferredWeekStart() + 7) % 7;
        const daysInMonth = lastDay.getDate();

        // Keep the localized long weekday names for assistive technology.
        CS.monthView.querySelectorAll('.month-weekdays span').forEach((label, i) => {
            const day = new Date(year, month, 1 - startDay + i);
            label.dataset.shortDay = gbFormatDate(day, { weekday: 'short' });
            label.textContent = label.dataset.shortDay;
        });

        let html = '';
        const today = new Date();

        const prevMonthLastDay = new Date(year, month, 0).getDate();
        for (let i = startDay - 1; i >= 0; i--) {
            html += `
                <div class="month-day other-month">
                    <span class="month-day-number">${prevMonthLastDay - i}</span>
                    <div class="month-day-events"></div>
                </div>
            `;
        }

        for (let d = 1; d <= daysInMonth; d++) {
            const isToday = today.getDate() === d && today.getMonth() === month && today.getFullYear() === year;
            html += `
                <div class="month-day ${isToday ? 'today' : ''}" data-date="${year}-${month + 1}-${d}">
                    <span class="month-day-number">${d}</span>
                    <div class="month-day-events"></div>
                </div>
            `;
        }

        const totalCells = Math.ceil((startDay + daysInMonth) / 7) * 7;
        const remainingDays = totalCells - (startDay + daysInMonth);
        for (let i = 1; i <= remainingDays; i++) {
            html += `
                <div class="month-day other-month">
                    <span class="month-day-number">${i}</span>
                    <div class="month-day-events"></div>
                </div>
            `;
        }

        monthGrid.innerHTML = html;
    }

    function updatePeriodTitle() {
        if (!CS.currentPeriod) return;

        let title = '';
        switch (CS.currentView) {
            case 'day':
                title = gbFormatDate(CS.selectedDate, {
                    weekday: 'long',
                    month: 'long',
                    day: 'numeric',
                    year: 'numeric'
                });
                break;
            case 'week':
                const weekStart = getWeekStart(CS.selectedDate);
                const weekEnd = new Date(weekStart);
                weekEnd.setDate(weekStart.getDate() + 6);
                // #3156 — a hand-built "Dec 7 - 13, 2026" string cannot be
                // right in every locale; both ends are formatted by Intl.
                title = `${gbFormatDate(weekStart, { month: 'short', day: 'numeric' })} – ` +
                    gbFormatDate(weekEnd, { month: 'short', day: 'numeric', year: 'numeric' });
                break;
            case 'month':
                title = gbFormatDate(CS.currentDate, {
                    month: 'long',
                    year: 'numeric'
                });
                break;
        }
        CS.currentPeriod.textContent = title;
    }

    function preferredWeekStart() {
        return window.GBDateTime && typeof window.GBDateTime.weekStartDay === 'function'
            ? window.GBDateTime.weekStartDay()
            : 0;
    }

    function getWeekStart(date) {
        const d = new Date(date);
        const diff = (d.getDay() - preferredWeekStart() + 7) % 7;
        d.setDate(d.getDate() - diff);
        d.setHours(0, 0, 0, 0);
        return d;
    }

    function updateCurrentTimeIndicator() {
        const indicator = document.getElementById('current-time-indicator');
        if (!indicator) return;

        const now = new Date();
        const minutes = now.getHours() * 60 + now.getMinutes();
        const top = (minutes / 60) * 48;  

        indicator.style.top = `${top + 52}px`;  

        if (CS.currentView === 'month') {
            indicator.style.display = 'none';
        } else {
            indicator.style.display = 'block';
        }
    }

    function navigate(direction) {
        switch (CS.currentView) {
            case 'day':
                CS.selectedDate.setDate(CS.selectedDate.getDate() + direction);
                break;
            case 'week':
                CS.selectedDate.setDate(CS.selectedDate.getDate() + (direction * 7));
                break;
            case 'month': {
                // The shared navigation code below derives currentDate from
                // selectedDate. Clamp the 29th–31st to the target month.
                const next = new Date(CS.currentDate.getFullYear(), CS.currentDate.getMonth() + direction, 1);
                const last = new Date(next.getFullYear(), next.getMonth() + 1, 0).getDate();
                next.setDate(Math.min(CS.selectedDate.getDate(), last));
                CS.selectedDate = next;
                break;
            }
        }
        CS.currentDate = new Date(CS.selectedDate);
        renderMiniCalendar();
        renderCurrentView();
        loadEvents();
    }

    function authHeaders(extra) {
        var headers = Object.assign({}, extra || {});
        var security = window.GBSecurity;
        if (security && typeof security.buildAuthHeaders === "function") {
            return security.buildAuthHeaders(headers);
        }
        var shared = window.GBShared && window.GBShared.auth;
        return shared ? shared.headers(headers) : headers;
    }

    window.CalendarAuthHeaders = authHeaders;

    // Direct navigation has no i18n runtime; keep the same fallback contract as the modules.
    function t(key, fallback) { return typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback; }

    function eventStatus(status) {
        const grid = document.getElementById('calendar-grid');
        if (!grid) return;
        const previous = document.getElementById('calendar-events-status');
        if (previous) previous.remove();
        if (!status) return;
        const notice = document.createElement('div');
        notice.id = 'calendar-events-status';
        notice.setAttribute('role', 'status');
        notice.setAttribute('aria-live', 'polite');
        if (status === 401) {
            const link = document.createElement('a');
            link.href = (window.GB_LOGIN_URL || '/login') +
                '?redirect=' + encodeURIComponent(window.location.origin + '/calendar');
            link.textContent = t('auth-sign-in-to-account', 'Sign in to your General Bots account');
            notice.appendChild(link);
        } else {
            notice.textContent = t('calendar-unavailable', 'Calendar unavailable');
        }
        grid.before(notice);
    }

    let eventsRequest = 0;
    function loadEvents() {
        const request = ++eventsRequest;
        let start, end;
        if (CS.currentView === 'month') {
            const year = CS.currentDate.getFullYear();
            const month = CS.currentDate.getMonth();
            start = new Date(year, month - 1, 1).toISOString();
            end = new Date(year, month + 2, 0).toISOString();
        } else if (CS.currentView === 'week') {
            const weekStart = getWeekStart(CS.selectedDate);
            start = new Date(weekStart).toISOString();
            const weekEnd = new Date(weekStart);
            weekEnd.setDate(weekStart.getDate() + 7);
            end = weekEnd.toISOString();
        } else {  
            const dayStart = new Date(CS.selectedDate);
            dayStart.setHours(0,0,0,0);
            start = dayStart.toISOString();
            const dayEnd = new Date(CS.selectedDate);
            dayEnd.setHours(23,59,59,999);
            end = dayEnd.toISOString();
        }

        fetch(`/api/calendar/events?start=${encodeURIComponent(start)}&end=${encodeURIComponent(end)}`,
            { headers: authHeaders() })
            .then(r => {
                if (!r.ok) throw Object.assign(new Error('HTTP ' + r.status), { status: r.status });
                return r.json();
            })
            .then(data => {
                if (request !== eventsRequest) return;
                var valid = Array.isArray(data);
                eventStatus(valid ? null : 'error');
                CS.events = valid ? data : [];
                if (window.GBAppLifecycle && typeof window.GBAppLifecycle.setState === 'function' && valid !== !CS.eventsLoadError) {
                    CS.eventsLoadError = !valid;
                    window.GBAppLifecycle.setState(valid ? null : 'error');
                }
                drawEvents();
            })
            .catch(err => {
                if (request !== eventsRequest) return;
                CS.events = [];
                drawEvents();
                eventStatus(err.status || 'error');
            });
    }

    function drawEvents() {
        var extended = window.CalendarModule && window.CalendarModule.__drawEvents;
        if (typeof extended === "function") return extended();
    }

    window.CalendarModule = {
        init: init,
        navigate: navigate,
        renderCurrentView: renderCurrentView,
        renderMiniCalendar: renderMiniCalendar,
        loadEvents: loadEvents,
        drawEvents: drawEvents,
        bindEvents: bindEvents,
        getWeekStart: getWeekStart,
        refreshElements: refreshElements
    };
})();
