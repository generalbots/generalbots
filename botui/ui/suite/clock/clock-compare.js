/* #3532 — a shared instant across pinned zones, explicit day boundaries and a
 * reviewed calendar draft. Selecting Stopwatch never moves the comparison. */
(function (window) {
    'use strict';
    var state = { instant: new Date(), zones: [], manual: [], timer: null };
    var box = document.getElementById('gb-clock-root');
    if (!box) return;

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function el(id) { return document.getElementById(id); }

    function localZone() {
        try { return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'; }
        catch (error) { return 'UTC'; }
    }

    function offsetMinutes(zone, at) {
        if (window.GBClockApp && typeof window.GBClockApp.zoneOffsetMinutes === 'function') {
            return window.GBClockApp.zoneOffsetMinutes(zone, at);
        }
        return null;
    }

    function offsetLabel(minutes) {
        if (minutes == null) return '';
        var abs = Math.abs(minutes);
        return 'GMT' + (minutes < 0 ? '-' : '+') + Math.floor(abs / 60) +
            (abs % 60 ? ':' + String(abs % 60).padStart(2, '0') : '');
    }

    function parts(zone) {
        var fields = {};
        new Intl.DateTimeFormat('en-US', {
            timeZone: zone, hour12: false, year: 'numeric', month: '2-digit',
            day: '2-digit', hour: '2-digit', minute: '2-digit', weekday: 'short'
        }).formatToParts(state.instant).forEach(function (part) { fields[part.type] = part.value; });
        return fields;
    }

    function localDayKey() {
        var date = state.instant;
        return date.getFullYear() + '-' + String(date.getMonth() + 1).padStart(2, '0') + '-' +
            String(date.getDate()).padStart(2, '0');
    }

    function dayDelta(fields) {
        var zoneDay = Date.UTC(Number(fields.year), Number(fields.month) - 1, Number(fields.day));
        var local = state.instant;
        var localDay = Date.UTC(local.getFullYear(), local.getMonth(), local.getDate());
        return Math.round((zoneDay - localDay) / 86400000);
    }

    function dayMarker(fields) {
        var delta = dayDelta(fields);
        if (delta < 0) return '<span class="gb-clock-day-marker">' + t('clock-day-previous', 'Previous day') + '</span>';
        if (delta > 0) return '<span class="gb-clock-day-marker">' + t('clock-day-next', 'Next day') + '</span>';
        return '';
    }

    function renderZones() {
        var host = el('gb-clock-zones');
        var empty = el('gb-clock-pin-empty');
        if (!host) return;
        host.innerHTML = state.zones.map(function (zone) {
            var fields = parts(zone.id);
            var offset = offsetLabel(offsetMinutes(zone.id, state.instant));
            return '<div class="gb-clock-zone" role="listitem" data-zone="' + zone.id.replace(/"/g, '') + '">' +
                '<div class="gb-clock-zone-head"><strong>' + zone.id + '</strong>' +
                '<button type="button" class="gb-clock-zone-remove" data-unpin="' + zone.id.replace(/"/g, '') + '"' +
                ' aria-label="' + t('clock-unpin-zone', 'Unpin time zone') + '">&times;</button></div>' +
                '<div class="gb-clock-zone-time">' + fields.hour + ':' + fields.minute + ' ' + dayMarker(fields) + '</div>' +
                '<div class="gb-clock-zone-meta">' + fields.weekday + ', ' + fields.month + '/' + fields.day +
                ' · ' + offset + '</div></div>';
        }).join('');
        if (empty) empty.hidden = state.zones.length > 0;
        host.querySelectorAll('[data-unpin]').forEach(function (button) {
            button.addEventListener('click', function () {
                var id = button.getAttribute('data-unpin');
                state.zones = state.zones.filter(function (zone) { return zone.id !== id; });
                state.manual = state.manual.filter(function (zone) { return zone !== id; });
                renderZones();
            });
        });
    }

    function formatLocalInput(date) {
        return date.getFullYear() + '-' + String(date.getMonth() + 1).padStart(2, '0') + '-' +
            String(date.getDate()).padStart(2, '0') + 'T' +
            String(date.getHours()).padStart(2, '0') + ':' + String(date.getMinutes()).padStart(2, '0');
    }

    function syncInputs() {
        var cursor = el('gb-clock-cursor');
        var exact = el('gb-clock-exact');
        if (cursor) {
            var midnight = new Date(state.instant.getFullYear(), state.instant.getMonth(), state.instant.getDate());
            cursor.value = String(Math.round((state.instant - midnight) / 60000));
        }
        if (exact) exact.value = formatLocalInput(state.instant);
    }

    function render() {
        renderZones();
        syncInputs();
    }

    function pinZone() {
        var select = el('gb-clock-tz');
        var zone = select ? select.value : localZone();
        if (!zone) return;
        if (!state.zones.some(function (item) { return item.id === zone; })) {
            state.zones.push({ id: zone, manual: true });
            state.manual.push(zone);
        }
        renderZones();
    }

    function setInstant(next) {
        if (!(next instanceof Date) || isNaN(next.getTime())) return;
        state.instant = next;
        render();
        var draft = el('gb-clock-calendar-draft');
        if (draft) draft.hidden = true;
    }

    function now() {
        setInstant(new Date());
        var status = el('gb-clock-compare-status');
        if (status) status.textContent = '';
    }

    function draftText() {
        var local = formatLocalInput(state.instant).replace('T', ' ');
        var lines = [t('clock-calendar-draft-title', 'Calendar event draft') + ': ' + local +
            ' (' + localZone() + ')'];
        state.manual.forEach(function (zone) {
            var fields = parts(zone);
            lines.push(zone + ': ' + fields.year + '-' + fields.month + '-' + fields.day + ' ' +
                fields.hour + ':' + fields.minute + ' ' + offsetLabel(offsetMinutes(zone, state.instant)));
        });
        lines.push(t('clock-calendar-draft-hint', 'Review and edit the draft. Opening Calendar does not send invitations.'));
        return lines.join('\n');
    }

    function openDraft() {
        var panel = el('gb-clock-calendar-draft');
        var text = el('gb-clock-draft-text');
        if (!panel || !text) return;
        text.value = draftText();
        panel.hidden = false;
        text.focus();
    }

    function bindChat() {
        var button = el('gb-clock-find');
        var host = el('gb-clock-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            var zones = state.manual.length ? state.manual.join(', ') : localZone();
            window.GBEntityChat.attach(host, {
                id: 'clock',
                entity: { type: 'app', id: 'clock', name: t('clock-chat-context', 'Timezone comparison') },
                context: t('clock-chat-context', 'Timezone comparison') + ' · ' + zones,
                question: t('clock-chat-question', 'Find a good meeting time for these zones.'),
                recheck: function () {
                    return fetch('/api/auth', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    }

    function boot() {
        state.zones = [{ id: localZone(), manual: false }];
        state.manual = [];
        var pin = el('gb-clock-pin');
        var back = el('gb-clock-now');
        var cursor = el('gb-clock-cursor');
        var exact = el('gb-clock-exact');
        var calendar = el('gb-clock-calendar');
        var copy = el('gb-clock-copy-draft');
        var open = el('gb-clock-open-calendar');
        if (pin) pin.addEventListener('click', pinZone);
        if (back) back.addEventListener('click', now);
        if (cursor) cursor.addEventListener('input', function () {
            var midnight = new Date(state.instant.getFullYear(), state.instant.getMonth(), state.instant.getDate());
            setInstant(new Date(midnight.getTime() + Number(cursor.value) * 60000));
        });
        if (exact) exact.addEventListener('change', function () {
            var next = new Date(exact.value);
            if (!isNaN(next.getTime())) setInstant(next);
        });
        if (calendar) calendar.addEventListener('click', openDraft);
        if (copy) copy.addEventListener('click', function () {
            var text = el('gb-clock-draft-text');
            var status = el('gb-clock-compare-status');
            if (!text) return;
            if (navigator.clipboard) {
                navigator.clipboard.writeText(text.value).then(function () {
                    if (status) status.textContent = t('clock-draft-copied', 'Draft copied.');
                }).catch(function () { if (status) status.textContent = t('clock-copy-failed', 'The draft could not be copied.'); });
            }
        });
        if (open) open.addEventListener('click', function () {
            var status = el('gb-clock-compare-status');
            if (window.WindowManager && typeof window.WindowManager.openDeepLink === 'function') {
                window.WindowManager.openDeepLink('calendar', {});
                if (status) status.textContent = t('clock-calendar-opened',
                    'Calendar opened with the draft kept here. No invitation was sent.');
            } else if (status) {
                status.textContent = t('clock-calendar-unavailable', 'Calendar is not available in this window.');
            }
        });
        bindChat();
        render();
        state.timer = window.setInterval(function () {
            if (document.hidden) return;
            renderZones();
        }, 60000);
    }

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
    else boot();
})(window);
