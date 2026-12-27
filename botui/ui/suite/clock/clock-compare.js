/* #3532 — a shared instant across pinned zones, a 24-hour day strip, explicit
 * day boundaries and a reviewed calendar draft. Selecting Stopwatch never
 * moves the comparison. #3533 keeps this compare surface inside the single
 * Clock app; the compact widget view returns before any timer starts. */
(function (window) {
    'use strict';
    var Shared = window.GBClockShared;
    var box = document.getElementById('gb-clock-root');
    if (!box || !Shared) return;

    function isWidgetView() {
        try {
            if (new URLSearchParams(window.location.search).get('widget') === '1') return true;
        } catch (error) {
            if (/[?&]widget=1(?:[&#]|$)/.test(window.location.search || '')) return true;
        }
        return !!(box.closest && box.closest('.gb-widget-body, .gb-widget'));
    }

    var widgetView = isWidgetView();
    if (widgetView) return;

    var state = {
        instant: new Date(),
        zones: [],
        manual: [],
        chat: null,
        live: true,
        lastMinute: "",
        draftGenerated: "",
    };

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function el(id) { return document.getElementById(id); }
    function attr(value) {
        return String(value).replace(/&/g, '&amp;').replace(/"/g, '&quot;')
            .replace(/</g, '&lt;').replace(/>/g, '&gt;');
    }

    function localZone() {
        try { return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'; }
        catch (error) { return 'UTC'; }
    }

    function dayMarker(delta) {
        var key = Shared.dayMarkerKey(delta);
        if (!key) return '';
        var fallback = delta < 0 ? 'Previous day' : 'Next day';
        return '<span class="gb-clock-day-marker" data-day-delta="' + delta + '">' +
            t(key, fallback) + '</span>';
    }

    function stripHtml(row) {
        var cells = row.cells.map(function (cell) {
            return '<span class="gb-clock-strip-hour' + (cell.active ? ' active' : '') +
                '" data-hour="' + cell.hour + '"></span>';
        }).join('');
        return '<div class="gb-clock-strip" role="img" aria-label="' +
            attr(t('clock-strip-label', 'Day and hour strip') + ' ' + row.date + ' ' + row.time) +
            '" data-active-hour="' + row.active + '" data-day="' + attr(row.date) + '">' +
            cells + '</div>';
    }

    function renderZones(focusSelector) {
        var host = el('gb-clock-zones');
        var empty = el('gb-clock-pin-empty');
        if (!host) return;
        host.innerHTML = state.zones.map(function (zone) {
            var row = Shared.strip(zone.id, state.instant);
            var label = ' data-zone="' + attr(zone.id) + '"';
            return '<div class="gb-clock-zone" role="listitem"' + label + '>' +
                '<div class="gb-clock-zone-head"><strong>' + attr(zone.id) + '</strong>' +
                '<button type="button" class="gb-clock-zone-remove" data-unpin="' +
                attr(zone.id) + '" aria-label="' + attr(t('clock-unpin-zone', 'Unpin time zone')) +
                '">&times;</button></div>' +
                '<div class="gb-clock-zone-time">' + row.time + ' ' + dayMarker(row.delta) + '</div>' +
                stripHtml(row) +
                '<div class="gb-clock-zone-meta">' + row.fields.weekday + ', ' +
                row.fields.month + '/' + row.fields.day + ' · ' + row.offset + '</div></div>';
        }).join('');
        if (empty) empty.hidden = state.zones.length > 0;
        host.querySelectorAll('[data-unpin]').forEach(function (button) {
            button.addEventListener('click', function () {
                var id = button.getAttribute('data-unpin');
                state.zones = state.zones.filter(function (zone) { return zone.id !== id; });
                state.manual = state.manual.filter(function (zone) { return zone !== id; });
                renderZones('[data-unpin]');
                updateChat();
            });
        });
        if (focusSelector) {
            var next = host.querySelector(focusSelector) || el('gb-clock-pin');
            if (next) next.focus();
        }
    }

    function syncInputs() {
        var cursor = el('gb-clock-cursor');
        var exact = el('gb-clock-exact');
        var span = Shared.dayMinutes(state.instant);
        var minutes = Math.min(Shared.minutesSinceMidnight(state.instant), span - 1);
        if (cursor) {
            cursor.max = String(span - 1);
            cursor.value = String(minutes);
        }
        if (exact) exact.value = Shared.formatLocalInput(state.instant);
        state.lastMinute = state.instant.getFullYear() + '-' + state.instant.getMonth() + '-' +
            state.instant.getDate() + ' ' + state.instant.getHours() + ':' +
            state.instant.getMinutes();
        var range = el('gb-clock-strip-range');
        if (range) {
            range.textContent = Shared.formatLocalInput(state.instant).replace('T', ' ') +
                ' · ' + Shared.offsetLabel(Shared.offsetMinutes(localZone(), state.instant));
        }
    }

    // #3684 — one concise working-hours band: 09:00-17:00 in each pinned
    // zone, with that zone's current time and whether the shared instant is
    // inside it. Kept next to the zone list so a meeting time is readable.
    function zoneTime(zone, instant) {
        try {
            return new Intl.DateTimeFormat("en-GB", {
                timeZone: zone, hour: "2-digit", minute: "2-digit", hour12: false
            }).format(instant);
        } catch (error) { return ""; }
    }

    function renderWorkband() {
        var host = el("gb-clock-workband");
        if (!host) return;
        var zones = state.zones.length
            ? state.zones.map(function (item) { return item.id; })
            : [localZone()];
        var start = "09:00";
        var end = "17:00";
        host.textContent = t("clock-workband-label", "Working hours") + " " + start + "–" + end + " · " +
            zones.map(function (zone) {
                var now = zoneTime(zone, state.instant);
                var hour = parseInt(String(now).slice(0, 2), 10);
                var inside = !isNaN(hour) && hour >= 9 && hour < 17;
                return zone + " " + now + " " + t(inside ? "clock-workband-in" : "clock-workband-out",
                    inside ? "within" : "outside");
            }).join(" · ");
    }

    function render() {
        renderZones();
        syncInputs();
        renderWorkband();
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
        updateChat();
        var status = el('gb-clock-compare-status');
        if (status) status.textContent = '';
    }

    function showDraftStale() {
        var refresh = el('gb-clock-refresh-draft');
        if (refresh) refresh.hidden = false;
        showStatus(t('clock-draft-stale',
            'The selected time changed. Refresh the time block to keep your manual notes.'));
    }

    function clearDraftStale() {
        var refresh = el('gb-clock-refresh-draft');
        if (refresh) refresh.hidden = true;
    }

    function setInstant(next, live) {
        if (!(next instanceof Date) || isNaN(next.getTime())) return;
        var draftPanel = el('gb-clock-calendar-draft');
        var draftField = el('gb-clock-draft-text');
        var draftWasGenerated = draftField && draftField.value === state.draftGenerated;
        state.instant = next;
        state.live = live === true;
        render();
        if (draftPanel && draftField && !draftPanel.hidden) {
            if (draftWasGenerated || !draftField.value) {
                state.draftGenerated = draftText();
                draftField.value = state.draftGenerated;
                clearDraftStale();
            } else {
                showDraftStale();
            }
        }
        updateChat();
    }

    function now() {
        var status = el('gb-clock-compare-status');
        if (status) status.textContent = '';
        setInstant(new Date(), true);
    }

    function formatLocal(instant) {
        return Shared.formatLocalInput(instant).replace('T', ' ') +
            ' (' + localZone() + ')';
    }

    function draftText() {
        var lines = [t('clock-calendar-draft-title', 'Calendar event draft') + ': ' +
            formatLocal(state.instant)];
        var zones = state.manual.length ? state.manual.slice() : [localZone()];
        zones.forEach(function (zone) {
            var row = Shared.strip(zone, state.instant);
            lines.push(zone + ': ' + row.date + ' ' + row.time + ' ' + row.offset);
        });
        lines.push(t('clock-calendar-draft-hint',
            'Review and edit the draft. Opening Calendar does not send invitations.'));
        return lines.join('\n');
    }

    function openDraft() {
        var panel = el('gb-clock-calendar-draft');
        var text = el('gb-clock-draft-text');
        if (!panel || !text) return;
        if (!text.value || text.value === state.draftGenerated) {
            state.draftGenerated = draftText();
            text.value = state.draftGenerated;
            clearDraftStale();
        } else if (text.value !== state.draftGenerated) {
            showDraftStale();
        }
        panel.hidden = false;
        text.focus();
    }

    /* #4053 — refresh only the generated time/zone block. Every character the
       user added after it is carried over once, and the snapshot is advanced
       so Copy now uses the selected instant. */
    function refreshDraft() {
        var text = el('gb-clock-draft-text');
        var panel = el('gb-clock-calendar-draft');
        if (!text || (panel && panel.hidden)) return;
        var current = text.value;
        var previous = state.draftGenerated;
        var note = "";
        if (previous && current.indexOf(previous) === 0) note = current.slice(previous.length);
        else if (current && current !== previous) note = "\n" + current;
        state.draftGenerated = draftText();
        text.value = state.draftGenerated + note;
        clearDraftStale();
        showStatus(t('clock-draft-updated', 'Time block updated. Your notes were kept.'));
    }

    function chatZones() {
        return state.manual.join(', ');
    }

    function chatContext() {
        const zones = chatZones();
        if (!zones) return "";
        return t('clock-chat-context', 'Timezone comparison') + ' · ' + zones +
            ' · ' + Shared.formatLocalInput(state.instant).replace('T', ' ');
    }

    function chatQuestion() {
        return t('clock-chat-question', 'Find a good meeting time for these zones.');
    }

    function showStatus(text) {
        var status = el('gb-clock-compare-status');
        if (!status) return;
        status.textContent = text;
    }

    function updateChat() {
        if (state.chat && typeof state.chat.update === 'function') {
            state.chat.update({ context: chatContext() });
        }
    }

    function bindChat() {
        var button = el('gb-clock-find');
        var host = el('gb-clock-chat-host');
        if (!button || !host) return;
        button.addEventListener('click', function () {
            if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') {
                showStatus(t('clock-chat-unavailable',
                    'Chat is not available here. Open Chat from the desktop to ask about time zones.'));
                return;
            }
            if (!chatContext()) {
                showStatus(t('clock-pin-empty',
                    'Pin a time zone to compare the same instant.'));
                return;
            }
            if (state.chat && typeof state.chat.update === 'function') {
                // Preserve an edited question; only the shared selection moves.
                state.chat.update({ context: chatContext() });
            } else {
                state.chat = window.GBEntityChat.attach(host, {
                    id: 'clock',
                    entity: {
                        type: 'app',
                        id: 'clock',
                        name: t('clock-chat-context', 'Timezone comparison'),
                    },
                    context: chatContext(),
                    question: chatQuestion(),
                    recheck: function () {
                        return fetch('/api/auth', { credentials: 'same-origin' })
                            .then(function (response) { return response.ok; })
                            .catch(function () { return false; });
                    },
                });
            }
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
            showStatus(t('clock-chat-context-note',
                'Only the selected zones and the shared time leave this app. Nothing is sent automatically.'));
        });
    }

    function copyDraft() {
        var text = el('gb-clock-draft-text');
        if (!text) return;
        if (!navigator.clipboard) {
            showStatus(t('clock-copy-failed', 'The draft could not be copied.'));
            return;
        }
        navigator.clipboard.writeText(text.value).then(function () {
            showStatus(t('clock-draft-copied', 'Draft copied.'));
        }).catch(function () {
            showStatus(t('clock-copy-failed', 'The draft could not be copied.'));
        });
    }

    function openCalendar() {
        if (window.WindowManager && typeof window.WindowManager.openDeepLink === 'function') {
            window.WindowManager.openDeepLink('calendar', {});
            showStatus(t('clock-calendar-opened',
                'Calendar opened with the draft kept here. No invitation was sent.'));
        } else {
            showStatus(t('clock-calendar-unavailable',
                'Calendar is not available in this window.'));
        }
    }

    function boot() {
        state.zones = [];
        state.manual = [];
        var pin = el('gb-clock-pin');
        var back = el('gb-clock-now');
        var cursor = el('gb-clock-cursor');
        var exact = el('gb-clock-exact');
        var calendar = el('gb-clock-calendar');
        var copy = el('gb-clock-copy-draft');
        var refresh = el('gb-clock-refresh-draft');
        var open = el('gb-clock-open-calendar');
        if (pin) pin.addEventListener('click', pinZone);
        if (back) back.addEventListener('click', now);
        if (cursor) cursor.addEventListener('input', function () {
            var midnight = new Date(state.instant.getFullYear(), state.instant.getMonth(),
                state.instant.getDate());
            setInstant(new Date(midnight.getTime() + Number(cursor.value) * 60000));
        });
        if (exact) exact.addEventListener('change', function () {
            var next = new Date(exact.value);
            if (!isNaN(next.getTime())) setInstant(next);
        });
        if (calendar) calendar.addEventListener('click', openDraft);
        if (refresh) refresh.addEventListener('click', refreshDraft);
        if (copy) copy.addEventListener('click', copyDraft);
        if (open) open.addEventListener('click', openCalendar);
        bindChat();
        render();
        box.addEventListener('gb-clock-tick', function (event) {
            if (!state.live || document.hidden) return;
            var current = event && event.detail && event.detail.now instanceof Date
                ? event.detail.now : new Date();
            var minute = current.getFullYear() + '-' + current.getMonth() + '-' +
                current.getDate() + ' ' + current.getHours() + ':' + current.getMinutes();
            if (minute === state.lastMinute) return;
            state.instant = current;
            render();
            updateChat();
        });
    }

    window.GBClockCompare = {
        draftText: draftText,
        refreshDraft: refreshDraft,
        chatContext: chatContext,
        setInstant: setInstant,
        get state() { return state; },
    };

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
    else boot();
})(window);
